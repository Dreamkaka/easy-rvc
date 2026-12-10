import os
from pathlib import Path

from rvc.lib.tools.http_download import download_huggingface_file


def _resolve_predictor_path(name):
    bundled = Path(__file__).resolve().parents[2] / "models" / "predictors" / name
    if bundled.is_file() and bundled.stat().st_size > 0:
        return bundled
    cache_root = os.environ.get("EASY_RVC_CACHE_DIR", "").strip()
    if cache_root:
        return Path(cache_root) / "predictors" / name
    return bundled


def predictor_path(name, progress_cb=None, cancel_event=None):
    path = _resolve_predictor_path(name)
    if name in ("fcpe.pt", "rmvpe.pt") and (
        not path.is_file() or path.stat().st_size == 0
    ):
        print(f"Downloading pitch predictor {name}...", flush=True)

        def _on_progress(received, total):
            if progress_cb is None:
                return
            if total and total > 0:
                pct = min(100, int(received * 100 / total))
                progress_cb(f"正在下载音高模型 {name} ({pct}%)...")
            else:
                mb = received / (1024 * 1024)
                progress_cb(f"正在下载音高模型 {name} ({mb:.1f} MB)...")

        download_huggingface_file(
            f"IAHispano/Applio/resolve/main/Resources/predictors/{name}",
            path,
            progress=_on_progress,
            cancel_event=cancel_event,
        )
    return str(path)
