"""Explicit, process-wide precision opt-ins for dedicated realtime workers."""

import os

import torch


def realtime_model_dtype(device, *, enabled=True):
    """Use FP16 model weights by default on AMD RDNA 4 and NVIDIA Turing+ GPUs."""
    if (
        not enabled
        or torch.device(device).type != "cuda"
        or os.environ.get("EASY_RVC_FP16") == "0"
    ):
        return torch.float32
    properties = torch.cuda.get_device_properties(device)
    name = properties.name.upper()
    rdna4 = getattr(properties, "gcnArchName", "").startswith("gfx120")
    nvidia = (
        "NVIDIA" in name
        and "ZLUDA" not in name
        and getattr(torch.version, "hip", None) is None
        and properties.major >= 7
    )
    return torch.float16 if rdna4 or nvidia else torch.float32


def enable_experimental_tf32(device, gpu_name):
    """Enable TF32 matmul on NVIDIA Ampere+ GPUs unless explicitly disabled."""
    name = (gpu_name or "").upper()
    if (
        os.environ.get("EASY_RVC_TF32") == "0"
        or not str(device).startswith("cuda")
        or "NVIDIA" not in name
        or "ZLUDA" in name
        or getattr(torch.version, "hip", None)
        or torch.cuda.get_device_capability(device)[0] < 8
    ):
        return False
    # Configure before model warmup/capture. This affects all CUDA matmul/conv in
    # this process; it must not be toggled around asynchronous graph replay.
    torch.backends.cuda.matmul.allow_tf32 = True
    torch.backends.cudnn.allow_tf32 = True
    if os.environ.get("EASY_RVC_CUDNN_BENCHMARK") != "0":
        torch.backends.cudnn.benchmark = True
    print("[Precision] NVIDIA TF32 + cuDNN benchmark enabled for this realtime process.", flush=True)
    return True


def configure_rocm_fast_backend(device):
    """Bypass slow MIOpen conv solver search/JIT on AMD ROCm so cold starts stay fast."""
    if (
        getattr(torch.version, "hip", None) is None
        or not str(device).startswith("cuda")
        or os.environ.get("EASY_RVC_ROCM_MIOPEN") == "1"
    ):
        return False
    if torch.backends.cudnn.enabled:
        torch.backends.cudnn.enabled = False
        print(
            "[Precision] AMD ROCm fast cold-start: routing 1D convs via rocBLAS (bypassing MIOpen JIT).",
            flush=True,
        )
    return True
