import os
import sys

if sys.platform == "darwin":
    os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")
import torch
import torch.nn.functional as F
import torchaudio.transforms as tat
import numpy as np

from rvc.realtime.utils.torch import circular_write
from rvc.lib.user_config import resolve_logs_path
from rvc.realtime.utils.vad import VADProcessor
from rvc.realtime.pipeline import create_pipeline, CudaGraphCaptureError

SAMPLE_RATE = 16000
AUDIO_SAMPLE_RATE = 48000


def phase_vocoder(a, b, fade_out, fade_in):
    """Crossfade overlap samples using phase-aligned sinusoidal synthesis."""
    if a.device.type == "mps":
        return phase_vocoder(a.cpu(), b.cpu(), fade_out.cpu(), fade_in.cpu()).to(
            a.device
        )

    window = (fade_out * fade_in).sqrt()
    fa = torch.fft.rfft(a * window)
    fb = torch.fft.rfft(b * window)
    n = a.shape[0]
    phia = fa.angle()
    delta = fb.angle() - phia
    delta -= 2 * torch.pi * (delta / 2 / torch.pi + 0.5).floor()

    # Center the phase interpolation at the midpoint. The residual rotation
    # is at most pi/2, so 13 Taylor terms give an error below 6e-8 before
    # roundoff. Each term is a regular inverse FFT over the original bins.
    spectrum = torch.polar(fa.abs() + fb.abs(), phia + delta * 0.5)
    rotation = torch.complex(torch.zeros_like(delta), delta)
    orders = torch.arange(13, device=a.device)[:, None]
    factors = torch.cat((spectrum[None, :], rotation / orders[1:]), dim=0)
    terms = torch.fft.irfft(factors.cumprod(dim=0), n=n)
    time = torch.arange(n, device=a.device, dtype=a.dtype) / n - 0.5
    overlap = (terms * time.pow(orders)).sum(0)
    return a * fade_out.square() + b * fade_in.square() + overlap * window


class Realtime:
    def __init__(
        self,
        model_path: str = None,
        index_path: str = None,
        f0_method: str = "rmvpe",
        embedder_model: str = None,
        embedder_model_custom: str = None,
        silent_threshold: int = 0,
        vad_enabled: bool = False,
        vad_sensitivity: int = 1,
        vad_frame_ms: int = 30,
        sid: int = 0,
        formant_shifting: bool = False,
        formant_qfrency: float = 1.0,
        formant_timbre: float = 1.0,
        **kwargs,
        # device: str = "cuda",
    ):
        self.sample_rate = SAMPLE_RATE
        self.convert_buffer = None
        self.pitch_buffer = None
        self.pitchf_buffer = None
        self.return_length = 0
        self.skip_head = 0
        # Convert dB to RMS
        self.input_sensitivity = 10 ** (silent_threshold / 20)
        self.window_size = self.sample_rate // 100
        model_path = resolve_logs_path(model_path)
        index_path = resolve_logs_path(index_path)
        self.model_path = model_path
        self.index_path = index_path
        self.embedder_model = embedder_model
        self.embedder_model_custom = embedder_model_custom

        self.vad = (
            VADProcessor(
                sensitivity_mode=vad_sensitivity,
                sample_rate=self.sample_rate,
                frame_duration_ms=vad_frame_ms,
            )
            if vad_enabled
            else None
        )
        # Formant shifting (same STFT method as offline inference).
        self.formant_shifting = bool(formant_shifting)
        self.formant_qfrency = float(formant_qfrency)
        self.formant_timbre = float(formant_timbre)
        self._formant_shifter = None
        # Create conversion pipelines
        self.pipeline = create_pipeline(
            model_path,
            index_path,
            f0_method,
            embedder_model,
            embedder_model_custom,
            # device,
            sid,
            device=kwargs.get("device"),
            progress_cb=kwargs.get("progress_cb"),
            cancel_event=kwargs.get("cancel_event"),
        )
        self.device = self.pipeline.device
        self.dtype = self.pipeline.dtype
        # Resampling of inputs and outputs.
        self.resample_in = tat.Resample(
            orig_freq=AUDIO_SAMPLE_RATE, new_freq=self.sample_rate, dtype=torch.float32
        ).to(self.device)
        self.resample_out = tat.Resample(
            orig_freq=self.pipeline.tgt_sr,
            new_freq=AUDIO_SAMPLE_RATE,
            dtype=torch.float32,
        ).to(self.device)

    def realloc(
        self,
        block_frame: int,
        extra_frame: int,
        crossfade_frame: int,
        sola_search_frame: int,
    ):
        # Calculate frame sizes based on DEVICE sample rate (f.e., 48000Hz) and convert to 16000Hz
        block_frame_16k = int(block_frame / AUDIO_SAMPLE_RATE * self.sample_rate)
        crossfade_frame_16k = int(crossfade_frame / AUDIO_SAMPLE_RATE * self.sample_rate)
        sola_search_frame_16k = int(
            sola_search_frame / AUDIO_SAMPLE_RATE * self.sample_rate
        )
        extra_frame_16k = int(extra_frame / AUDIO_SAMPLE_RATE * self.sample_rate)

        convert_size_16k = (
            block_frame_16k
            + sola_search_frame_16k
            + extra_frame_16k
            + crossfade_frame_16k
        )
        if (
            modulo := convert_size_16k % self.window_size
        ) != 0:  # Compensate for truncation due to hop size in model output.
            convert_size_16k = convert_size_16k + (self.window_size - modulo)
        self.convert_feature_size_16k = convert_size_16k // self.window_size
        self._formant_shifter = None

        self.block_frame_16k = block_frame_16k
        self.skip_head = extra_frame_16k // self.window_size
        self.return_length = self.convert_feature_size_16k - self.skip_head
        # Audio buffer for conversion without silence
        self.convert_buffer = torch.zeros(
            convert_size_16k, dtype=self.dtype, device=self.device
        )
        # Additional +1 is to compensate for pitch extraction algorithm
        # that can output additional feature.
        self.pitch_buffer = torch.zeros(
            self.convert_feature_size_16k + 1, dtype=torch.int64, device=self.device
        )
        self.pitchf_buffer = torch.zeros(
            self.convert_feature_size_16k + 1, dtype=self.dtype, device=self.device
        )

    def _apply_formant_shift(self, audio_16k):
        """Process formants with continuous analysis and overlap-add state."""
        if (
            not self.formant_shifting
            or self.formant_timbre == 1.0
            or self.formant_qfrency == 0.0
        ):
            self._formant_shifter = None
            return audio_16k
        try:
            from rvc.lib.tools.formant import FormantShifter

            if self._formant_shifter is None:
                self._formant_shifter = FormantShifter(self.sample_rate)
            audio_np = audio_16k.detach().to("cpu").float().numpy()
            shifted = self._formant_shifter.process(
                audio_np,
                quefrency=self.formant_qfrency,
                timbre=self.formant_timbre,
            )
            if shifted is audio_np:
                return audio_16k
            return torch.as_tensor(
                shifted, dtype=audio_16k.dtype, device=audio_16k.device
            )
        except Exception as error:
            self._formant_shifter = None
            print(f"Formant shifting failed, bypassing: {error}")
            return audio_16k

    def inference(
        self,
        audio_input: np.ndarray,
        f0_up_key: int = 0,
        index_rate: float = 0.5,
        protect: float = 0.5,
        volume_envelope: float = 1,
        f0_autotune: bool = False,
        f0_autotune_strength: float = 1,
        proposed_pitch: bool = False,
        proposed_pitch_threshold: float = 155.0,
    ):
        if self.pipeline is None:
            raise RuntimeError("Pipeline is not initialized.")

        if index_rate <= 0:
            self.pipeline.prepare_index(index_rate)

        # Input audio is always float32
        audio_input_16k = self.resample_in(
            torch.as_tensor(audio_input, dtype=torch.float32, device=self.device)
        ).to(self.dtype)
        audio_input_16k = self._apply_formant_shift(audio_input_16k)

        vol_t = torch.sqrt(torch.square(audio_input_16k).mean())
        vol = max(vol_t.item(), 0)

        is_silence = (
            (
                not self.vad.is_speech(audio_input_16k.cpu().numpy().copy())
                or vol < self.input_sensitivity
            )
            if self.vad is not None
            else vol < self.input_sensitivity
        )

        if is_silence:
            return None, vol

        circular_write(audio_input_16k, self.convert_buffer)

        audio_model = self.pipeline.voice_conversion(
            self.convert_buffer,
            self.pitch_buffer,
            self.pitchf_buffer,
            f0_up_key=f0_up_key,
            index_rate=index_rate,
            p_len=self.convert_feature_size_16k,
            skip_head=self.skip_head,
            return_length=self.return_length,
            protect=protect,
            volume_envelope=volume_envelope,
            f0_autotune=f0_autotune,
            f0_autotune_strength=f0_autotune_strength,
            proposed_pitch=proposed_pitch,
            proposed_pitch_threshold=proposed_pitch_threshold,
            block_size_16k=self.block_frame_16k,
        )

        # RMS matching is already controlled by volume_envelope in the pipeline.
        # Multiplying by input RMS again causes pumping and double attenuation.
        audio_out: torch.Tensor = self.resample_out(audio_model)
        return audio_out, vol


class VoiceChanger:
    def __init__(
        self,
        block_frame: int,
        cross_fade_overlap_size: float,
        extra_convert_size: float,
        model_path: str = None,
        index_path: str = None,
        f0_method: str = "rmvpe",
        embedder_model: str = None,
        embedder_model_custom: str = None,
        silent_threshold: int = 0,
        vad_enabled: bool = False,
        vad_sensitivity: int = 1,
        vad_frame_ms: int = 30,
        sid: int = 0,
        formant_shifting: bool = False,
        formant_qfrency: float = 1.0,
        formant_timbre: float = 1.0,
        record_audio: bool = False,
        record_audio_path: str = None,
        export_format: str = "WAV",
        **kwargs,
        # device: str = "cuda",
    ):
        self.soundfile = None
        self.record_audio = record_audio
        self.record_audio_path = record_audio_path
        self.export_format = export_format
        self.block_frame = block_frame
        self.crossfade_frame = int(cross_fade_overlap_size * AUDIO_SAMPLE_RATE)
        self.extra_frame = int(extra_convert_size * AUDIO_SAMPLE_RATE)
        self.sola_search_frame = AUDIO_SAMPLE_RATE // 100
        self.sola_buffer = None
        self.vc_model = Realtime(
            model_path,
            index_path,
            f0_method,
            embedder_model,
            embedder_model_custom,
            silent_threshold,
            vad_enabled,
            vad_sensitivity,
            vad_frame_ms,
            sid,
            formant_shifting,
            formant_qfrency,
            formant_timbre,
            **kwargs,
            # device
        )
        self.device = self.vc_model.device
        print(f"Realtime computation device: {self.device}.", flush=True)
        self.vc_model.realloc(
            self.block_frame,
            self.extra_frame,
            self.crossfade_frame,
            self.sola_search_frame,
        )
        self.generate_strength()
        self.setup_soundfile_record()

    def generate_strength(self):
        self.fade_in_window: torch.Tensor = (
            torch.sin(
                0.5
                * np.pi
                * torch.linspace(
                    0.0,
                    1.0,
                    steps=self.crossfade_frame,
                    device=self.device,
                    dtype=torch.float32,
                )
            )
            ** 2
        )

        self.fade_out_window: torch.Tensor = 1 - self.fade_in_window
        self.sola_denominator_kernel = torch.ones(
            1, 1, self.crossfade_frame, device=self.device, dtype=torch.float32
        )
        # The size will change from the previous result, so the record will be deleted.
        self.sola_buffer = torch.zeros(
            self.crossfade_frame, device=self.device, dtype=torch.float32
        )
        self._sola_graph_cache = None
        self._tail_remaining = 0

    def _phase_aligned_output(self, audio, block_size):
        """SOLA and phase crossfade with the alignment offset kept on-device."""
        needed = block_size + self.crossfade_frame
        padded = F.pad(
            audio, (0, max(0, needed + self.sola_search_frame - audio.shape[0]))
        )
        conv_input = padded[
            None, None, : self.crossfade_frame + self.sola_search_frame
        ].float()
        numerator = F.conv1d(conv_input, self.sola_buffer[None, None, :])
        denominator = torch.sqrt(
            F.conv1d(conv_input**2, self.sola_denominator_kernel) + 1e-8
        )
        offset = torch.argmax(numerator[0, 0] / denominator[0, 0])
        positions = torch.arange(needed, device=audio.device) + offset
        aligned = padded.index_select(0, positions)
        aligned[: self.crossfade_frame] = phase_vocoder(
            self.sola_buffer,
            aligned[: self.crossfade_frame],
            self.fade_out_window,
            self.fade_in_window,
        )
        self.sola_buffer.copy_(aligned[block_size:needed])
        return aligned[:block_size]

    def _graph_phase_output(self, audio, block_size):
        # Model inference is already captured. Capture the remaining GPU output
        # operations separately, without a host-side alignment-offset read.
        key = (tuple(audio.shape), audio.dtype, audio.device, block_size)
        cache = self._sola_graph_cache
        if cache is None or cache[0] != key:
            self._sola_graph_cache = None
            static_audio = torch.empty_like(audio)
            static_audio.copy_(audio)
            saved = self.sola_buffer.clone()
            original_stream = torch.cuda.current_stream(self.device)
            failed = False
            try:
                for _ in range(3):
                    self._phase_aligned_output(static_audio, block_size)
                graph = torch.cuda.CUDAGraph()
                with torch.cuda.graph(graph):
                    output = self._phase_aligned_output(static_audio, block_size)
                cache = (key, static_audio, graph, output)
                self._sola_graph_cache = cache
            except (RuntimeError, torch.OutOfMemoryError) as error:
                failed = True
                self.vc_model.pipeline._graph_failed = True
                raise CudaGraphCaptureError(
                    "CUDA output graph capture failed; restart with eager inference"
                ) from error
            finally:
                torch.cuda.set_stream(original_stream)
                if not failed:
                    self.sola_buffer.copy_(saved)
        cache[1].copy_(audio)
        cache[2].replay()
        return cache[3]

    def setup_soundfile_record(self):
        import soundfile as sf

        self.soundfile = (
            sf.SoundFile(
                self.record_audio_path,
                mode="w",
                samplerate=AUDIO_SAMPLE_RATE,
                channels=1,
                format=self.export_format.lower(),
            )
            if self.record_audio
            else None
        )

    @torch.no_grad()
    def process_audio(
        self,
        audio_input: np.ndarray,
        f0_up_key: int = 0,
        index_rate: float = 0.5,
        protect: float = 0.5,
        volume_envelope: float = 1,
        f0_autotune: bool = False,
        f0_autotune_strength: float = 1,
        proposed_pitch: bool = False,
        proposed_pitch_threshold: float = 155.0,
        use_phase_vocoder: bool = True,
    ):
        block_size = audio_input.shape[0]

        audio, vol = self.vc_model.inference(
            audio_input,
            f0_up_key,
            index_rate,
            protect,
            volume_envelope,
            f0_autotune,
            f0_autotune_strength,
            proposed_pitch,
            proposed_pitch_threshold,
        )

        if audio is None:
            return self.process_silence(block_size), vol

        # A new utterance must not replay overlap already drained by the gate.
        remaining = self._tail_remaining
        if 0 < remaining < self.crossfade_frame:
            self.sola_buffer.zero_()

        if use_phase_vocoder:
            if self.vc_model.pipeline._graph_cache is None:
                self._sola_graph_cache = None
                aligned = self._phase_aligned_output(audio, block_size)
            else:
                aligned = self._graph_phase_output(audio, block_size)
            self._tail_remaining = self.crossfade_frame
            audio_output = aligned.cpu().numpy()
            if self.record_audio and self.soundfile is not None:
                self.soundfile.write(audio_output)
            return audio_output, vol

        conv_input = audio[
            None, None, : self.crossfade_frame + self.sola_search_frame
        ].float()
        cor_nom = F.conv1d(conv_input, self.sola_buffer[None, None, :])
        cor_den = torch.sqrt(
            F.conv1d(conv_input**2, self.sola_denominator_kernel) + 1e-8
        )
        sola_offset = torch.argmax(cor_nom[0, 0] / cor_den[0, 0])

        audio = audio[sola_offset:]

        # Only the time-domain crossfade needs this host-side decision.
        is_onset = not self.sola_buffer.any()
        if is_onset:
            # Find voice onset position and apply sin² fade-in, zeroing audio before onset.
            hop = 160  # ~3.3 ms at 48 kHz
            n_hops = block_size // hop
            onset_sample = 0
            if n_hops >= 1:
                hop_energy = (
                    audio[: n_hops * hop].reshape(n_hops, hop).abs().max(dim=1).values
                )
                peak = hop_energy.max().item()
                if peak > 1e-4:
                    above = (hop_energy > 0.1 * peak).nonzero(as_tuple=False)
                    if len(above) > 0:
                        onset_sample = int(above[0].item()) * hop
            audio[:onset_sample] = 0.0
            fade_len = min(block_size - onset_sample, self.crossfade_frame)
            if fade_len > 0:
                audio[onset_sample : onset_sample + fade_len] *= self.fade_in_window[:fade_len]
        else:
            audio[: self.crossfade_frame] *= self.fade_in_window
            audio[: self.crossfade_frame] += self.sola_buffer * self.fade_out_window

        needed = block_size + self.crossfade_frame
        if audio.shape[0] < needed:
            audio = F.pad(audio, (0, needed - audio.shape[0]))
        self.sola_buffer.copy_(audio[block_size:needed])
        self._tail_remaining = self.crossfade_frame
        audio_output = audio[:block_size].detach().cpu().numpy()

        if self.record_audio and self.soundfile is not None:
            self.soundfile.write(audio_output)

        return audio_output, vol

    @torch.no_grad()
    def process_silence(self, block_size):
        """Advance the mic gate without resampling or running the networks."""
        output = np.zeros(block_size, dtype=np.float32)
        remaining = self._tail_remaining
        if remaining:
            count = min(block_size, remaining)
            start = self.crossfade_frame - remaining
            end = start + count
            tail = self.sola_buffer[start:end] * self.fade_out_window[start:end]
            output[:count] = tail.cpu().numpy()
            self._tail_remaining -= count
            self._clear_model_context()
            if not self._tail_remaining:
                self.sola_buffer.zero_()
        if self.soundfile is not None:
            self.soundfile.write(output)
        return output

    def _clear_model_context(self):
        model = self.vc_model
        model._formant_shifter = None
        model.convert_buffer.zero_()
        model.pitch_buffer.zero_()
        model.pitchf_buffer.zero_()

    def reset(self):
        self._clear_model_context()
        self.sola_buffer.zero_()
        self._tail_remaining = 0

    def prepare_index(self, rate):
        self.vc_model.pipeline.prepare_index(rate)

    def warmup(self, progress_cb=None, cancel_event=None, **kwargs):
        """Warm the full inference path before accepting microphone blocks."""
        model = self.vc_model
        vad, threshold = model.vad, model.input_sensitivity
        model.vad, model.input_sensitivity = None, -1
        phase = np.arange(self.block_frame, dtype=np.float32) * (
            2 * np.pi * 220 / AUDIO_SAMPLE_RATE
        )
        tone = 0.08 * np.sin(phase)
        try:
            for step in range(2):
                if cancel_event is not None and cancel_event.is_set():
                    raise InterruptedError("已取消模型预热")
                if progress_cb is not None:
                    progress_cb(f"正在预热 GPU 推理图 ({step + 1}/2)...")
                output, _ = self.process_audio(tone, **kwargs)
                if not np.isfinite(output).all():
                    raise RuntimeError("Model warmup produced non-finite audio")
        finally:
            model.vad, model.input_sensitivity = vad, threshold
        self.reset()
