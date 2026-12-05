from pathlib import Path

from rvc.lib.tools.http_download import download_http


def predictor_path(name):
    path = Path(__file__).resolve().parents[2] / "models" / "predictors" / name
    if name in ("fcpe.pt", "rmvpe.pt") and (
        not path.is_file() or path.stat().st_size == 0
    ):
        print(f"Downloading pitch predictor {name}...", flush=True)
        download_http(
            f"https://huggingface.co/IAHispano/Applio/resolve/main/Resources/predictors/{name}",
            path,
        )
    return str(path)
