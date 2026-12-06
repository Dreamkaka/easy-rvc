import os
import math
import types
import numpy as np
import torch
import torch.nn.utils.parametrize
import torch.nn.functional as F
from torch import Tensor

class CudaGraphCaptureError(RuntimeError):
    """The service must restart before it can safely use eager CUDA inference."""


from rvc.realtime.utils.torch import AudioProcessorTorch, IndexWrapper
from rvc.realtime.utils.fcpe import RealtimeMel, local_decoder
from rvc.configs.config import inference_config
from rvc.infer.pipeline import Autotune
from rvc.lib.algorithm.synthesizers import Synthesizer
from rvc.lib.predictors.f0 import FCPE, RMVPE, SWIFT
from rvc.lib.utils import load_embedding, HubertModelWithFinalProj
from rvc.realtime.precision import enable_experimental_tf32, realtime_model_dtype


class RealtimeVoiceConverter:
    """
    A class for performing realtime voice conversion using the Retrieval-Based Voice Conversion (RVC) method.
    """

    def __init__(self, weight_root, device=None):
        """
        Initializes the RealtimeVoiceConverter with default configuration, and sets up models and parameters.
        """
        self.config = inference_config()
        if device is not None:
            self.config.device = device
        enable_experimental_tf32(self.config.device, self.config.gpu_name)
        self.tgt_sr = None  # Target sampling rate for the output audio
        self.net_g = None  # Generator network for voice conversion
        self.cpt = None  # Checkpoint for loading model weights
        self.version = None  # Model version
        self.use_f0 = None  # Whether the model uses F0
        # Change this when you need to test FP16, and it may not be faster.
        self.dtype = torch.float32
        self.decoder_fp16 = False
        self.onnx_decoder = False
        # load weights and setup model network.
        self.load_model(weight_root)
        self.setup_network()

    def load_model(self, weight_root):
        """
        Loads the model weights from the specified path.

        Args:
            weight_root (str): Path to the model weights.
        """
        self.model_path = weight_root
        if not weight_root or not os.path.isfile(weight_root):
            raise FileNotFoundError(f"Voice model not found: {weight_root}")
        self.model_checksum = None
        if os.environ.get("APPLIO_EXPERIMENTAL_ONNX_DECODER") and os.path.isfile(
            weight_root
        ):
            from rvc.realtime.onnx_decoder import checkpoint_hash

            self.model_checksum = checkpoint_hash(weight_root)
        if weight_root.lower().endswith(".pth"):
            self.cpt = torch.load(weight_root, map_location="cpu", weights_only=True)
        elif weight_root.lower().endswith(".onnx"):
            from rvc.infer.wrapper import ONNXRVC

            self.net_g = ONNXRVC(weight_root, device=self.config.device, capture=False)
        else:
            raise ValueError(f"Unsupported voice model file: {weight_root}")
        if (
            self.model_checksum is not None
            and checkpoint_hash(weight_root) != self.model_checksum
        ):
            raise ValueError("Voice checkpoint changed while loading; retry")

    def setup_network(self):
        """
        Sets up the network configuration based on the loaded checkpoint.
        """
        if self.net_g is not None:
            self.tgt_sr = self.net_g.tgt_sr
            self.use_f0 = self.net_g.use_f0
            self.version = self.net_g.version
            self.vocoder = self.net_g.vocoder
            self.text_enc_hidden_dim = 768 if self.version == "v2" else 256
            return
        if self.cpt is not None:
            model_config = list(self.cpt["config"])
            self.tgt_sr = model_config[-1]
            model_config[-3] = self.cpt["weight"]["emb_g.weight"].shape[0]
            self.use_f0 = self.cpt.get("f0", 1)

            self.version = self.cpt.get("version", "v1")
            self.text_enc_hidden_dim = 768 if self.version == "v2" else 256
            self.vocoder = self.cpt.get("vocoder", "HiFi-GAN")
            self.net_g = Synthesizer(
                *model_config,
                use_f0=self.use_f0,
                text_enc_hidden_dim=self.text_enc_hidden_dim,
                vocoder=self.vocoder,
            )

            self.net_g.load_state_dict(self.cpt["weight"], strict=False)
            strip_parametrizations(self.net_g)
            # The network owns its weights now; retaining the CPU checkpoint
            # duplicates the model even when inference runs on an accelerator.
            self.cpt = None
            onnx_path = os.environ.get("APPLIO_EXPERIMENTAL_ONNX_DECODER")
            self.onnx_decoder = bool(onnx_path)
            if onnx_path:
                from rvc.realtime.onnx_decoder import OnnxDecoder, resolve_decoder_path

                onnx_path = resolve_decoder_path(
                    self.net_g.dec,
                    self.model_path,
                    onnx_path,
                    self.config.device,
                    expected_checkpoint_hash=self.model_checksum,
                )
                self.net_g.dec = OnnxDecoder(
                    self.net_g.dec,
                    self.model_path,
                    onnx_path,
                    self.config.device,
                    expected_checkpoint_hash=self.model_checksum,
                )
            self.net_g.to(device=self.config.device, dtype=self.dtype).eval()

    def inference(
        self,
        feats: Tensor,
        p_len: Tensor,
        sid: Tensor,
        pitch: Tensor,
        pitchf: Tensor,
        rate: Tensor = None,
        skip_head: int = None,
    ):
        output = self.net_g.infer(
            feats,
            p_len,
            pitch,
            pitchf,
            sid,
            rate,
            skip_head,
            decoder_fp16=self.decoder_fp16,
        )[0][0, 0]

        return torch.clip(output, -1.0, 1.0, out=output)


class Realtime_Pipeline:
    def __init__(
        self,
        vc: RealtimeVoiceConverter,
        hubert_model: HubertModelWithFinalProj = None,
        index=None,
        f0_method: str = "rmvpe",
        sid: int = 0,
    ):
        self.vc = vc
        self.hubert_model = hubert_model
        self.embedder_dtype = next(self.hubert_model.parameters()).dtype
        self.index = index
        self.use_f0 = vc.use_f0
        self.version = vc.version
        self.f0_method = f0_method
        self.sample_rate = 16000
        self.tgt_sr = vc.tgt_sr
        self.window = 160
        self.f0_min = 50.0
        self.f0_max = 1100.0
        self.f0_mel_min = 1127.0 * math.log1p(self.f0_min / 700.0)
        self.f0_mel_max = 1127.0 * math.log1p(self.f0_max / 700.0)
        self.device = vc.config.device
        self.sid = sid
        self.torch_sid = torch.tensor([sid], device=self.device, dtype=torch.int64)
        self.autotune = Autotune()
        self.autotune_notes = torch.tensor(
            self.autotune.note_dict, dtype=vc.dtype, device=self.device
        )
        self.resamplers = {}
        self.f0_model = self.setup_f0(self.f0_method)
        self.dtype = vc.dtype
        # Reuse scalar tensors to avoid per-block allocations.
        self._p_len_tensor = torch.zeros(1, device=self.device, dtype=torch.int64)
        self._graph_cache = None
        self._graph_failed = False
        gpu_name = (vc.config.gpu_name or "").upper()
        self._graph_supported = (
            isinstance(vc.net_g, torch.nn.Module)
            and (
                not getattr(vc, "onnx_decoder", False)
                or getattr(vc.net_g.dec, "cuda_device", None) is not None
            )
            and str(self.device).startswith("cuda")
            and "NVIDIA" in gpu_name
            and not getattr(torch.version, "hip", None)
            and "ZLUDA" not in gpu_name
            and os.environ.get("APPLIO_DISABLE_CUDA_GRAPHS") != "1"
            # Opt in only for services whose supervisor can recover by
            # replacing the process after an invalid CUDA capture.
            and os.environ.get("APPLIO_ENABLE_CUDA_GRAPHS") == "1"
        )

    def autotune_f0(self, f0, f0_autotune_strength):
        notes = self.autotune_notes
        nearest = notes[(f0[:, None] - notes[None, :]).abs().argmin(dim=1)]
        # Unvoiced frames must stay unvoiced, including inside a CUDA graph.
        return torch.where(f0 > 0, f0 + (nearest - f0) * f0_autotune_strength, f0)

    def setup_f0(self, f0_method: str = "fcpe"):
        if not self.use_f0:
            return None
        if f0_method == "rmvpe":

            def _infer_from_audio(self, audio, thred=0.03):
                mel = self.mel_extractor(audio.to(self.device).unsqueeze(0), center=True)
                hidden = self.mel2hidden(mel).squeeze(0).to(
                    device=audio.device, dtype=torch.float32
                )
                return self.decode(hidden, thred=thred)

            def _to_local_average_cents(self, salience, thred=0.05):
                center = torch.argmax(salience, dim=1)
                salience = torch.nn.functional.pad(salience, (4, 4))
                center += 4
                offsets = torch.arange(-4, 5, device=salience.device)
                idx = center[:, None] + offsets[None, :]
                local_salience = salience[
                    torch.arange(salience.shape[0], device=salience.device)[:, None],
                    idx,
                ]
                product_sum = (local_salience * self.cents_mapping[idx]).sum(dim=1)
                weight_sum = local_salience.sum(dim=1)
                devided = product_sum / weight_sum
                maxx = salience.max(dim=1).values
                devided = torch.where(maxx <= thred, torch.zeros_like(devided), devided)
                return devided

            f0_model = RMVPE(
                device=self.device,
                sample_rate=self.sample_rate,
                hop_size=self.window,
                # The high-register corrector is an offline two-pass method
                # (numpy/librosa) and this path swaps infer_from_audio for a
                # tensor-based variant, so it stays disabled here.
                high_register={"enabled": False},
                model_dtype=realtime_model_dtype(self.device),
            )

            f0_model.model.cents_mapping = (
                torch.from_numpy(f0_model.model.cents_mapping).float().to(self.device)
            )
            f0_model.model.infer_from_audio = types.MethodType(
                _infer_from_audio, f0_model.model
            )
            f0_model.model.to_local_average_cents = types.MethodType(
                _to_local_average_cents, f0_model.model
            )
        elif f0_method == "fcpe":
            f0_model = FCPE(
                device=self.device,
                sample_rate=self.sample_rate,
                hop_size=self.window,
            )
            if self.device != "mps":
                f0_model.model.wav2mel.mel_extractor = RealtimeMel(
                    f0_model.model.wav2mel.mel_extractor
                )
            f0_model.model.model.latent2cents_local_decoder = types.MethodType(
                local_decoder, f0_model.model.model
            )
            strip_parametrizations(f0_model.model)
        elif f0_method in ("swift", "swiftf0", "swift-f0"):
            f0_model = SWIFT(
                device=self.device,
                sample_rate=self.sample_rate,
                hop_size=self.window,
            )
        elif f0_method == "crepe":
            f0_model = None
        else:
            raise ValueError(f"Unsupported pitch predictor: {f0_method}")

        return f0_model

    def get_f0(
        self,
        x: Tensor,
        f0_up_key: int = 0,
        f0_autotune: bool = False,
        f0_autotune_strength: float = 1.0,
        proposed_pitch: bool = False,
        proposed_pitch_threshold: float = 155.0,
    ):
        """
        Estimates the fundamental frequency (F0) of a given audio signal using various methods.
        """

        if self.f0_method == "rmvpe":
            f0 = self.f0_model.get_f0(x, filter_radius=0.03)
        elif self.f0_method == "fcpe":
            f0 = self.f0_model.model.infer(
                x.float().to(self.device).unsqueeze(0),
                sr=self.f0_model.sample_rate,
                decoder_mode="local_argmax",
                threshold=0.006,
            ).squeeze()
        elif self.f0_method in ("swift", "swiftf0", "swift-f0"):
            p_len = x.shape[0] // self.window
            f0 = self.f0_model.get_f0(
                x,
                p_len=p_len,
                f0_min=self.f0_min,
                f0_max=self.f0_max,
                filter_radius=0.5,
            )
            f0 = torch.from_numpy(f0).float().to(self.device)
        elif self.f0_method == "crepe":
            import torchcrepe

            f0, pd = torchcrepe.predict(
                x.float()
                .to("cpu" if self.device == "mps" else self.device)
                .unsqueeze(dim=0),
                self.sample_rate,
                self.window,
                self.f0_min,
                self.f0_max,
                model="full",
                batch_size=512,
                device="cpu" if self.device == "mps" else self.device,
                return_periodicity=True,
            )
            pd = torchcrepe.filter.median(pd, 3)
            f0 = torchcrepe.filter.mean(f0, 3)
            f0[pd < 0.1] = 0
            f0 = f0[0]

        f0 = torch.as_tensor(f0, dtype=torch.float32, device=self.device).reshape(-1)
        # f0 adjustments
        if f0_autotune is True:
            f0 = self.autotune_f0(f0, f0_autotune_strength)
        elif proposed_pitch is True:
            limit = 12
            _f0 = f0.cpu().numpy().copy()
            # calculate median f0 of the audio
            valid_f0 = np.where(_f0 > 0)[0]
            if len(valid_f0) < 2:
                # no valid f0 detected
                up_key = 0
            else:
                median_f0 = float(
                    np.median(np.interp(np.arange(len(_f0)), valid_f0, _f0[valid_f0]))
                )
                if median_f0 <= 0 or np.isnan(median_f0):
                    up_key = 0
                else:
                    # calculate proposed shift
                    up_key = max(
                        -limit,
                        min(
                            limit,
                            int(
                                np.round(
                                    12 * np.log2(proposed_pitch_threshold / median_f0)
                                )
                            ),
                        ),
                    )
            print(
                "calculated pitch offset:", up_key
            )  # Might need to hide so terminal output doesn't become a mess
            f0 *= 2 ** ((f0_up_key + up_key) / 12)
        else:
            f0 *= 2 ** (f0_up_key / 12)

        # quantizing f0 to 255 buckets to make coarse f0
        f0_mel = 1127.0 * torch.log1p(f0 / 700.0)
        f0_mel = torch.clip(
            (f0_mel - self.f0_mel_min) * 254 / (self.f0_mel_max - self.f0_mel_min) + 1,
            1,
            255,
            out=f0_mel,
        )
        f0_coarse = torch.round(f0_mel, out=f0_mel).long()

        return f0_coarse, f0

    def _voice_conversion(
        self,
        audio: Tensor,
        pitch: Tensor,
        pitchf: Tensor,
        *,
        p_len: int,
        skip_head: int,
        return_length: int,
        block_size_16k: int,
        f0_up_key: int = 0,
        index_rate: float = 0.5,
        protect: float = 0.5,
        volume_envelope: float = 1,
        f0_autotune: bool = False,
        f0_autotune_strength: float = 1,
        proposed_pitch: bool = False,
        proposed_pitch_threshold: float = 155.0,
        return_decoder_inputs: bool = False,
    ):
        """
        Performs realtime voice conversion on a given audio segment.
        """
        with torch.no_grad():
            assert audio.dim() == 1, audio.dim()
            if self.use_f0:
                # Extract F0 from the most recent audio window only.
                shift = block_size_16k // self.window
                f0_frame = block_size_16k + 800
                if self.f0_method == "rmvpe":
                    f0_frame = 5120 * ((f0_frame - 1) // 5120 + 1) - 160
                elif self.f0_method == "fcpe":
                    # Chunk duration should control latency, not pitch quality.
                    # Keep the default 250ms block's 300ms analysis history even
                    # when streaming much smaller blocks; no lookahead is added.
                    f0_frame = max(f0_frame, 4800)
                f0_frame = min(f0_frame, audio.shape[0])

                f0_coarse_new, f0_new = self.get_f0(
                    audio[-f0_frame:],
                    f0_up_key,
                    f0_autotune,
                    f0_autotune_strength,
                    proposed_pitch,
                    proposed_pitch_threshold,
                )
                # Shift pitch cache left by one block and append new frames (trimmed [3:-1]).
                if shift > 0:
                    pitch[:-shift] = pitch[shift:].clone()
                    pitchf[:-shift] = pitchf[shift:].clone()
                interior_coarse = (
                    f0_coarse_new[3:-1] if f0_coarse_new.shape[0] > 4 else f0_coarse_new
                )
                interior_f = f0_new[3:-1] if f0_new.shape[0] > 4 else f0_new
                pitch[-interior_coarse.shape[0] :] = interior_coarse
                pitchf[-interior_f.shape[0] :] = interior_f
            else:
                pitch, pitchf = None, None

            model_input = audio.unsqueeze(0).to(dtype=self.embedder_dtype)
            feats = self.hubert_model(model_input).last_hidden_state
            use_index = self.index.loaded and index_rate > 0
            raw_index = (
                self.version == "v1"
                and use_index
                and self.index.index.d != self.vc.text_enc_hidden_dim
            )
            if self.version == "v1" and not raw_index:
                feats = self.hubert_model.final_proj(feats)
            feats = feats.to(self.dtype)

            feats = torch.cat((feats, feats[:, -1:, :]), 1)
            feats0 = None
            if use_index:
                skip_offset = skip_head // 2
                queries = feats[0, skip_offset:]
                retrieved = self.index.retrieve(queries)
                if retrieved is not None:
                    if self.use_f0 and protect < 0.5:
                        feats0 = feats.clone()
                    queries.lerp_(retrieved, index_rate)

            # Some v1 exports pair their 256-channel synthesizer with an
            # unprojected HuBERT index. Search in that space, then project.
            if raw_index:
                project = self.hubert_model.final_proj
                feats = project(feats.to(self.embedder_dtype)).to(self.dtype)
                if feats0 is not None:
                    feats0 = project(feats0.to(self.embedder_dtype)).to(self.dtype)

            # feature upsampling
            feats = F.interpolate(feats.permute(0, 2, 1), scale_factor=2).permute(
                0, 2, 1
            )[:, :p_len, :]

            if self.use_f0:
                pitch_p = pitch[-p_len:].unsqueeze(0)
                pitchf_p = pitchf[-p_len:].unsqueeze(0)
                # Pitch protection applies only when retrieval changed the features.
                if feats0 is not None:
                    feats0 = F.interpolate(
                        feats0.permute(0, 2, 1), scale_factor=2
                    ).permute(0, 2, 1)[:, :p_len, :]
                    blend = torch.where(pitchf_p < 1, protect, 1.0).unsqueeze(-1)
                    feats = torch.lerp(feats0, feats, blend)
            else:
                pitch_p, pitchf_p = None, None

            # Trim oldest context so model output covers only the current block.
            # Match the legacy float32 rate rounding without a GPU .item()
            # synchronization inside the synthesizer.
            head = int(
                feats.shape[1] * (1.0 - float(np.float32(return_length / p_len)))
            )
            self._p_len_tensor.fill_(p_len)
            if return_decoder_inputs:
                latent, f0, speaker = self.vc.net_g.infer_latent(
                    feats,
                    self._p_len_tensor,
                    pitch_p,
                    pitchf_p,
                    self.torch_sid,
                    None,
                    head,
                )[:3]
                decoder = self.vc.net_g.dec
                # Preserve the regular decoder's excitation precision policy.
                with torch.autocast(
                    "cuda", dtype=torch.float16, enabled=self.vc.decoder_fp16
                ):
                    source = decoder.source(f0, decoder.upp)[0].transpose(1, 2)
                return latent, source, speaker
            out_audio = self.vc.inference(
                feats,
                self._p_len_tensor,
                self.torch_sid,
                pitch_p,
                pitchf_p,
                None,
                head,
            )
            return self._finish_audio(out_audio, audio, return_length, volume_envelope)

    def _finish_audio(self, out_audio, audio, return_length, volume_envelope):
        with torch.no_grad():
            # Match output RMS to the current block's input RMS.
            if volume_envelope < 1:
                rms_src = audio[-(return_length * self.window) :]
                out_audio = AudioProcessorTorch.change_rms(
                    rms_src,
                    self.sample_rate,
                    out_audio,
                    self.tgt_sr,
                    volume_envelope,
                    device=self.device,
                    dtype=self.dtype,
                )

        return out_audio.float()

    def prepare_index(self, index_rate):
        """Load retrieval data only while it is used, outside CUDA capture."""
        if index_rate <= 0:
            if self.index.load_attempted:
                self.index.unload()
        elif not self.index.load_attempted:
            self._graph_cache = None
            self.index.load()

    def voice_conversion(self, audio, pitch, pitchf, **options):
        index_rate = options.get("index_rate", 0.5)
        self.prepare_index(index_rate)
        # CPU retrieval and pitch analysis must run outside CUDA graph capture.
        if (
            not self._graph_supported
            or self._graph_failed
            or (index_rate > 0 and self.index.loaded)
            or self.f0_method not in ("fcpe", "rmvpe")
            or options.get("proposed_pitch", False)
        ):
            self._graph_cache = None
            return self._voice_conversion(audio, pitch, pitchf, **options)
        key = (
            audio.data_ptr(),
            pitch.data_ptr() if pitch is not None else None,
            pitchf.data_ptr() if pitchf is not None else None,
            tuple(sorted(options.items())),
            id(self.vc.net_g),
            id(self.hubert_model),
            id(self.f0_model),
            id(self.torch_sid),
            self.vc.decoder_fp16,
            self.embedder_dtype,
            torch.backends.cuda.matmul.allow_tf32,
            torch.backends.cudnn.allow_tf32,
            torch.backends.cudnn.benchmark,
        )
        if self._graph_cache is None or self._graph_cache[0] != key:
            self._graph_cache = None  # Release the previous graph's workspace.
            saved_pitch = pitch.clone() if pitch is not None else None
            saved_pitchf = pitchf.clone() if pitchf is not None else None
            original_stream = torch.cuda.current_stream(self.device)
            try:
                for _ in range(3):
                    self._voice_conversion(
                        audio,
                        pitch,
                        pitchf,
                        **options,
                        return_decoder_inputs=getattr(self.vc, "onnx_decoder", False),
                    )
                graph = torch.cuda.CUDAGraph()
                with torch.cuda.graph(graph):
                    output = self._voice_conversion(
                        audio,
                        pitch,
                        pitchf,
                        **options,
                        return_decoder_inputs=getattr(self.vc, "onnx_decoder", False),
                    )
                self._graph_cache = (key, graph, output)
            except (RuntimeError, torch.OutOfMemoryError) as error:
                self._graph_failed = True
                raise CudaGraphCaptureError(
                    "CUDA graph capture failed; restart with eager inference"
                ) from error
            finally:
                # torch.cuda.graph's context can fail in capture_end before it
                # restores its side stream. Eager fallback must use the caller's
                # stream, even after a capture was invalidated.
                torch.cuda.set_stream(original_stream)
                if saved_pitch is not None and not self._graph_failed:
                    pitch.copy_(saved_pitch)
                    pitchf.copy_(saved_pitchf)
        self._graph_cache[1].replay()
        output = self._graph_cache[2]
        if getattr(self.vc, "onnx_decoder", False):
            output = self.vc.net_g.dec.run_decoder(*output)[0, 0]
            output = torch.clip(output, -1.0, 1.0)
            return_length = options["return_length"]
            volume = options.get("volume_envelope", 1)
            return self._finish_audio(output, audio, return_length, volume)
        return output


def create_pipeline(
    model_path: str = None,
    index_path: str = None,
    f0_method: str = "rmvpe",
    embedder_model: str = None,
    embedder_model_custom: str = None,
    sid: int = 0,
    device: str = None,
    progress_cb=None,
    cancel_event=None,
):
    """
    Initialize real-time voice conversion pipeline.
    """
    def _step(msg: str):
        if cancel_event is not None and cancel_event.is_set():
            raise InterruptedError("已取消模型加载")
        if progress_cb is not None:
            progress_cb(msg)

    _step("正在读取模型权重与构建合成网络...")
    vc = RealtimeVoiceConverter(model_path, device=device)
    embedder_model = embedder_model or "contentvec"
    _step(f"正在加载语音编码器 ({embedder_model})...")
    hubert_model = load_embedding(
        embedder_model,
        embedder_model_custom,
        progress_cb=progress_cb,
        cancel_event=cancel_event,
    )
    dimensions = (vc.text_enc_hidden_dim,)
    if vc.version == "v1" and hubert_model.config.hidden_size != vc.text_enc_hidden_dim:
        dimensions += (hubert_model.config.hidden_size,)
    index = IndexWrapper(index_path, dimensions)
    _step("正在将语音编码器移至计算设备...")
    strip_parametrizations(hubert_model)
    experimental_half = os.environ.get("APPLIO_EXPERIMENTAL_HUBERT_FP16") == "1"
    dtype = realtime_model_dtype(
        vc.config.device,
        enabled=embedder_model == "contentvec" or experimental_half,
        nvidia_opt_in=experimental_half,
    )
    hubert_model.to(device=vc.config.device, dtype=dtype).eval()
    print(f"HuBERT weights: {dtype}.", flush=True)

    _step(f"正在加载音高提取模型 ({str(f0_method).upper()})...")
    pipeline = Realtime_Pipeline(
        vc,
        hubert_model,
        index,
        f0_method,
        sid,
    )

    return pipeline


def strip_parametrizations(module: torch.nn.Module):
    """
    Remove all parametrizations (e.g., weight norm) from a module and log each removal.
    """
    for name, submodule in module.named_modules():
        if hasattr(submodule, "weight_g") and hasattr(submodule, "weight_v"):
            torch.nn.utils.remove_weight_norm(submodule)
        if hasattr(submodule, "parametrizations"):
            for pname, plist in list(submodule.parametrizations.items()):
                torch.nn.utils.parametrize.remove_parametrizations(
                    submodule, pname, leave_parametrized=True
                )
