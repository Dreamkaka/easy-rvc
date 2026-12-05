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
