"""Read PCM from the Windows application-loopback helper."""

from contextlib import suppress
import os
import subprocess
import threading

import numpy as np


class AppAudioStream:
    def __init__(self, helper, pid, output_rate, channels, buffer):
        self.channels = channels
        self.buffer = buffer
        self._ready = threading.Event()
        self._ended = threading.Event()
        self._error = None
        self._resampler = None
        if output_rate != 48000:
            import soxr

            self._resampler = soxr.ResampleStream(48000, output_rate, channels, dtype="float32")

        self._process = subprocess.Popen(
            [helper, "--capture-app-audio", str(pid), str(os.getpid())],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        self._thread = threading.Thread(target=self._read, daemon=True, name="easy-rvc-app-audio")
        self._thread.start()
        if not self._ready.wait(7):
            self.close()
            raise RuntimeError("应用音频采集启动超时")
        if self._error:
            error = self._error
            self.close()
            raise RuntimeError(error)

    def _read(self):
        try:
            with self._process.stdout as stdout:
                if stdout.read(8) != b"ERVCPCM1":
                    message = self._process.stderr.read(2048).decode("utf-8", errors="replace").strip()
                    raise RuntimeError(message or "无法打开应用音源")
                self._ready.set()
                while data := stdout.read(1920):  # 10 ms of stereo PCM16 at 48 kHz
                    audio = np.frombuffer(data[: len(data) // 4 * 4], dtype="<i2")
                    audio = audio.reshape(-1, 2).astype(np.float32) / 32768.0
                    if self.channels == 1:
                        audio = audio.mean(axis=1, keepdims=True)
                    if self._resampler is not None:
                        audio = self._resampler.resample_chunk(audio)
                    self.buffer.write(audio)
                if self._resampler is not None:
                    tail = self._resampler.resample_chunk(
                        np.empty((0, self.channels), dtype=np.float32), last=True
                    )
                    self.buffer.write(tail)
        except (OSError, ValueError, RuntimeError) as error:
            self._error = str(error)
        finally:
            self._ended.set()
            self._ready.set()

    @property
    def active(self):
        return not self._ended.is_set() or self.buffer.has_audio()

    def pull_frames(self, frames, volume):
        audio = np.empty((frames, self.channels), dtype=np.float32)
        self.buffer.read_into(audio)
        audio *= volume
        return audio

    def close(self):
        if self._process.poll() is None:
            with suppress(OSError):
                self._process.kill()
        with suppress(OSError, subprocess.TimeoutExpired):
            self._process.wait(timeout=1)
        self._thread.join(timeout=0.5)
        with suppress(OSError):
            self._process.stderr.close()
