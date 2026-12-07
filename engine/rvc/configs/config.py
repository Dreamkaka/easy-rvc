import os
import sys

if sys.platform == "darwin":
    os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")
from copy import copy

import torch


def singleton(cls):
    instances = {}

    def get_instance(*args, **kwargs):
        if cls not in instances:
            instances[cls] = cls(*args, **kwargs)
        return instances[cls]

    return get_instance


@singleton
class Config:
    def __init__(self):
        self.device = (
            "cuda:0"
            if torch.cuda.is_available()
            else ("mps" if torch.backends.mps.is_available() else "cpu")
        )
        self.gpu_name = (
            torch.cuda.get_device_name(int(self.device.split(":")[-1]))
            if self.device.startswith("cuda")
            else "Apple Silicon GPU (MPS)" if self.device == "mps" else None
        )
        self.gpu_mem = None
        if self.device.startswith("cuda"):
            self.set_cuda_config()
        elif self.device != "mps":
            self.device = "cpu"

    def set_cuda_config(self):
        i_device = int(self.device.split(":")[-1])
        self.gpu_name = torch.cuda.get_device_name(i_device)
        self.gpu_mem = torch.cuda.get_device_properties(i_device).total_memory // (
            1024**3
        )
        if (
            getattr(torch.version, "hip", None) is not None
            or "AMD" in self.gpu_name.upper()
            or "RADEON" in self.gpu_name.upper()
            or self.gpu_name.endswith("[ZLUDA]")
        ):
            if getattr(torch.version, "hip", None) is None:
                torch.backends.cudnn.enabled = False
                torch.backends.cudnn.benchmark = False
            try:
                torch.backends.cuda.enable_flash_sdp(False)
                torch.backends.cuda.enable_math_sdp(True)
                torch.backends.cuda.enable_mem_efficient_sdp(False)
            except Exception:
                pass


def inference_config():
    """Keep per-session fallback choices separate from the shared config."""
    config = copy(Config())
    if config.device == "cpu" and torch.backends.mps.is_available():
        config.device = "mps"
        config.gpu_name = "Apple Silicon GPU (MPS)"
    return config
