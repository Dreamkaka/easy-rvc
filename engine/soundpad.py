"""Thread-safe local audio playback track for Soundpad (bypasses RVC voice conversion)."""

import os
import threading
import numpy as np


TARGET_SR = 48000


def _decode_audio_48k_mono(file_path: str) -> np.ndarray:
    """Decode WAV/FLAC/OGG/MP3/M4A into 48 kHz mono float32 numpy array."""
    if not os.path.isfile(file_path):
        raise FileNotFoundError(f"Audio file not found: {file_path}")

    audio = None
    sr = None

    # Fast path via soundfile (WAV, FLAC, OGG, MP3 on newer libsndfile)
    try:
        import soundfile as sf

        data, sr = sf.read(file_path, dtype="float32", always_2d=True)
        audio = data.mean(axis=1)
    except Exception:
        audio = None

    # Fallback via librosa / audioread / av for M4A, AAC, etc.
    if audio is None:
        try:
            import librosa

            audio, sr = librosa.load(file_path, sr=TARGET_SR, mono=True)
            return np.asarray(audio, dtype=np.float32)
        except Exception as err:
            raise RuntimeError(f"Failed to decode audio '{file_path}': {err}") from err

    if sr != TARGET_SR:
        try:
            import soxr

            audio = soxr.resample(audio, sr, TARGET_SR, quality="HQ")
        except Exception:
            # Linear interpolation fallback if soxr is unavailable
            new_len = int(round(len(audio) * TARGET_SR / float(sr)))
            if new_len <= 0:
                return np.zeros(0, dtype=np.float32)
            x_old = np.linspace(0.0, 1.0, len(audio), endpoint=False)
            x_new = np.linspace(0.0, 1.0, new_len, endpoint=False)
            audio = np.interp(x_new, x_old, audio)

    audio = np.asarray(audio, dtype=np.float32)
    peak = float(np.max(np.abs(audio))) if audio.size > 0 else 0.0
    if peak > 1.0:
        audio = audio / peak
    return audio


class SoundpadPlayer:
    """Plays decoded audio directly into the virtual mic mixer without RVC processing."""

    def __init__(self, target_sr: int = TARGET_SR):
        self.target_sr = target_sr
        self._lock = threading.Lock()
        self._cache: dict[str, np.ndarray] = {}
        self._buffer: np.ndarray | None = None
        self._cursor: int = 0
        self._current_path: str | None = None
        self.volume: float = 0.85
        self.monitor_enabled: bool = True

    def play(self, file_path: str) -> str:
        norm = os.path.abspath(file_path)
        audio = self._cache.get(norm)
        if audio is None:
            audio = _decode_audio_48k_mono(norm)
            # Keep cache bounded to 24 clips to keep RAM lean
            if len(self._cache) >= 24:
                self._cache.pop(next(iter(self._cache)))
            self._cache[norm] = audio

        with self._lock:
            self._buffer = audio
            self._cursor = 0
            self._current_path = norm
        return os.path.basename(norm)

    def stop(self) -> None:
        with self._lock:
            self._buffer = None
            self._cursor = 0
            self._current_path = None

    @property
    def is_playing(self) -> bool:
        with self._lock:
            return self._buffer is not None and self._cursor < len(self._buffer)

    @property
    def current_path(self) -> str | None:
        with self._lock:
            if self._buffer is None or self._cursor >= len(self._buffer):
                return None
            return self._current_path

    def pull_frames(self, num_frames: int) -> np.ndarray | None:
        """Pull `num_frames` mono float32 samples scaled by `self.volume`, or None if idle."""
        with self._lock:
            if self._buffer is None or self._cursor >= len(self._buffer):
                self._buffer = None
                self._current_path = None
                return None

            end = self._cursor + num_frames
            chunk = self._buffer[self._cursor : end]
            self._cursor = end
            if self._cursor >= len(self._buffer):
                self._buffer = None
                self._current_path = None

            out = np.zeros(num_frames, dtype=np.float32)
            out[: len(chunk)] = chunk * float(self.volume)
            return out


def soft_mix(voice: np.ndarray, sfx: np.ndarray | None) -> np.ndarray:
    """Mix voice and Soundpad tracks with gentle soft-clipping to prevent harsh distortion."""
    if sfx is None:
        return np.clip(voice, -1.0, 1.0)
    mixed = voice + sfx
    peak = float(np.max(np.abs(mixed))) if mixed.size else 0.0
    if peak <= 0.95:
        return mixed
    # Smooth knee compression above 0.95
    return np.tanh(mixed).astype(np.float32)
