from pathlib import Path

import faiss
import numpy as np
import torch
import torch.nn.functional as F


def circular_write(new_data: torch.Tensor, target: torch.Tensor) -> torch.Tensor:
    offset = new_data.shape[0]
    target[:-offset] = target[offset:].detach().clone()
    target[-offset:] = new_data
    return target


def frame(x: torch.Tensor, frame_length: int, hop_length: int, axis: int = -1):
    """
    Slice a tensor into overlapping frames using stride tricks.

    Args:
        x (torch.Tensor): Input tensor containing the signal data.
        frame_length (int): Number of samples in each frame.
        hop_length (int): Number of samples between consecutive frames.
        axis (int, optional): Axis along which framing is applied. Defaults to the last axis (-1).
    """

    if x.shape[axis] < frame_length or hop_length < 1:
        raise ValueError(
            "Target axis length must be >= frame_length and hop_length >= 1"
        )

    axis = axis % x.ndim
    if (
        axis != x.ndim - 1
    ):  # Move target axis to the last dimension for easier processing
        x = x.movedim(axis, -1)

    # Compute output shape and stride configuration
    size = x.shape[:-1] + (1 + (x.shape[-1] - frame_length) // hop_length, frame_length)
    stride = x.stride()[:-1] + (hop_length * x.stride()[-1], x.stride()[-1])

    xw = torch.as_strided(
        x, size=size, stride=stride
    )  # Create framed tensor without copying memory
    if axis != x.ndim - 1:  # Restore original axis order if needed
        xw = xw.movedim(-2, axis)

    return xw


def rms(
    y,
    frame_length: int = 2048,
    hop_length: int = 512,
    center: bool = True,
    pad_mode: str = "constant",
    dtype: torch.dtype = torch.float32,
    device: str = "cpu",
):
    """
    Compute the Root Mean Square (RMS) energy of an audio signal.

    Args:
        y (torch.Tensor or numpy.ndarray): Input audio signal.
        frame_length (int, optional): Length of each analysis frame. Defaults to 2048.
        hop_length (int, optional): Number of samples between frames. Defaults to 512.
        center (bool, optional): If True, pad the signal so frames are centered. Defaults to True.
        pad_mode (str, optional): Padding mode used when centering. Defaults to "constant".
        dtype (torch.dtype, optional): Tensor data type. Defaults to torch.float32.
        device (str, optional): Target device for computation. Defaults to "cpu".
    """

    # Convert input to tensor and move to target device/dtype
    y = (
        y.to(device=device, dtype=dtype)
        if torch.is_tensor(y)
        else torch.from_numpy(y.copy()).to(device=device, dtype=dtype)
    )

    if center:  # Pad signal so frames are centered
        y = torch.nn.functional.pad(
            y, (frame_length // 2, frame_length // 2), mode=pad_mode
        )

    x = frame(y, frame_length=frame_length, hop_length=hop_length)
    # Compute mean square energy per frame
    power = x.square().mean(dim=-1, keepdim=True)
    # Convert power to RMS
    result = power.sqrt().mT

    return result


class AudioProcessorTorch:
    """
    A class for processing audio signals, specifically for adjusting RMS levels.
    """

    def change_rms(
        source_audio: torch,
        source_rate: int,
        target_audio: torch,
        target_rate: int,
        rate: float,
        dtype=torch.float32,
        device="cpu",
    ):
        """
        Adjust the RMS level of target_audio to match the RMS of source_audio, with a given blending rate.

        Args:
            source_audio: The source audio signal as a Torch Tensor.
            source_rate: The sampling rate of the source audio.
            target_audio: The target audio signal to adjust.
            target_rate: The sampling rate of the target audio.
            rate: The blending rate between the source and target RMS levels.
            dtype (torch.dtype, optional): Tensor data type. Defaults to torch.float32.
            device (str, optional): Target device for computation. Defaults to "cpu".
        """
        # Calculate RMS of both audio data
        rms1 = rms(
            y=source_audio,
            frame_length=source_rate // 2 * 2,
            hop_length=source_rate // 2,
            device=device,
            dtype=dtype,
        )
        rms2 = rms(
            y=target_audio,
            frame_length=target_rate // 2 * 2,
            hop_length=target_rate // 2,
            device=device,
            dtype=dtype,
        )

        # Interpolate RMS to match target audio length
        rms1 = F.interpolate(
            rms1.unsqueeze(0),
            size=target_audio.shape[0],
            mode="linear",
        ).squeeze()
        rms2 = F.interpolate(
            rms2.unsqueeze(0),
            size=target_audio.shape[0],
            mode="linear",
        ).squeeze()
        rms2 = torch.maximum(rms2, torch.zeros_like(rms2) + 1e-6)

        # Adjust target audio RMS based on the source audio RMS
        adjusted_audio = target_audio * (
            torch.pow(rms1, 1 - rate) * torch.pow(rms2, rate - 1)
        )
        return adjusted_audio


class IndexWrapper:
    """Keep compact FAISS indices resident on GPU for CUDA-Graph-safe retrieval,
    falling back to CPU FAISS for oversized indices or CPU inference."""

    MAX_GPU_VECTORS = 250_000

    def __init__(self, index_path, dimensions):
        self.path = Path(index_path) if index_path else None
        self.dimensions = (dimensions,) if isinstance(dimensions, int) else dimensions
        self.unload()

    @property
    def loaded(self):
        return self._gpu_vecs_q is not None or self.index is not None

    @property
    def is_gpu(self):
        return self._gpu_vecs_q is not None

    @property
    def d(self):
        if self._gpu_vecs_q is not None:
            return int(self._gpu_vecs_q.shape[1])
        return int(self.index.d) if self.index is not None else 0

    def unload(self):
        self.index = None
        self._gpu_vecs_q = None
        self._gpu_scales = None
        self._gpu_norms = None
        self._gpu_dtype = torch.float16
        self.load_attempted = False

    def load(self, device=None, dtype=None):
        self.load_attempted = True
        if self.path is None:
            return
        try:
            # Python opens Unicode paths directly, including on Windows.
            with self.path.open("rb") as file:
                index = faiss.read_index(faiss.PyCallbackIOReader(file.read))
            if index.d not in self.dimensions or index.metric_type != faiss.METRIC_L2:
                raise ValueError(
                    f"expected an L2 index with feature dimensions {self.dimensions}; got {index.d}"
                )
            if not index.is_trained or not index.ntotal:
                raise ValueError("index has no searchable vectors")

            if (
                device is not None
                and str(device).startswith("cuda")
                and index.ntotal <= self.MAX_GPU_VECTORS
            ):
                try:
                    vecs = np.ascontiguousarray(index.reconstruct_n(0, index.ntotal), dtype=np.float32)
                    # Per-row symmetric INT8 quantization cuts GPU index VRAM by 50% while
                    # keeping retrieval accurate and 100% CUDA/HIP Graph compatible.
                    max_abs = np.maximum(np.max(np.abs(vecs), axis=1, keepdims=True), 1e-6)
                    scales = (max_abs / 127.0).astype(np.float32)
                    vecs_q = np.clip(np.rint(vecs / scales), -127, 127).astype(np.int8)
                    # Compute norms from the quantized vectors so L2 distances stay exact & non-negative.
                    norms = np.sum((vecs_q.astype(np.float32) * scales) ** 2, axis=1).astype(np.float32)
                    gpu_dtype = (
                        dtype
                        if dtype in (torch.float16, torch.bfloat16, torch.float32)
                        else torch.float16
                    )
                    self._gpu_dtype = gpu_dtype
                    self._gpu_vecs_q = torch.from_numpy(vecs_q).to(device=device)
                    self._gpu_scales = torch.from_numpy(scales.squeeze(1)).to(
                        device=device, dtype=torch.float32
                    )
                    self._gpu_norms = torch.from_numpy(norms).to(
                        device=device, dtype=torch.float32
                    )
                    self.index = None
                    return
                except Exception as gpu_err:
                    print(f"GPU index preload fell back to CPU FAISS ({gpu_err})")
                    self._gpu_vecs_q = None
                    self._gpu_scales = None
                    self._gpu_norms = None

            ivf = faiss.try_extract_index_ivf(index)
            if ivf is not None:
                ivf.nprobe = min(48, ivf.nlist)
            # OpenMP settings apply to this worker thread.
            faiss.omp_set_num_threads(2)
            self.index = index
        except (OSError, RuntimeError, ValueError) as error:
            print(f"Voice index unavailable ({self.path}): {error}")

    def retrieve(self, query):
        if not query.numel():
            return None
        if self._gpu_vecs_q is not None:
            # Compute INT8 dot products in FP32 so 768-dim sums (up to ~127*768) never overflow FP16.
            q_f32 = query.float()
            q_norm = (q_f32 * q_f32).sum(dim=1, keepdim=True)
            total = int(self._gpu_vecs_q.shape[0])
            k = min(8, total)
            chunk_rows = 8192

            if total <= chunk_rows:
                dots = (q_f32 @ self._gpu_vecs_q.float().T) * self._gpu_scales.unsqueeze(0)
                dists = (q_norm + self._gpu_norms.unsqueeze(0) - 2.0 * dots).clamp_min_(1e-8)
                top_dists, top_idx = torch.topk(dists, k=k, dim=1, largest=False)
            else:
                # Chunked exact top-k avoids materializing the full [N, D] FP32 matrix on VRAM.
                top_dists = None
                top_idx = None
                for start in range(0, total, chunk_rows):
                    end = min(start + chunk_rows, total)
                    c_q = self._gpu_vecs_q[start:end]
                    c_s = self._gpu_scales[start:end]
                    c_n = self._gpu_norms[start:end]
                    dots = (q_f32 @ c_q.float().T) * c_s.unsqueeze(0)
                    dists = (q_norm + c_n.unsqueeze(0) - 2.0 * dots).clamp_min_(1e-8)
                    ck = min(k, end - start)
                    cd, ci = torch.topk(dists, k=ck, dim=1, largest=False)
                    ci = ci + start
                    if top_dists is None:
                        top_dists, top_idx = cd, ci
                    else:
                        cat_d = torch.cat((top_dists, cd), dim=1)
                        cat_i = torch.cat((top_idx, ci), dim=1)
                        top_dists, sel = torch.topk(cat_d, k=k, dim=1, largest=False)
                        top_idx = torch.gather(cat_i, 1, sel)

            weights = top_dists.reciprocal().square()
            weights = weights / weights.sum(dim=1, keepdim=True).clamp_min_(1e-12)
            neighbors = (
                self._gpu_vecs_q[top_idx].float()
                * self._gpu_scales[top_idx].unsqueeze(-1)
            )
            return (neighbors * weights.unsqueeze(-1)).sum(dim=1).to(dtype=query.dtype)

        features = query.float().cpu().contiguous().numpy()
        try:
            scores, ids, vectors = self.index.search_and_reconstruct(
                features, min(8, self.index.ntotal)
            )
        except (RuntimeError, ValueError) as error:
            print(f"Voice index search failed ({self.path}): {error}")
            self.index = None
            return None

        valid = (ids >= 0) & np.isfinite(scores) & np.isfinite(vectors).all(axis=2)
        if not valid.any():
            return None
        vectors[~valid] = 0
        weights = np.where(valid, np.maximum(scores, 1e-8), np.inf)
        # Use the normalized inverse-square weighting of the L2 distances.
        weights = np.reciprocal(weights) ** 2
        totals = weights.sum(axis=1)
        blended = np.einsum("qk,qkd->qd", weights, vectors)
        matched = totals > 0
        blended[matched] /= totals[matched, None]
        blended[~matched] = features[~matched]
        return torch.from_numpy(blended).to(device=query.device, dtype=query.dtype)
