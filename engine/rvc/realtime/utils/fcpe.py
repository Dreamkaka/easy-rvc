"""FCPE's fixed inference mel transform without diagnostic GPU synchronizations."""

import os
import torch
import torch.nn.functional as F


@torch.no_grad()
def local_decoder(self, y, threshold=0.05, mask=True):
    """The same nine-bin decoder, with all index construction on the device in FP32."""
    y = y.float()
    batch, frames, _ = y.shape
    cents = self.cent_table.float()[None, None, :].expand(batch, frames, -1)
    confidence, peak = torch.max(y, dim=-1, keepdim=True)
    indices = (torch.arange(9, device=y.device) + peak - 4).clamp(0, self.out_dims - 1)
    selected_cents = torch.gather(cents, -1, indices)
    selected = torch.gather(y, -1, indices)
    result = torch.sum(selected_cents * selected, dim=-1, keepdim=True) / torch.sum(
        selected, dim=-1, keepdim=True
    ).clamp_min(1e-9)
    if mask:
        result = result * torch.where(confidence <= threshold, float("-inf"), 1.0)
    return result


class RealtimeMel(torch.nn.Module):
    def __init__(self, original):
        super().__init__()
        self.original = original
        device = original.mel_basis.device
        # FCPE constructs its window on the CPU before transferring it. Keep
        # exactly that window (rather than using CUDA's rounded coefficients).
        win = torch.hann_window(original.win_size).to(device)
        self.register_buffer("window", win)

        # On AMD ROCm/HIP, torch.stft triggers multi-second rocFFT JIT compilation on cold start.
        # Precomputing the exact windowed real DFT matrix computes the identical magnitude spectrum
        # in one tiny rocBLAS GEMM (<0.05 ms) with zero rocFFT startup latency.
        use_matrix_dft = (
            getattr(torch.version, "hip", None) is not None
            and device.type == "cuda"
            and original.n_fft == original.win_size
            and original.n_fft <= 2048
            and os.environ.get("EASY_RVC_DISABLE_MATRIX_DFT") != "1"
        )
        if use_matrix_dft:
            n_fft = int(original.n_fft)
            n_bins = n_fft // 2 + 1
            win_f64 = torch.hann_window(n_fft, dtype=torch.float64)
            k = torch.arange(n_bins, dtype=torch.float64)[:, None]
            n = torch.arange(n_fft, dtype=torch.float64)[None, :]
            angles = (2.0 * torch.pi / n_fft) * (k @ n)
            dft_cos = (torch.cos(angles) * win_f64[None, :]).T
            dft_sin = (-torch.sin(angles) * win_f64[None, :]).T
            dft_w = torch.cat((dft_cos, dft_sin), dim=1).to(device=device, dtype=torch.float32).contiguous()
            self.register_buffer("_dft_w", dft_w)
        else:
            self._dft_w = None

    @torch.no_grad()
    def forward(self, y, key_shift=0, speed=1, center=False, no_cache_window=False):
        if key_shift != 0 or speed != 1 or no_cache_window:
            return self.original(y, key_shift, speed, center, no_cache_window)
        mel = self.original
        y = y.squeeze(-1)
        left = (mel.win_size - mel.hop_length) // 2
        right = max(
            (mel.win_size - mel.hop_length + 1) // 2, mel.win_size - y.shape[-1] - left
        )
        y = F.pad(
            y.unsqueeze(1),
            (left, right),
            mode="reflect" if right < y.shape[-1] else "constant",
        ).squeeze(1)
        if self._dft_w is not None and not center:
            frames = y.unfold(-1, mel.n_fft, mel.hop_length)
            proj = frames @ self._dft_w
            re, im = proj.chunk(2, dim=-1)
            magnitude = torch.sqrt(re.pow(2) + im.pow(2) + 1e-9).transpose(-1, -2)
        else:
            spectrum = torch.stft(
                y,
                mel.n_fft,
                hop_length=mel.hop_length,
                win_length=mel.win_size,
                window=self.window,
                center=center,
                pad_mode="reflect",
                normalized=False,
                onesided=True,
                return_complex=True,
            )
            magnitude = torch.sqrt(spectrum.real.pow(2) + spectrum.imag.pow(2) + 1e-9)
        magnitude = (
            magnitude[:, :512, :]
            if mel.out_stft
            else torch.matmul(mel.mel_basis, magnitude)
        )
        # The upstream min/max checks only print warnings; removing them does
        # not clip, normalize, or otherwise change the samples or pitch output.
        return torch.log(torch.clamp(magnitude, min=mel.clip_val) * 1).transpose(-1, -2)
