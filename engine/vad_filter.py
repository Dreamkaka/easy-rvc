"""Combined dB Noise Gate + WebRTC Voice Activity Detector (VAD) for realtime RVC."""

import math
import numpy as np


def compute_rms_db(audio: np.ndarray) -> float:
    """Compute RMS level in dBFS (clamped to [-90.0, 0.0])."""
    if audio.size == 0:
        return -90.0
    rms = float(np.sqrt(np.mean(np.square(audio, dtype=np.float32))))
    if rms <= 1e-5:
        return -90.0
    return max(-90.0, min(0.0, 20.0 * math.log10(rms)))


class VADProcessor:
    """WebRTC VAD enhanced with FFT periodicity detection for sustained vowels/singing."""

    def __init__(self, sensitivity_mode=1, sample_rate=16000, frame_duration_ms=30, hangover_ms=200):
        import webrtcvad

        if sample_rate not in (8000, 16000, 32000, 48000):
            raise ValueError("VAD sample rate must be 8000, 16000, 32000, or 48000 Hz")
        if frame_duration_ms not in (10, 20, 30):
            raise ValueError("VAD frame duration must be 10, 20, or 30 ms")
        self.vad = webrtcvad.Vad(sensitivity_mode)
        self.sample_rate = sample_rate
        self.frame_length = int(sample_rate * (frame_duration_ms / 1000.0))
        self.hangover_samples = int(sample_rate * hangover_ms / 1000)
        self.remaining_samples = 0
        self.noise_rms = 0.0001
        self.window = np.hanning(self.frame_length)
        self.fft_size = 1 << (2 * self.frame_length - 1).bit_length()
        freqs = np.fft.rfftfreq(self.fft_size, 1.0 / sample_rate)
        self.voice_band = (freqs >= 70) & (freqs <= 4000)
        self.lags = np.arange(
            max(1, sample_rate // 1100), min(self.frame_length - 1, sample_rate // 70)
        )

    def _is_sustained_voice(self, frame) -> bool:
        frame = frame.astype(np.float64) / 32767.0
        frame -= frame.mean()
        if np.sqrt(np.mean(frame**2)) < max(0.001, self.noise_rms * 3.0):
            return False
        spectrum = np.abs(np.fft.rfft(frame * self.window, self.fft_size)) ** 2
        if spectrum[self.voice_band].sum() < spectrum.sum() * 0.75:
            return False
        corr = np.fft.irfft(np.abs(np.fft.rfft(frame, self.fft_size)) ** 2, self.fft_size)
        energy = np.concatenate(([0.0], np.cumsum(frame**2)))
        denom = np.sqrt(energy[-self.lags - 1] * (energy[-1] - energy[self.lags]))
        return bool((corr[self.lags] / np.maximum(denom, 1e-12)).max() >= 0.8)

    def _to_int16_frames(self, chunk: np.ndarray):
        if chunk.ndim > 1:
            chunk = chunk.flatten() if chunk.shape[1] == 1 else np.mean(chunk, axis=1)
        if chunk.size == 0:
            return chunk, np.empty(0, dtype=np.int16)
        if np.max(np.abs(chunk)) > 1.0:
            chunk = np.clip(chunk, -1.0, 1.0)
        pcm = (chunk * 32767.0).astype(np.int16)
        pad = (-len(pcm)) % self.frame_length
        if pad:
            pcm = np.pad(pcm, (0, pad))
        return chunk, pcm

    def observe_silence(self, chunk: np.ndarray) -> None:
        self.remaining_samples = 0
        chunk, pcm = self._to_int16_frames(chunk)
        if chunk.size == 0:
            return
        try:
            for start in range(0, len(pcm), self.frame_length):
                self.vad.is_speech(pcm[start : start + self.frame_length].tobytes(), self.sample_rate)
        except Exception:
            pass
        rms = float(np.sqrt(np.mean(np.square(chunk, dtype=np.float32))))
        self.noise_rms = 0.95 * self.noise_rms + 0.05 * min(rms, 0.01)

    def is_speech(self, chunk: np.ndarray) -> bool:
        chunk, pcm = self._to_int16_frames(chunk)
        if chunk.size == 0:
            return False
        try:
            for start in range(0, len(pcm), self.frame_length):
                frame = pcm[start : start + self.frame_length]
                if self.vad.is_speech(frame.tobytes(), self.sample_rate) or self._is_sustained_voice(frame):
                    self.remaining_samples = self.hangover_samples
                    return True
            keep_tail = self.remaining_samples > 0
            self.remaining_samples = max(0, self.remaining_samples - len(chunk))
            if not keep_tail:
                rms = float(np.sqrt(np.mean(chunk**2)))
                self.noise_rms = 0.95 * self.noise_rms + 0.05 * min(rms, 0.01)
            return keep_tail
        except Exception:
            return False


class NoiseGateVAD:
    """Filters background noise, breathing, keyboard clicks, and music when not speaking."""

    def __init__(self, sample_rate: int = 16000, threshold_db: float = -45.0, vad_enabled: bool = True, hangover_ms: int = 260):
        self.sample_rate = sample_rate
        self.threshold_db = float(threshold_db)
        self.vad_enabled = bool(vad_enabled)
        self.hangover_samples = int(sample_rate * hangover_ms / 1000)
        self._remaining = 0
        try:
            self._vad = VADProcessor(sensitivity_mode=1, sample_rate=sample_rate, frame_duration_ms=30, hangover_ms=0)
            self._backend_name = "webrtcvad+periodicity"
        except Exception:
            self._vad = None
            self._backend_name = "energy+band"

    @property
    def backend_name(self) -> str:
        return self._backend_name

    def _voice_band_ratio(self, audio_16k: np.ndarray) -> bool:
        if audio_16k.size < 64:
            return False
        spec = np.abs(np.fft.rfft(audio_16k * np.hanning(audio_16k.size))) ** 2
        total = float(spec.sum())
        if total <= 1e-12:
            return False
        freqs = np.fft.rfftfreq(audio_16k.size, 1.0 / self.sample_rate)
        return float(spec[(freqs >= 85.0) & (freqs <= 3800.0)].sum()) / total >= 0.62

    def check(self, audio_16k: np.ndarray) -> tuple[bool, float]:
        rms_db = compute_rms_db(audio_16k)
        above_gate = rms_db >= self.threshold_db
        if not above_gate:
            if self._vad is not None:
                self._vad.observe_silence(audio_16k)
        elif not self.vad_enabled or (
            self._vad.is_speech(audio_16k) if self._vad is not None else self._voice_band_ratio(audio_16k)
        ):
            self._remaining = self.hangover_samples
            return True, rms_db

        if self._remaining > 0:
            self._remaining = max(0, self._remaining - audio_16k.size)
            return True, rms_db
        return False, rms_db
