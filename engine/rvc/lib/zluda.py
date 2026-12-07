import json
import os
import sys
import tempfile
import torch

os.environ.setdefault("MIOPEN_FIND_MODE", "2")
os.environ.setdefault("MIOPEN_DEBUG_DISABLE_FIND_DB", "1")
os.environ.setdefault("MIOPEN_LOG_LEVEL", "0")
os.environ.setdefault("MIOPEN_ENABLE_LOGGING", "0")
os.environ.setdefault("DISABLE_ADDMM_CUDA_LT", "1")
os.environ.setdefault("AMD_COMGR_CACHE", "0")
os.environ.setdefault("TORCH_ROCM_AOTRITON_ENABLE_EXPERIMENTAL", "0")


def _startup_cache_path() -> str:
    cache_dir = os.environ.get("EASY_RVC_CACHE_DIR", "").strip()
    if not cache_dir:
        cache_dir = os.path.join(tempfile.gettempdir(), "easy-rvc-cache")
    return os.path.join(cache_dir, "rocm_startup_cache.json")


def _load_startup_cache() -> dict:
    path = _startup_cache_path()
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def _save_startup_cache(data: dict) -> None:
    path = _startup_cache_path()
    try:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        tmp = f"{path}.{os.getpid()}.tmp"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2)
        os.replace(tmp, path)
    except Exception:
        pass


def _prepend_env_dirs(var_name: str, dirs) -> None:
    for directory in dirs:
        if not directory or not os.path.isdir(directory):
            continue
        current = os.environ.get(var_name, "")
        if directory.lower() not in current.lower():
            os.environ[var_name] = (
                (directory + os.pathsep + current) if current else directory
            )


def setup_windows_msvc_env():
    """
    Configures MSVC and Windows SDK include and bin paths so hiprtc and MIOpen
    can find standard C++ headers (e.g. type_traits, ucrt) during runtime kernel JIT compilation.
    Caches discovered paths to avoid spawning vswhere.exe on every launch.
    """
    if sys.platform != "win32":
        return

    cache = _load_startup_cache()
    cached_msvc = cache.get("msvc_env")
    if isinstance(cached_msvc, dict):
        cached_path = cached_msvc.get("path") or []
        cached_inc = cached_msvc.get("include") or []
        all_dirs = list(cached_path) + list(cached_inc)
        if all_dirs and all(isinstance(d, str) and os.path.isdir(d) for d in all_dirs):
            _prepend_env_dirs("PATH", cached_path)
            _prepend_env_dirs("INCLUDE", cached_inc)
            return

    import subprocess

    pf86 = os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")
    vswhere = os.path.join(pf86, r"Microsoft Visual Studio\Installer\vswhere.exe")
    if not os.path.exists(vswhere):
        return

    try:
        flags = 0x08000000 if hasattr(subprocess, "CREATE_NO_WINDOW") else 0
        vs_path = subprocess.check_output(
            [
                vswhere,
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-property",
                "installationPath",
            ],
            text=True,
            timeout=5,
            creationflags=flags,
        ).strip()
    except Exception:
        return

    if not vs_path or not os.path.isdir(vs_path):
        return

    discovered_path = []
    discovered_inc = []

    # Add MSVC bin and include
    msvc_dir = os.path.join(vs_path, "VC", "Tools", "MSVC")
    if os.path.isdir(msvc_dir):
        versions = sorted(os.listdir(msvc_dir), reverse=True)
        for v in versions:
            ver_path = os.path.join(msvc_dir, v)
            bin_dir = os.path.join(ver_path, "bin", "Hostx64", "x64")
            inc_dir = os.path.join(ver_path, "include")
            if os.path.isdir(bin_dir):
                discovered_path.append(bin_dir)
            if os.path.isdir(inc_dir):
                discovered_inc.append(inc_dir)
            break

    # Add Windows SDK include (ucrt, shared, um)
    sdk_inc_base = os.path.join(pf86, r"Windows Kits\10\Include")
    if os.path.isdir(sdk_inc_base):
        try:
            sdk_versions = sorted(os.listdir(sdk_inc_base), reverse=True)
            for v in sdk_versions:
                sdk_v_path = os.path.join(sdk_inc_base, v)
                for sub in ("ucrt", "shared", "um"):
                    sub_path = os.path.join(sdk_v_path, sub)
                    if os.path.isdir(sub_path):
                        discovered_inc.append(sub_path)
                break
        except Exception:
            pass

    if discovered_path or discovered_inc:
        _prepend_env_dirs("PATH", discovered_path)
        _prepend_env_dirs("INCLUDE", discovered_inc)
        cache["msvc_env"] = {"path": discovered_path, "include": discovered_inc}
        _save_startup_cache(cache)


def is_amd_device() -> bool:
    if not torch.cuda.is_available():
        return False
    if getattr(torch.version, "hip", None) is not None:
        return True
    try:
        dev_name = torch.cuda.get_device_name().upper()
        if "AMD" in dev_name or "RADEON" in dev_name or dev_name.endswith("[ZLUDA]"):
            return True
    except Exception:
        pass
    return False


if is_amd_device():
    # Setup MSVC paths if present on Windows to prevent hiprtc compilation errors
    setup_windows_msvc_env()
    # PyTorch's cuDNN switch also controls MIOpen on native ROCm. Keep it
    # enabled there; missing JIT compiler headers must be fixed in the toolchain.
    # CUDA builds running through ZLUDA still need the convolution workaround.
    if getattr(torch.version, "hip", None) is None:
        torch.backends.cudnn.enabled = False
        torch.backends.cudnn.benchmark = False
    try:
        torch.backends.cuda.enable_flash_sdp(False)
        torch.backends.cuda.enable_math_sdp(True)
        torch.backends.cuda.enable_mem_efficient_sdp(False)
    except Exception:
        pass

if torch.cuda.is_available() and torch.cuda.get_device_name().endswith("[ZLUDA]"):

    _torch_stft = torch.stft

    def z_stft(input: torch.Tensor, *args, **kwargs):
        args = tuple(value.cpu() if torch.is_tensor(value) else value for value in args)
        window = kwargs.get("window")
        if window is not None:
            kwargs["window"] = window.cpu()
        return _torch_stft(input.cpu(), *args, **kwargs).to(input.device)

    def z_jit(f, *_, **__):
        f.graph = torch._C.Graph()
        return f

    # hijacks
    torch.stft = z_stft
    torch.jit.script = z_jit

# MIOpen has no usable dilated 1D convolution kernel on some AMD architectures. On gfx1100 the
# identical FLOPs run ~30x slower dilated than undilated, and the HiFi-GAN / NSF ResBlocks are built
# on dilations (1, 3, 5), so this can dominate inference.
#
# A dilation-D convolution is exactly D independent undilated convolutions over the strided phases
# x[..., i::D], which avoids the kernel entirely. Whether that wins is a property of the card and
# the ROCm build rather than of the vendor, so it is measured once and cached on disk.
if is_amd_device():
    import time

    _conv1d = torch.nn.functional.conv1d

    def _conv1d_phases(input, weight, bias, pad, dilation, groups):
        length = input.shape[-1]
        input = torch.nn.functional.pad(input, (pad, pad))
        rem = (-input.shape[-1]) % dilation
        if rem:
            input = torch.nn.functional.pad(input, (0, rem))
        n, c, total = input.shape
        phases = (
            input.view(n, c, total // dilation, dilation)
            .permute(0, 3, 1, 2)
            .reshape(n * dilation, c, total // dilation)
        )
        out = _conv1d(phases, weight, bias, 1, 0, 1, groups)
        chan, per = weight.shape[0], out.shape[-1]
        out = (
            out.view(n, dilation, chan, per)
            .permute(0, 2, 3, 1)
            .reshape(n, chan, per * dilation)
        )
        return out[..., :length]

    def z_conv1d(input, weight, bias=None, stride=1, padding=0, dilation=1, groups=1):
        first = lambda v: v[0] if isinstance(v, (tuple, list)) else v
        d, s, p = first(dilation), first(stride), first(padding)
        if d == 1 or s != 1 or not isinstance(p, int) or not input.is_cuda:
            return _conv1d(input, weight, bias, stride, padding, dilation, groups)
        return _conv1d_phases(input, weight, bias, p, d, groups)

    def _dilated_conv_cache_key() -> str:
        props = torch.cuda.get_device_properties(0)
        return "|".join(
            (
                str(torch.cuda.get_device_name(0)),
                str(getattr(props, "gcnArchName", "")),
                str(torch.__version__),
                str(getattr(torch.version, "hip", None)),
            )
        )

    def _dilated_conv_is_slow():
        key = _dilated_conv_cache_key()
        cache = _load_startup_cache()
        probe_cache = cache.get("dilated_conv_slow")
        if isinstance(probe_cache, dict) and isinstance(probe_cache.get(key), bool):
            return probe_cache[key]

        conv = torch.nn.Conv1d(192, 192, 3, dilation=3, padding=3).cuda().eval()
        x = torch.randn(4, 192, 4096, device="cuda")

        def timed(fn):
            for _ in range(2):
                fn()
            torch.cuda.synchronize()
            t0 = time.perf_counter()
            for _ in range(3):
                fn()
            torch.cuda.synchronize()
            return time.perf_counter() - t0

        with torch.no_grad():
            native = timed(lambda: _conv1d(x, conv.weight, conv.bias, 1, 3, 3, 1))
            phases = timed(lambda: _conv1d_phases(x, conv.weight, conv.bias, 3, 3, 1))
        slow = bool(phases * 1.5 < native)
        if not isinstance(probe_cache, dict):
            probe_cache = {}
        probe_cache[key] = slow
        cache["dilated_conv_slow"] = probe_cache
        _save_startup_cache(cache)
        return slow

    try:
        if _dilated_conv_is_slow():
            torch.nn.functional.conv1d = z_conv1d
    except Exception:
        pass  # any failure here just leaves the stock kernel in use
