import os
import sys

if sys.platform == "darwin":
    os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")
import torch
from copy import copy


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
        self.x_pad, self.x_query, self.x_center, self.x_max = self.device_config()

    def device_config(self):
        if self.device.startswith("cuda"):
            self.set_cuda_config()
        elif self.device != "mps":
            self.device = "cpu"

        # Configuration for 6GB GPU memory
        x_pad, x_query, x_center, x_max = (1, 6, 38, 41)
        if self.device == "mps":
            # Metal shares system memory; bound long-file feature activations.
            x_pad, x_query, x_center, x_max = (1, 5, 30, 32)
        if self.gpu_mem is not None and self.gpu_mem <= 4:
            # Configuration for 5GB GPU memory
            x_pad, x_query, x_center, x_max = (1, 5, 30, 32)

        return x_pad, x_query, x_center, x_max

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
        try:
            from rvc.lib.tools.gpu_checker import check_torch_compatibility

            compat, msg, legacy = check_torch_compatibility()
            if legacy and not compat:
                print(
                    f"\n[!] WARNING: Incompatible PyTorch version for {self.gpu_name}."
                )
                print(f"[!] {msg}")
                print(
                    "[!] Run 'applio downgrade-torch' or 'python core.py downgrade-torch' to install PyTorch 2.7.1 (cu126) for older GPU support.\n"
                )
        except Exception:
            pass


def inference_config():
    """Keep per-session fallback choices separate from the shared config."""
    config = copy(Config())
    if config.device == "cpu" and torch.backends.mps.is_available():
        config.device = "mps"
        config.gpu_name = "Apple Silicon GPU (MPS)"
    return config
