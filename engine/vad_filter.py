"""Combined dB Noise Gate + Voice Activity Detector (VAD) for realtime RVC."""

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


class NoiseGateVAD:
    """Filters out background noise, breathing, keyboard clicks, and music when not speaking.

    Uses WebRTC VAD with a periodicity check and falls back to a voice-band gate.
    """

    def __init__(
        self,
        sample_rate: int = 16000,
        threshold_db: float = -45.0,
        vad_enabled: bool = True,
        hangover_ms: int = 260,
    ):
        self.sample_rate = sample_rate
        self.threshold_db = float(threshold_db)
        self.vad_enabled = bool(vad_enabled)
        self.hangover_samples = int(sample_rate * hangover_ms / 1000)
        self._remaining = 0
        self._backend_name = "gate_only"
        self._vad = None

        self._init_vad()

    def _init_vad(self) -> None:
        # Try Applio's enhanced WebRTC VAD (includes sustained-voice FFT periodicity check)
        try:
            from rvc.realtime.utils.vad import VADProcessor

            self._vad = VADProcessor(
                sensitivity_mode=1,
                sample_rate=self.sample_rate,
                frame_duration_ms=30,
                hangover_ms=0,
            )
            self._backend_name = "webrtcvad+periodicity"
            return
        except Exception:
            pass

        self._vad = None
        self._backend_name = "energy+band"

    @property
    def backend_name(self) -> str:
        return self._backend_name

    def _voice_band_ratio(self, audio_16k: np.ndarray) -> bool:
        """Fallback heuristic: human speech concentrates energy in 85 Hz - 3800 Hz."""
        if audio_16k.size < 64:
            return False
        spec = np.abs(np.fft.rfft(audio_16k * np.hanning(audio_16k.size))) ** 2
        total = float(spec.sum())
        if total <= 1e-12:
            return False
        freqs = np.fft.rfftfreq(audio_16k.size, 1.0 / self.sample_rate)
        voice_energy = float(spec[(freqs >= 85.0) & (freqs <= 3800.0)].sum())
        return (voice_energy / total) >= 0.62

    def _adapt_vad_silence(self, audio_16k: np.ndarray) -> None:
        if self._vad is None:
            return
        self._vad.observe_silence(audio_16k)

    def check(self, audio_16k: np.ndarray) -> tuple[bool, float]:
        """Return `(allow_audio, rms_db)`."""
        rms_db = compute_rms_db(audio_16k)
        above_gate = rms_db >= self.threshold_db

        if not self.vad_enabled:
            if above_gate:
                self._remaining = self.hangover_samples
                return True, rms_db
            self._adapt_vad_silence(audio_16k)
            if self._remaining > 0:
                self._remaining = max(0, self._remaining - audio_16k.size)
                return True, rms_db
            return False, rms_db

        if not above_gate:
            self._adapt_vad_silence(audio_16k)
            if self._remaining > 0:
                self._remaining = max(0, self._remaining - audio_16k.size)
                return True, rms_db
            return False, rms_db

        if self._vad is not None:
            is_speech = bool(self._vad.is_speech(audio_16k))
        else:
            is_speech = self._voice_band_ratio(audio_16k)

        if is_speech:
            self._remaining = self.hangover_samples
            return True, rms_db

        if self._remaining > 0:
            self._remaining = max(0, self._remaining - audio_16k.size)
            return True, rms_db

        return False, rms_db
