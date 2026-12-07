import unittest

import torch

from rvc.lib.algorithm.synthesizers import Synthesizer


class ModelRateTests(unittest.TestCase):
    @torch.inference_mode()
    def test_vocoders_produce_ten_milliseconds_per_latent_frame(self):
        rates = [
            (40_000, [10, 10, 2, 2], [16, 16, 4, 4]),
            (44_100, [7, 7, 3, 3], [13, 13, 5, 5]),
            (48_000, [12, 10, 2, 2], [24, 20, 4, 4]),
        ]
        for sample_rate, strides, kernels in rates:
            for use_f0, vocoder in [
                (True, "HiFi-GAN"),
                (False, "HiFi-GAN"),
                (True, "MRF HiFi-GAN"),
            ]:
                with self.subTest(sample_rate=sample_rate, vocoder=vocoder, use_f0=use_f0):
                    model = Synthesizer(
                        17, 16, 8, 16, 24, 2, 1, 3, 0.0, "1", [3],
                        [[1, 3, 5]], strides, 16, kernels, 1, 4, sample_rate,
                        use_f0=use_f0, vocoder=vocoder,
                    ).eval()
                    latent, speaker = torch.zeros(1, 8, 10), torch.zeros(1, 4, 1)
                    if use_f0:
                        pitch = torch.full((1, 10), 220.0)
                        audio = model.dec(latent, pitch, g=speaker)
                    else:
                        audio = model.dec(latent, g=speaker)
                    self.assertEqual(audio.shape, (1, 1, sample_rate // 10))

    @torch.no_grad()
    def test_fp16_synthesizer_with_fp32_m_source_all_vocoders(self):
        device = "cuda:0" if torch.cuda.is_available() else "cpu"
        dtype = torch.float16 if device.startswith("cuda") else torch.float32
        sample_rate = 48_000
        strides = [12, 10, 2, 2]
        kernels = [24, 20, 4, 4]
        for use_f0, vocoder in [
            (True, "HiFi-GAN"),
            (False, "HiFi-GAN"),
            (True, "MRF HiFi-GAN"),
            (True, "RefineGAN"),
        ]:
            with self.subTest(vocoder=vocoder, use_f0=use_f0, device=device, dtype=dtype):
                gin_channels = 256 if vocoder == "RefineGAN" else 16
                inter_channels = 16
                model = Synthesizer(
                    17, 16, inter_channels, 16, 24, 2, 1, 3, 0.0, "1", [3],
                    [[1, 3, 5]], strides, 16, kernels, 1, gin_channels, sample_rate,
                    use_f0=use_f0, text_enc_hidden_dim=16, vocoder=vocoder,
                ).to(device=device, dtype=dtype).eval()
                if dtype == torch.float16 and hasattr(model.dec, "m_source"):
                    model.dec.m_source.float()
                    for param in model.dec.m_source.parameters():
                        self.assertEqual(param.dtype, torch.float32)

                phone = torch.randn(1, 10, 16, device=device, dtype=dtype)
                phone_lengths = torch.tensor([10], device=device, dtype=torch.int64)
                sid = torch.tensor([0], device=device, dtype=torch.int64)
                pitch = torch.full((1, 10), 100, device=device, dtype=torch.int64) if use_f0 else None
                nsff0 = torch.full((1, 10), 220.0, device=device, dtype=torch.float32) if use_f0 else None

                audio = model.infer(phone, phone_lengths, pitch, nsff0, sid)[0]
                self.assertEqual(audio.shape, (1, 1, sample_rate // 10))
                self.assertEqual(audio.dtype, dtype)
                self.assertTrue(torch.isfinite(audio).all().item())
