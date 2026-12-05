"""Explicit, process-wide precision opt-ins for dedicated realtime workers."""

import os

import torch


def realtime_model_dtype(device, *, enabled=True, nvidia_opt_in=False):
    """Use FP16 model weights on tested RDNA 4 devices."""
    if (
        not enabled
        or torch.device(device).type != "cuda"
        or os.environ.get("EASY_RVC_FP16") == "0"
    ):
        return torch.float32
    properties = torch.cuda.get_device_properties(device)
    rdna4 = getattr(properties, "gcnArchName", "").startswith("gfx120")
    nvidia = (
        nvidia_opt_in and "NVIDIA" in properties.name.upper() and properties.major >= 7
    )
    return torch.float16 if rdna4 or nvidia else torch.float32


def enable_experimental_tf32(device, gpu_name):
    if (
        os.environ.get("APPLIO_EXPERIMENTAL_TF32") != "1"
        or not str(device).startswith("cuda")
        or "NVIDIA" not in (gpu_name or "").upper()
        or "ZLUDA" in (gpu_name or "").upper()
        or getattr(torch.version, "hip", None)
        or torch.cuda.get_device_capability(device)[0] < 8
    ):
        return False
    # Configure before model warmup/capture. This affects all CUDA matmul in
    # this process; it must not be toggled around asynchronous graph replay.
    torch.backends.cuda.matmul.allow_tf32 = True
    print("[Experimental] NVIDIA TF32 matmul enabled for this realtime process.")
    return True
