"""Thread-safe local audio playback track for Soundpad (bypasses RVC voice conversion)."""

import os
import threading
from collections import OrderedDict
import numpy as np


TARGET_SR = 48000


def _resample(audio, src, dst):
    if src == dst or not audio.size:
        return audio
    try:
        import soxr

        return soxr.resample(audio, src, dst, quality="HQ")
    except (ImportError, ValueError):
        length = round(audio.size * dst / src)
        positions = np.arange(length, dtype=np.float64) * (src / dst)
        return np.interp(positions, np.arange(audio.size), audio).astype(np.float32)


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
        except Exception as err:
            raise RuntimeError(f"Failed to decode audio '{file_path}': {err}") from err

    audio = np.asarray(_resample(audio, sr, TARGET_SR), dtype=np.float32)
    peak = float(np.max(np.abs(audio))) if audio.size > 0 else 0.0
    if peak > 1.0:
        audio = audio / peak
    return audio


class SoundpadPlayer:
    """Plays decoded audio directly into the virtual mic mixer without RVC processing."""

    def __init__(self):
        self._lock = threading.Lock()
        self._cache = OrderedDict()
        self._cache_bytes = 0
        self._tracks = [None, None]
        self._cursors = [0, 0]
        self._current_path: str | None = None
        self._playback_id = None
        self._app_source = None
        self.volume: float = 0.85
        self.monitor_enabled: bool = True

    def play(self, file_path: str, output_sr=TARGET_SR, monitor_sr=None, playback_id=None) -> str:
        norm = os.path.abspath(file_path)
        stat = os.stat(norm)
        key = (norm, stat.st_size, stat.st_mtime_ns)
        audio = self._cache.get(key)
        if audio is None:
            audio = _decode_audio_48k_mono(norm)
            budget = 32 * 1024**2
            if audio.nbytes <= budget:
                while self._cache and (
                    self._cache_bytes + audio.nbytes > budget or len(self._cache) >= 24
                ):
                    _, evicted = self._cache.popitem(last=False)
                    self._cache_bytes -= evicted.nbytes
                self._cache[key] = audio
                self._cache_bytes += audio.nbytes
        else:
            self._cache.move_to_end(key)

        output = _resample(audio, TARGET_SR, output_sr)
        monitor = None
        if monitor_sr is not None:
            monitor = output if monitor_sr == output_sr else _resample(audio, TARGET_SR, monitor_sr)
        with self._lock:
            self._tracks[:] = [output, monitor]
            self._cursors[:] = [0, 0]
            self._current_path = norm
            self._playback_id = playback_id
        return os.path.basename(norm)

    def use_app_audio(self, source, name, playback_id):
        with self._lock:
            self._app_source = source
            self._current_path = name
            self._playback_id = playback_id

    def stop(self) -> None:
        with self._lock:
            source, self._app_source = self._app_source, None
            self._tracks[:] = [None, None]
            self._cursors[:] = [0, 0]
            self._current_path = None
            self._playback_id = None
        if source is not None:
            source.close()

    @property
    def is_playing(self) -> bool:
        return self.current_path is not None

    @property
    def current_path(self) -> str | None:
        return self.playback_state()[1]

    def playback_state(self):
        with self._lock:
            source = self._app_source
            playing = source.active if source is not None else self._tracks[0] is not None
            path = self._current_path if playing else None
            return self._playback_id, path

    def pull_frames(self, num_frames: int, *, monitor=False) -> np.ndarray | None:
        """Pull float32 samples at the output rate, or None when idle."""
        with self._lock:
            source = self._app_source
            volume = self.volume
        if source is not None:
            # The selected app already plays to its local headphones/speakers.
            return source.pull_frames(num_frames, volume) if not monitor and source.active else None

        with self._lock:
            track = int(monitor)
            audio = self._tracks[track]
            if audio is None:
                return None
            start = self._cursors[track]
            if start >= audio.size:
                self._tracks[track] = None
                return None
            end = start + num_frames
            chunk = audio[start:end]
            self._cursors[track] = end
            audible = not monitor or self.monitor_enabled
            volume = self.volume

        if not audible:
            return None
        out = np.zeros(num_frames, dtype=np.float32)
        np.multiply(chunk, volume, out=out[: chunk.size])
        return out


def soft_mix(voice: np.ndarray, sfx: np.ndarray | None) -> np.ndarray:
    """Mix voice and Soundpad tracks with gentle soft-clipping to prevent harsh distortion."""
    if sfx is None:
        return np.clip(voice, -1.0, 1.0)
    mixed = voice + sfx
    peak = float(np.max(np.abs(mixed))) if mixed.size else 0.0
    if peak <= 0.95:
        return mixed
    amplitude = np.abs(mixed)
    excess = np.maximum(amplitude - 0.95, 0.0)
    return np.copysign(amplitude - excess + excess / (1 + 20 * excess), mixed)
