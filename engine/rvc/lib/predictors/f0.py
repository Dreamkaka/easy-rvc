import torch

from rvc.lib.predictors.weights import predictor_path


class RMVPE:
    def __init__(
        self,
        device,
        model_name="rmvpe.pt",
        sample_rate=16000,
        hop_size=160,
        model_dtype=torch.float32,
    ):
        self.device = device
        self.sample_rate = sample_rate
        self.hop_size = hop_size
        if (
            torch.cuda.is_available()
            and str(self.device).startswith("cuda")
            and getattr(torch.version, "hip", None) is None
            and (
                "AMD" in torch.cuda.get_device_name(self.device).upper()
                or "RADEON" in torch.cuda.get_device_name(self.device).upper()
                or torch.cuda.get_device_name(self.device).endswith("[ZLUDA]")
            )
        ):
            torch.backends.cudnn.enabled = False
            torch.backends.cudnn.benchmark = False

        from rvc.lib.predictors.RMVPE import RMVPE0Predictor

        self.model = RMVPE0Predictor(
            predictor_path(model_name),
            device=self.device,
            model_dtype=model_dtype,
        )

    def get_f0(self, x, filter_radius=0.03):
        return self.model.infer_from_audio(x, thred=filter_radius)


class FCPE:
    def __init__(self, device, sample_rate=16000, hop_size=160):
        from torchfcpe import spawn_infer_model_from_pt

        self.device = device
        self.sample_rate = sample_rate
        self.hop_size = hop_size
        self.model = spawn_infer_model_from_pt(
            predictor_path("fcpe.pt"),
            self.device,
            bundled_model=True,
        )
        if str(device) == "mps":
            from rvc.lib.tools.device import CPUSpectralTransform

            self.model.wav2mel.mel_extractor = CPUSpectralTransform(
                self.model.wav2mel.mel_extractor
            )

    def get_f0(self, x, filter_radius=0.006):
        if not torch.is_tensor(x):
            x = torch.from_numpy(x)
        return self.model.infer(
            x.float().to(self.device).unsqueeze(0),
            sr=self.sample_rate,
            decoder_mode="local_argmax",
            threshold=filter_radius,
        ).squeeze()
