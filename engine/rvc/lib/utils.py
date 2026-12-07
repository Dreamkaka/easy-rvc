import logging
import os
import warnings
from pathlib import Path

# Remove this to see warnings about transformers models
warnings.filterwarnings("ignore")

logging.getLogger("fairseq").setLevel(logging.ERROR)
logging.getLogger("faiss.loader").setLevel(logging.ERROR)
logging.getLogger("transformers").setLevel(logging.ERROR)
logging.getLogger("torch").setLevel(logging.ERROR)

_HubertModelWithFinalProj = None


def get_hubert_model_class():
    global _HubertModelWithFinalProj
    if _HubertModelWithFinalProj is None:
        from torch import nn

        # HuBERT is audio-only, but Transformers also probes optional vision
        # packages. Some ROCm wheels leave torchvision installed without its
        # native operators; do not let that unrelated dependency block audio.
        from transformers import utils as transformers_utils
        from transformers.utils import import_utils

        if import_utils.is_torchvision_available():
            try:
                import torchvision  # noqa: F401
            except (ImportError, OSError, RuntimeError) as error:
                logging.getLogger(__name__).warning(
                    "Ignoring unavailable optional torchvision for HuBERT: %s", error
                )
                import_utils._torchvision_available = False
                import_utils.is_torchvision_available = lambda: False
                import_utils.is_torchvision_v2_available = lambda: False
                # Transformers re-exports these checks from utils, and image
                # modules may import that alias rather than import_utils.
                transformers_utils.is_torchvision_available = lambda: False
                transformers_utils.is_torchvision_v2_available = lambda: False

        from transformers import HubertModel

        class _RealHubertModelWithFinalProj(HubertModel):
            def __init__(self, config):
                super().__init__(config)
                self.final_proj = nn.Linear(
                    config.hidden_size, config.classifier_proj_size
                )

        _HubertModelWithFinalProj = _RealHubertModelWithFinalProj
    return _HubertModelWithFinalProj


class _HubertModelMeta(type):
    def __instancecheck__(cls, instance):
        return isinstance(instance, get_hubert_model_class())

    def __subclasscheck__(cls, subclass):
        return issubclass(subclass, get_hubert_model_class())

    def __getattr__(cls, name):
        return getattr(get_hubert_model_class(), name)


class HubertModelWithFinalProj(metaclass=_HubertModelMeta):
    def __new__(cls, *args, **kwargs):
        real_cls = get_hubert_model_class()
        return real_cls(*args, **kwargs)

    @classmethod
    def from_pretrained(cls, *args, **kwargs):
        real_cls = get_hubert_model_class()
        return real_cls.from_pretrained(*args, **kwargs)


def load_embedding(
    embedder_model, custom_embedder=None, progress_cb=None, cancel_event=None
):
    from rvc.lib.tools.http_download import download_http

    if embedder_model == "custom":
        if custom_embedder and Path(custom_embedder).is_dir():
            return HubertModelWithFinalProj.from_pretrained(
                custom_embedder, local_files_only=True
            )
        print(f"Custom embedder not found: {custom_embedder}, using ContentVec")
        embedder_model = "contentvec"

    folders = {
        "contentvec": "contentvec",
        "spin": "spin",
        "spin-v2": "spin-v2",
        "chinese-hubert-base": "chinese_hubert_base",
        "japanese-hubert-base": "japanese_hubert_base",
        "korean-hubert-base": "korean_hubert_base",
    }
    if embedder_model not in folders:
        raise ValueError(f"Unknown voice embedder: {embedder_model}")
    bundled_folder = (
        Path(__file__).resolve().parents[1]
        / "models"
        / "embedders"
        / folders[embedder_model]
    )
    bundled_ready = all(
        (bundled_folder / name).is_file() and (bundled_folder / name).stat().st_size > 0
        for name in ("config.json", "pytorch_model.bin")
    )
    cache_root = os.environ.get("EASY_RVC_CACHE_DIR", "").strip()
    if bundled_ready or not cache_root:
        folder = bundled_folder
    else:
        folder = Path(cache_root) / "embedders" / folders[embedder_model]
    remote = (
        "https://huggingface.co/IAHispano/Applio/resolve/main/"
        f"Resources/embedders/{embedder_model}"
    )
    for name in ("config.json", "pytorch_model.bin"):
        path = folder / name
        if not path.is_file() or path.stat().st_size == 0:
            print(f"Downloading {embedder_model}/{name}...", flush=True)

            def _on_progress(received, total, _name=name):
                if progress_cb is None:
                    return
                if total and total > 0:
                    pct = min(100, int(received * 100 / total))
                    progress_cb(f"正在下载 {embedder_model}/{_name} ({pct}%)...")
                else:
                    mb = received / (1024 * 1024)
                    progress_cb(f"正在下载 {embedder_model}/{_name} ({mb:.1f} MB)...")

            download_http(
                f"{remote}/{name}",
                path,
                progress=_on_progress,
                cancel_event=cancel_event,
            )
    if cancel_event is not None and cancel_event.is_set():
        raise InterruptedError("已取消模型加载")
    return HubertModelWithFinalProj.from_pretrained(folder, local_files_only=True)
