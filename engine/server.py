"""Easy-RVC Realtime Audio + Soundpad IPC Daemon.

Communicates with the Rust GPUI frontend via JSON-Lines over stdin/stdout.
Uses trimmed Applio RVC realtime worker + WASAPI audio I/O + Soundpad dual-track mixer.
"""

import gc
import hashlib
import json
import os
import queue
import shutil
import sys
import tempfile
import threading
import time
import traceback

ENGINE_DIR = os.path.dirname(os.path.abspath(__file__))
if ENGINE_DIR not in sys.path:
    sys.path.insert(0, ENGINE_DIR)
os.chdir(ENGINE_DIR)

# Inherited by spawned RVC worker: skip slow MIOpen exhaustive search & log spam on AMD ROCm
os.environ.setdefault("MIOPEN_FIND_MODE", "2")
os.environ.setdefault("MIOPEN_DEBUG_DISABLE_FIND_DB", "1")
os.environ.setdefault("MIOPEN_LOG_LEVEL", "0")
os.environ.setdefault("MIOPEN_ENABLE_LOGGING", "0")
os.environ.setdefault("DISABLE_ADDMM_CUDA_LT", "1")
os.environ.setdefault("AMD_COMGR_CACHE", "0")

# Ensure UTF-8 stdio on Chinese/non-UTF8 Windows locales before anything reads/writes
for _stream in (sys.stdin, sys.stdout, sys.stderr):
    try:
        if hasattr(_stream, "reconfigure"):
            _stream.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

# Keep stdout strictly reserved for JSON-Lines IPC messages
_REAL_STDOUT = sys.stdout
sys.stdout = sys.stderr

import numpy as np
try:
    import soxr as _soxr
except Exception:
    _soxr = None

from soundpad import SoundpadPlayer, TARGET_SR, soft_mix
from vad_filter import NoiseGateVAD, compute_rms_db

_IPC_LOCK = threading.Lock()


def emit(event: dict) -> None:
    line = json.dumps(event, ensure_ascii=True)
    with _IPC_LOCK:
        _REAL_STDOUT.write(line + "\n")
        _REAL_STDOUT.flush()


def log(msg: str) -> None:
    emit({"type": "log", "message": str(msg)})


# Latency presets mapped to (block_seconds, crossfade_seconds, extra_context_seconds)
LATENCY_PRESETS = {
    "fast": (0.16, 0.05, 0.35),
    "balanced": (0.28, 0.08, 0.50),
    "quality": (0.44, 0.10, 0.80),
}


def _find_device_by_name(sd, name: str | None, kind: str) -> int | None:
    """Resolve a sounddevice index preferring WASAPI host API."""
    devices = sd.query_devices()
    hostapis = sd.query_hostapis()

    def api_rank(d) -> int:
        api_name = hostapis[d["hostapi"]]["name"].upper()
        if "WASAPI" in api_name:
            return 0
        if "WDM-KS" in api_name:
            return 1
        if "DIRECTSOUND" in api_name:
            return 2
        return 3

    key = "max_input_channels" if kind == "input" else "max_output_channels"
    candidates = [
        (idx, d) for idx, d in enumerate(devices) if d.get(key, 0) > 0
    ]
    candidates.sort(key=lambda pair: api_rank(pair[1]))

    if name:
        target = name.lower()
        for idx, d in candidates:
            if d["name"].lower() == target:
                return idx
        for idx, d in candidates:
            if target in d["name"].lower() or d["name"].lower() in target:
                return idx

    # Default fallback:
    # - input: skip virtual cables & dummy mics
    # - output: pick VB-CABLE internal render endpoint (skip 16ch)
    # - monitor: pick real physical headset/speaker (skip virtual cables)
    if kind == "input":
        for idx, d in candidates:
            low = d["name"].lower()
            if (
                "cable output" not in low
                and "vb-audio" not in low
                and "easy-rvc" not in low
                and "(mic device)" not in low
                and "virtual" not in low
                and "uu远程" not in low
            ):
                return idx
    elif kind == "monitor":
        for idx, d in candidates:
            low = d["name"].lower()
            if (
                "vb-audio" not in low
                and "cable " not in low
                and "easy-rvc" not in low
                and "virtual" not in low
                and "uu远程" not in low
            ):
                return idx
    else:
        for idx, d in candidates:
            low = d["name"].lower()
            if "16ch" not in low and ("cable input" in low or "easy-rvc" in low or "vb-audio" in low):
                return idx

    default_pair = sd.default.device
    default_idx = default_pair[0] if kind == "input" else default_pair[1]
    return int(default_idx) if default_idx is not None and default_idx >= 0 else None


_ML_IMPORTS_DONE = False


def _ensure_ml_imports() -> None:
    """Pre-import PyTorch/ROCm, FAISS, and HuggingFace HubertModel on the main thread
    BEFORE starting PortAudio WASAPI streams and blocking on piped stdin.
    Prevents a Windows DLL loader-lock deadlock inside faiss._swigfaiss."""
    global _ML_IMPORTS_DONE
    if _ML_IMPORTS_DONE:
        return
    import rvc.lib.zluda  # noqa: F401
    from rvc.realtime.core import VoiceChanger  # noqa: F401
    from transformers import HubertModel  # noqa: F401

    _ML_IMPORTS_DONE = True


class AudioRingBuffer:
    """Thread-safe float32 mono FIFO ring buffer bridging RVC blocks to arbitrary WASAPI callback sizes."""

    def __init__(self, max_samples: int = 96000):
        self._lock = threading.Lock()
        self._buf = np.zeros(0, dtype=np.float32)
        self._max_samples = max(4800, int(max_samples))

    def clear(self) -> None:
        with self._lock:
            self._buf = np.zeros(0, dtype=np.float32)

    def write(self, samples: np.ndarray) -> None:
        if samples is None or samples.size == 0:
            return
        arr = np.asarray(samples, dtype=np.float32).reshape(-1)
        with self._lock:
            if self._buf.size == 0:
                self._buf = arr.copy()
            else:
                self._buf = np.concatenate((self._buf, arr))
            if self._buf.size > self._max_samples:
                # Drop oldest buffered audio to keep realtime latency bounded
                self._buf = self._buf[-self._max_samples :]

    def read(self, frames: int) -> np.ndarray:
        out = np.zeros(frames, dtype=np.float32)
        with self._lock:
            avail = self._buf.size
            if avail == 0:
                return out
            if avail >= frames:
                out[:] = self._buf[:frames]
                self._buf = self._buf[frames:]
            else:
                out[:avail] = self._buf
                self._buf = np.zeros(0, dtype=np.float32)
        return out


def _ensure_ascii_index_path(index_path: str) -> str:
    """FAISS C++ FileIOReader on Windows fails on non-ASCII (e.g. Chinese) paths.
    Mirror non-ASCII `.index` files to an ASCII cache path in %TEMP%."""
    if not index_path or not os.path.isfile(index_path):
        return ""
    try:
        index_path.encode("ascii")
        return index_path
    except UnicodeEncodeError:
        stat = os.stat(index_path)
        sig = hashlib.md5(
            f"{os.path.abspath(index_path)}|{stat.st_size}|{stat.st_mtime_ns}".encode("utf-8")
        ).hexdigest()[:16]
        cache_dir = os.path.join(tempfile.gettempdir(), "easy_rvc_idx")
        os.makedirs(cache_dir, exist_ok=True)
        dst = os.path.join(cache_dir, f"{sig}.index")
        if not os.path.isfile(dst):
            shutil.copy2(index_path, dst)
        return dst


def _ensure_rvc_prerequisites() -> None:
    """Download required ContentVec + FCPE/RMVPE weights on first launch if missing."""
    try:
        from rvc.lib.tools.prerequisites_download import (
            download_mapping_files,
            embedders_list,
            is_downloaded,
            folder_mapping_list,
        )

        needed = [
            ("predictors/", ["fcpe.pt", "rmvpe.pt"]),
            *embedders_list,
        ]
        missing = False
        for folder, files in needed:
            local_dir = folder_mapping_list.get(folder, "")
            for fname in files:
                if not is_downloaded(os.path.join(local_dir, fname)):
                    missing = True
                    break
        if missing:
            log("首次运行：正在自动下载 RVC 基础推理组件 (ContentVec / FCPE / RMVPE)...")
            from tqdm import tqdm

            with tqdm(total=0, disable=True) as bar:
                download_mapping_files(needed, bar)
            log("基础推理组件下载完成。")
    except Exception as err:
        log(f"基础组件检查跳过或失败（若本地已有模型可忽略）: {err}")


def _read_model_vram_mb() -> float:
    """Return GPU VRAM (in MB) reserved by this process's PyTorch/ROCm RVC model."""
    torch_mod = sys.modules.get("torch")
    if torch_mod is None:
        return 0.0
    try:
        if torch_mod.cuda.is_available():
            return round(float(torch_mod.cuda.memory_reserved()) / (1024.0 * 1024.0), 1)
    except Exception:
        pass
    return 0.0


class ThreadedRvcWorker:
    """In-process GPU inference worker thread (avoids Windows mp.spawn deadlocks inside piped daemons;
    PyTorch ROCm/CUDA kernels release the GIL so PortAudio callbacks never block)."""

    def __init__(self, vc_kwargs: dict):
        self._vc_kwargs = vc_kwargs
        self._input_q: queue.Queue = queue.Queue(maxsize=2)
        self._output_q: queue.Queue = queue.Queue(maxsize=2)
        self._config_q: queue.Queue = queue.Queue()
        self._stop = threading.Event()
        self._ready = threading.Event()
        self.error: str | None = None
        self.vram_mb: float = 0.0
        self._thread: threading.Thread | None = None

    @property
    def ready(self) -> bool:
        return self._ready.is_set()

    def is_alive(self) -> bool:
        return self._thread is not None and self._thread.is_alive()

    def start(self) -> None:
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=3.0)
            self._thread = None

    def submit(self, audio_in: np.ndarray, params: dict) -> None:
        # Keep only the freshest audio block to minimize latency
        try:
            self._input_q.put_nowait((audio_in, params))
        except queue.Full:
            try:
                self._input_q.get_nowait()
            except queue.Empty:
                pass
            try:
                self._input_q.put_nowait((audio_in, params))
            except queue.Full:
                pass

    def retrieve(self):
        result = None
        while True:
            try:
                result = self._output_q.get_nowait()
            except queue.Empty:
                break
        return result

    def wait_result(self, timeout: float = 0.16):
        """Wait briefly for the freshest GPU-converted block so short words are never dropped."""
        try:
            result = self._output_q.get(timeout=timeout)
        except queue.Empty:
            return None
        # Drain if a newer result arrived right after
        while True:
            try:
                result = self._output_q.get_nowait()
            except queue.Empty:
                break
        return result

    def send_config(self, cfg: dict) -> None:
        try:
            self._config_q.put_nowait(cfg)
        except queue.Full:
            pass

    def _run(self) -> None:
        vc = None
        try:
            import rvc.lib.zluda  # noqa: F401 - AMD ROCm/ZLUDA optimizations
            from rvc.realtime.core import VoiceChanger

            vc = VoiceChanger(**self._vc_kwargs)
            # Run 2 real non-zero warmup passes so Realtime.inference does NOT short-circuit
            # on silence and actually compiles all ROCm/CUDA GPU kernels before ready!
            t = np.arange(vc.block_frame, dtype=np.float32) / float(TARGET_SR)
            dummy = (0.08 * np.sin(2.0 * np.pi * 220.0 * t)).astype(np.float32)
            idx_rate = float(self._vc_kwargs.get("index_rate", 0.0))
            for _ in range(2):
                vc.process_audio(dummy, index_rate=idx_rate)
            # Zero buffers cleanly after warmup so no tone leaks into real voice
            for buf in (
                vc.vc_model.audio_buffer,
                vc.vc_model.convert_buffer,
                vc.vc_model.pitch_buffer,
                vc.vc_model.pitchf_buffer,
                vc.sola_buffer,
            ):
                buf.zero_()
            vc._tail_remaining = 0
            self.vram_mb = _read_model_vram_mb()
            self._ready.set()
        except Exception as err:
            self.error = f"{err}"
            log(f"RVC 模型初始化异常: {err}")
            return

        try:
            while not self._stop.is_set():
                while True:
                    try:
                        cfg = self._config_q.get_nowait()
                        if "index_rate" in cfg and vc.vc_model and vc.vc_model.pipeline:
                            vc.vc_model.pipeline.prepare_index(float(cfg["index_rate"]))
                    except queue.Empty:
                        break
                    except Exception:
                        break

                try:
                    audio_in, params = self._input_q.get(timeout=0.05)
                except queue.Empty:
                    continue

                try:
                    t0 = time.perf_counter()
                    out_audio, vol = vc.process_audio(audio_in, **params)
                    perf_ms = (time.perf_counter() - t0) * 1000.0
                    self.vram_mb = _read_model_vram_mb()
                    while True:
                        try:
                            self._output_q.get_nowait()
                        except queue.Empty:
                            break
                    self._output_q.put_nowait((out_audio, vol, perf_ms, 0))
                except Exception as err:
                    log(f"RVC 推理帧异常: {err}")
        finally:
            try:
                del vc
                gc.collect()
                torch_mod = sys.modules.get("torch")
                if torch_mod is not None and torch_mod.cuda.is_available():
                    torch_mod.cuda.empty_cache()
            except Exception:
                pass
            self.vram_mb = 0.0


class RealtimeAudioEngine:
    def __init__(self):
        self.soundpad = SoundpadPlayer(TARGET_SR)
        self.running = False
        self.voice_enabled = True
        self.monitor_enabled = False
        self.pitch = 0
        self.f0_method = "fcpe"
        self.index_rate = 0.5
        self.threshold_db = -45.0
        self.vad_enabled = True
        self.latency_mode = "balanced"
        self.model_path = ""
        self.index_path = ""

        self._lock = threading.Lock()
        self._in_stream = None
        self._out_stream = None
        self._mon_stream = None
        self._vc_worker = None
        self._out_buf = AudioRingBuffer(max_samples=int(TARGET_SR * 0.75))
        self._mon_buf = AudioRingBuffer(max_samples=int(TARGET_SR * 0.75))
        self._gate = NoiseGateVAD(sample_rate=16000, threshold_db=-45.0, vad_enabled=True)
        self._last_metric_ts = 0.0
        self._input_sr = TARGET_SR
        self._output_sr = TARGET_SR
        self._mon_sr = TARGET_SR
        self._block_frame = int(TARGET_SR * 0.28)
        self._block_sec = 0.28
        self._rvc_ready = False
        self._load_gen = 0
        self._last_perf_ms = 0.0

    def _resample(self, data: np.ndarray, src_sr: int, dst_sr: int) -> np.ndarray:
        if src_sr == dst_sr or data.size == 0:
            return data
        if _soxr is not None:
            try:
                return _soxr.resample(data, src_sr, dst_sr, quality="LQ").astype(np.float32)
            except Exception:
                pass
        n = int(round(data.size * dst_sr / float(src_sr)))
        if n <= 0:
            return np.zeros(0, dtype=np.float32)
        x_old = np.linspace(0.0, 1.0, data.size, endpoint=False)
        x_new = np.linspace(0.0, 1.0, n, endpoint=False)
        return np.interp(x_new, x_old, data).astype(np.float32)

    def _queue_latest(self, q: queue.Queue, item: np.ndarray) -> None:
        try:
            q.put_nowait(item)
        except queue.Full:
            try:
                q.get_nowait()
            except queue.Empty:
                pass
            try:
                q.put_nowait(item)
            except queue.Full:
                pass

    def _spawn_rvc_worker(
        self,
        model_path: str,
        index_path: str,
        latency_mode: str,
        f0_method: str = "fcpe",
        index_rate: float = 0.5,
    ):
        """Spawn the GPU RVC worker on the main thread (non-blocking; returns immediately)."""
        self._stop_rvc_worker()
        self._rvc_ready = False
        if not model_path or not os.path.isfile(model_path):
            log("未选择有效模型文件，当前以原声直通 + Soundpad 模式运行。")
            return None

        eff_f0 = f0_method if f0_method in ("fcpe", "rmvpe") else "fcpe"
        log(f"正在加载 RVC 模型: {os.path.basename(model_path)} (算法={eff_f0}, 档位={latency_mode})...")
        _ensure_rvc_prerequisites()

        block_sec, crossfade_sec, extra_sec = LATENCY_PRESETS.get(
            latency_mode, LATENCY_PRESETS["balanced"]
        )
        block_frame = max(4800, (int(TARGET_SR * block_sec) // 480) * 480)
        self._block_frame = block_frame

        safe_index = _ensure_ascii_index_path(index_path)
        eff_idx_rate = float(index_rate) if safe_index else 0.0

        vc_kwargs = dict(
            block_frame=block_frame,
            cross_fade_overlap_size=crossfade_sec,
            extra_convert_size=extra_sec,
            model_path=model_path,
            index_path=safe_index,
            f0_method=eff_f0,
            embedder_model="contentvec",
            embedder_model_custom=None,
            silent_threshold=-90,
            vad_enabled=False,
            vad_sensitivity=2,
            vad_frame_ms=30,
            sid=0,
            formant_shifting=False,
            audio_sample_rate=TARGET_SR,
            index_rate=eff_idx_rate,
        )
        worker = ThreadedRvcWorker(vc_kwargs)
        worker.start()
        self._vc_worker = worker
        self._last_voice_out = None
        return worker

    def _stop_rvc_worker(self) -> None:
        if self._vc_worker is not None:
            try:
                self._vc_worker.stop()
            except Exception:
                pass
            self._vc_worker = None
        self._rvc_ready = False

    def start(self, cfg: dict) -> None:
        self.stop()
        import sounddevice as sd

        # Re-initialize PortAudio so newly unhidden WASAPI endpoints (VB-CABLE internal channel) are visible
        try:
            sd._terminate()
            sd._initialize()
        except Exception:
            pass

        self.model_path = cfg.get("model_path", "") or ""
        self.index_path = cfg.get("index_path", "") or ""
        self.pitch = int(cfg.get("pitch", 0))
        self.f0_method = str(cfg.get("f0_method", "fcpe"))
        self.index_rate = float(cfg.get("index_rate", 0.5))
        self.latency_mode = cfg.get("latency_mode", "balanced")
        self.threshold_db = float(cfg.get("threshold_db", -45.0))
        self.vad_enabled = bool(cfg.get("vad_enabled", True))
        self.monitor_enabled = bool(cfg.get("monitor_enabled", False))
        self.voice_enabled = bool(cfg.get("voice_enabled", True))
        self.soundpad.volume = float(cfg.get("sfx_volume", 0.85))
        self.soundpad.monitor_enabled = bool(cfg.get("sfx_monitor", True))

        self._gate = NoiseGateVAD(
            sample_rate=16000,
            threshold_db=self.threshold_db,
            vad_enabled=self.vad_enabled,
        )

        block_sec, _, _ = LATENCY_PRESETS.get(
            self.latency_mode, LATENCY_PRESETS["balanced"]
        )
        self._block_sec = block_sec
        self._block_frame = max(4800, (int(TARGET_SR * block_sec) // 480) * 480)

        input_idx = _find_device_by_name(sd, cfg.get("input_device"), "input")
        output_idx = _find_device_by_name(sd, cfg.get("output_device") or "CABLE Input", "output")
        monitor_idx = _find_device_by_name(sd, cfg.get("monitor_device"), "monitor")

        if input_idx is None:
            raise RuntimeError("未找到可用的物理麦克风输入设备。")
        if output_idx is None:
            raise RuntimeError("未找到虚拟声卡输出端点（请先安装 VB-CABLE）。")

        in_info = sd.query_devices(input_idx)
        out_info = sd.query_devices(output_idx)
        mon_info = sd.query_devices(monitor_idx) if (monitor_idx is not None and monitor_idx != output_idx) else None
        self._input_sr = int(in_info.get("default_samplerate") or TARGET_SR)
        self._output_sr = int(out_info.get("default_samplerate") or TARGET_SR)
        self._mon_sr = int(mon_info.get("default_samplerate") or TARGET_SR) if mon_info is not None else TARGET_SR

        # Resize ring buffers to ~2.5x block duration (keeps latency tight & prevents drift)
        self._out_buf = AudioRingBuffer(max_samples=max(9600, int(self._output_sr * block_sec * 2.5)))
        self._mon_buf = AudioRingBuffer(max_samples=max(9600, int(self._mon_sr * block_sec * 2.5)))

        # Pre-import ML/FAISS/Hubert modules ONCE on the main thread BEFORE PortAudio streams start
        # (fixes Windows DLL loader-lock deadlock when loading faiss._swigfaiss in a worker thread).
        if self.model_path and os.path.isfile(self.model_path) and not _ML_IMPORTS_DONE:
            emit(
                {
                    "type": "state",
                    "running": True,
                    "rvc_ready": False,
                    "voice_enabled": self.voice_enabled,
                    "input_device": in_info["name"],
                    "output_device": out_info["name"],
                    "monitor_device": mon_info["name"] if mon_info else None,
                    "message": "首次启动正在初始化 GPU 推理环境（约 10-15 秒）...",
                }
            )
            _ensure_ml_imports()

        # Spawn RVC worker on the main thread BEFORE starting PortAudio streams
        self._load_gen += 1
        gen = self._load_gen
        worker = None
        if self.model_path and os.path.isfile(self.model_path):
            try:
                worker = self._spawn_rvc_worker(
                    self.model_path,
                    self.index_path,
                    self.latency_mode,
                    self.f0_method,
                    self.index_rate,
                )
            except Exception as err:
                log(f"RVC 模型启动失败，已降级为原声直通: {err}")
                worker = None

        self.running = True
        in_block = max(256, int(round(self._block_frame * self._input_sr / float(TARGET_SR))))

        self._in_stream = sd.InputStream(
            device=input_idx,
            channels=min(2, int(in_info.get("max_input_channels", 1))),
            samplerate=self._input_sr,
            blocksize=in_block,
            dtype="float32",
            latency="low",
            callback=self._on_input,
        )
        # Use native WASAPI buffer size (blocksize=0) + AudioRingBuffer on output streams
        # so playback is glitch-free regardless of WASAPI 10ms scheduling period.
        self._out_stream = sd.OutputStream(
            device=output_idx,
            channels=min(2, int(out_info.get("max_output_channels", 1))),
            samplerate=self._output_sr,
            blocksize=0,
            dtype="float32",
            latency="low",
            callback=self._on_output,
        )
        self._in_stream.start()
        self._out_stream.start()

        if mon_info is not None and monitor_idx is not None:
            self._mon_stream = sd.OutputStream(
                device=monitor_idx,
                channels=min(2, int(mon_info.get("max_output_channels", 1))),
                samplerate=self._mon_sr,
                blocksize=0,
                dtype="float32",
                latency="low",
                callback=self._on_monitor,
            )
            self._mon_stream.start()

        emit(
            {
                "type": "state",
                "running": True,
                "rvc_ready": False,
                "voice_enabled": self.voice_enabled,
                "input_device": in_info["name"],
                "output_device": out_info["name"],
                "monitor_device": mon_info["name"] if mon_info else None,
                "message": "正在加载变声模型..." if worker is not None else "音频引擎已启动",
            }
        )

        if worker is not None:
            def _watch_ready():
                deadline = time.monotonic() + 75.0
                while self.running and self._load_gen == gen:
                    if worker.ready:
                        self._rvc_ready = True
                        emit(
                            {
                                "type": "state",
                                "running": True,
                                "rvc_ready": True,
                                "voice_enabled": self.voice_enabled,
                                "model_vram_mb": worker.vram_mb,
                                "message": "变声模型已就绪",
                            }
                        )
                        return
                    if not worker.is_alive():
                        emit(
                            {
                                "type": "error",
                                "message": f"RVC 模型加载失败: {worker.error or '未知错误'}",
                            }
                        )
                        return
                    if time.monotonic() > deadline:
                        emit({"type": "error", "message": "RVC 模型预热超时（>75s）"})
                        return
                    time.sleep(0.1)

            threading.Thread(target=_watch_ready, daemon=True).start()

    def _on_input(self, indata: np.ndarray, frames: int, time_info, status) -> None:
        if not self.running:
            return
        try:
            if indata.ndim > 1 and indata.shape[1] > 1:
                mono = indata.mean(axis=1).astype(np.float32, copy=False)
            else:
                mono = indata[:, 0].astype(np.float32, copy=True)

            audio_48k = self._resample(mono, self._input_sr, TARGET_SR)
            if audio_48k.size != self._block_frame:
                fixed = np.zeros(self._block_frame, dtype=np.float32)
                n = min(audio_48k.size, self._block_frame)
                fixed[:n] = audio_48k[:n]
                audio_48k = fixed

            audio_16k = self._resample(audio_48k, TARGET_SR, 16000)
            allow, rms_db = self._gate.check(audio_16k)
            perf_ms = self._last_perf_ms

            if not allow:
                voice_out = np.zeros(self._block_frame, dtype=np.float32)
                # Flush one trailing converted block if worker just finished a word
                if self._vc_worker is not None:
                    trailing = self._vc_worker.retrieve()
                    if trailing is not None:
                        out_arr, _vol, perf_ms, _warmup = trailing
                        arr = np.asarray(out_arr, dtype=np.float32)
                        m = min(arr.size, self._block_frame)
                        voice_out[:m] = arr[:m]
                        self._last_perf_ms = float(perf_ms)
            elif self.voice_enabled and self._rvc_ready and self._vc_worker is not None:
                params = dict(
                    f0_up_key=self.pitch,
                    index_rate=self.index_rate if self.index_path else 0.0,
                    protect=0.33,
                    volume_envelope=1.0,
                    f0_autotune=False,
                    f0_autotune_strength=1.0,
                    proposed_pitch=False,
                    proposed_pitch_threshold=155.0,
                )
                self._vc_worker.submit(audio_48k, params)
                wait_budget = max(0.08, min(0.20, self._block_sec * 0.65))
                res = self._vc_worker.wait_result(timeout=wait_budget)
                if res is not None:
                    out_arr, _vol, perf_ms, _warmup = res
                    voice_out = np.asarray(out_arr, dtype=np.float32)
                    if voice_out.size != self._block_frame:
                        fixed_out = np.zeros(self._block_frame, dtype=np.float32)
                        m = min(voice_out.size, self._block_frame)
                        fixed_out[:m] = voice_out[:m]
                        voice_out = fixed_out
                    self._last_perf_ms = float(perf_ms)
                else:
                    voice_out = np.zeros(self._block_frame, dtype=np.float32)
            else:
                voice_out = audio_48k

            # Soundpad track ALWAYS bypasses RVC voice conversion
            sfx_out = self.soundpad.pull_frames(self._block_frame)
            virtual_mic_mix = soft_mix(voice_out, sfx_out)
            out_chunk = self._resample(virtual_mic_mix, TARGET_SR, self._output_sr)
            self._out_buf.write(out_chunk)

            # Monitor track: independent toggles for voice monitor vs Soundpad self-preview
            mon_voice = voice_out if self.monitor_enabled else np.zeros(self._block_frame, dtype=np.float32)
            mon_sfx = sfx_out if self.soundpad.monitor_enabled else None
            if self.monitor_enabled or mon_sfx is not None:
                mon_mix = soft_mix(mon_voice, mon_sfx)
                mon_chunk = self._resample(mon_mix, TARGET_SR, self._mon_sr)
                self._mon_buf.write(mon_chunk)

            now = time.monotonic()
            if now - self._last_metric_ts >= 0.05:
                self._last_metric_ts = now
                model_vram = self._vc_worker.vram_mb if self._vc_worker is not None else 0.0
                emit(
                    {
                        "type": "metrics",
                        "rms_db": round(rms_db, 1),
                        "gated": not allow,
                        "latency_ms": round(float(perf_ms), 1),
                        "model_vram_mb": round(float(model_vram), 1),
                        "sfx_playing": self.soundpad.is_playing,
                        "sfx_path": self.soundpad.current_path,
                    }
                )
        except Exception as err:
            log(f"音频回调异常: {err}")

    def _on_output(self, outdata: np.ndarray, frames: int, time_info, status) -> None:
        if not self.running:
            outdata.fill(0)
            return
        buf = self._out_buf.read(frames)
        outdata[:] = buf[:, None]

    def _on_monitor(self, outdata: np.ndarray, frames: int, time_info, status) -> None:
        if not self.running:
            outdata.fill(0)
            return
        buf = self._mon_buf.read(frames)
        outdata[:] = buf[:, None]

    def update(self, cfg: dict) -> None:
        if "pitch" in cfg:
            self.pitch = int(cfg["pitch"])
        if "index_rate" in cfg:
            self.index_rate = float(cfg["index_rate"])
            if self._vc_worker is not None:
                self._vc_worker.send_config({"index_rate": self.index_rate})
        if "threshold_db" in cfg:
            self.threshold_db = float(cfg["threshold_db"])
            self._gate.threshold_db = self.threshold_db
        if "vad_enabled" in cfg:
            self.vad_enabled = bool(cfg["vad_enabled"])
            self._gate.vad_enabled = self.vad_enabled
        if "monitor_enabled" in cfg:
            self.monitor_enabled = bool(cfg["monitor_enabled"])
        if "voice_enabled" in cfg:
            self.voice_enabled = bool(cfg["voice_enabled"])
        if "sfx_volume" in cfg:
            self.soundpad.volume = float(cfg["sfx_volume"])
        if "sfx_monitor" in cfg:
            self.soundpad.monitor_enabled = bool(cfg["sfx_monitor"])

    def stop(self) -> None:
        self._load_gen += 1
        self.running = False
        for stream_attr in ("_in_stream", "_out_stream", "_mon_stream"):
            stream = getattr(self, stream_attr, None)
            if stream is not None:
                try:
                    stream.stop()
                    stream.close()
                except Exception:
                    pass
                setattr(self, stream_attr, None)
        self._stop_rvc_worker()
        self.soundpad.stop()
        self._out_buf.clear()
        self._mon_buf.clear()
        emit(
            {
                "type": "state",
                "running": False,
                "rvc_ready": False,
                "model_vram_mb": 0.0,
                "message": "音频引擎已停止",
            }
        )


def detect_hardware() -> dict:
    # Keep parent audio daemon light: Rust DXGI handles GPU/VRAM display,
    # and the spawned VoiceChangerWorker owns the single PyTorch/ROCm context.
    return {"torch_available": True, "device": "auto", "gpu_name": None}


def main() -> None:
    engine = RealtimeAudioEngine()
    hw = detect_hardware()
    emit({"type": "ready", "pid": os.getpid(), **hw})

    for raw_line in sys.stdin:
        line = raw_line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
            cmd = msg.get("cmd")
            if cmd == "ping":
                emit({"type": "pong"})
            elif cmd == "start":
                engine.start(msg)
            elif cmd == "update":
                engine.update(msg)
            elif cmd == "stop":
                engine.stop()
            elif cmd == "play_sfx":
                name = engine.soundpad.play(msg["path"])
                emit({"type": "sfx_started", "name": name, "path": msg["path"]})
            elif cmd == "stop_sfx":
                engine.soundpad.stop()
                emit({"type": "sfx_stopped"})
            elif cmd == "quit":
                engine.stop()
                break
            else:
                emit({"type": "error", "message": f"Unknown command: {cmd}"})
        except Exception as err:
            emit(
                {
                    "type": "error",
                    "message": str(err),
                    "traceback": traceback.format_exc(),
                }
            )


if __name__ == "__main__":
    main()
