import contextlib
import io
import threading
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import numpy as np
import soundfile as sf

with contextlib.redirect_stdout(io.StringIO()):
    import server


class RealtimeAudioTests(unittest.TestCase):
    def test_application_audio_mixes_in_stereo_without_local_monitor(self):
        class Source:
            active = True
            closed = False

            def pull_frames(self, frames, volume):
                return np.broadcast_to(np.array([0.3, -0.2], dtype=np.float32), (frames, 2)) * volume

            def close(self):
                self.closed = True

        engine = server.RealtimeAudioEngine()
        engine.running = True
        engine.monitor_enabled = True
        engine.soundpad.volume = 1.0
        source = Source()
        engine.soundpad.use_app_audio(source, "Player", 2)
        engine._out_buf.write(np.full(480, 0.1, dtype=np.float32))
        output = np.empty((480, 2), dtype=np.float32)
        engine._on_output(output, len(output), None, None)
        np.testing.assert_allclose(output[:, 0], 0.4)
        np.testing.assert_allclose(output[:, 1], -0.1)
        engine._on_monitor(output, len(output), None, None)
        self.assertFalse(output.any())
        engine.soundpad.stop()
        self.assertTrue(source.closed)

    def test_soundpad_completion_keeps_the_playback_id(self):
        player = server.SoundpadPlayer()
        with TemporaryDirectory() as directory:
            clip = Path(directory) / "clip.wav"
            sf.write(clip, np.ones(480, dtype=np.float32), 48_000)
            player.play(clip, playback_id=4)
            player.pull_frames(480)
            self.assertEqual(player.playback_state(), (4, str(clip)))
            self.assertIsNone(player.pull_frames(480))
            self.assertEqual(player.playback_state(), (4, None))

    def test_soundpad_renders_while_voice_inference_is_busy(self):
        engine = server.RealtimeAudioEngine()
        engine.running = True
        engine._out_stream = object()
        engine._gate.vad_enabled = False
        engine._block_frame = 7680
        worker = server.VoiceWorker(engine, {})
        engine._voice_worker = worker
        entered = threading.Event()
        release = threading.Event()

        class Converter:
            def prepare_index(self, rate):
                pass

            def process_audio(self, audio, **options):
                entered.set()
                if not release.wait(3):
                    raise TimeoutError("test did not release the converter")
                return audio, 0.2

            def reset(self):
                pass

        clip = np.full(480, 0.2, dtype=np.float32)
        worker.thread = threading.Thread(target=worker.process_inputs, args=(Converter(),))
        with patch.object(engine, "worker_event"):
            worker.thread.start()
            try:
                mic = np.full((7680, 1), 0.2, dtype=np.float32)
                engine._on_input(mic, len(mic), None, None)
                self.assertTrue(entered.wait(3))
                for _ in range(4):
                    engine._on_input(mic, len(mic), None, None)
                self.assertEqual(worker.inputs.qsize(), 2)

                with TemporaryDirectory() as directory:
                    path = Path(directory) / "synthetic.wav"
                    sf.write(path, clip, 48_000, subtype="FLOAT")
                    engine.play_sfx(path)
                out = np.empty((480, 2), dtype=np.float32)
                engine._on_output(out, len(out), None, None)
                np.testing.assert_allclose(out, 0.17)
            finally:
                worker.stopped.set()
                release.set()
                worker.thread.join(timeout=3)
            self.assertFalse(worker.thread.is_alive())

    def test_local_preview_never_mixes_into_virtual_output(self):
        engine = server.RealtimeAudioEngine()
        engine.running = True
        engine._mon_stream = object()
        engine.soundpad.monitor_enabled = False
        with TemporaryDirectory() as directory:
            path = Path(directory) / "preview.wav"
            sf.write(path, np.full(480, 0.2), 48_000, subtype="FLOAT")
            engine.play_sfx(path, playback_id=3, local_only=True)

            virtual = np.empty((480, 2), dtype=np.float32)
            engine._on_output(virtual, len(virtual), None, None)
            np.testing.assert_array_equal(virtual, 0)
            self.assertTrue(engine.soundpad.is_playing)

            local = np.empty((480, 2), dtype=np.float32)
            engine._on_monitor(local, len(local), None, None)
            np.testing.assert_allclose(local, 0.17)
            engine._on_monitor(local, len(local), None, None)
            self.assertEqual(engine.soundpad.playback_state(), (3, None))

    def test_clip_routing_can_switch_between_all_three_outputs(self):
        engine = server.RealtimeAudioEngine()
        engine.running = True
        engine._out_stream = object()
        engine._mon_stream = object()
        with TemporaryDirectory() as directory:
            path = Path(directory) / "routes.wav"
            sf.write(path, np.full(480, 0.2), 48_000, subtype="FLOAT")
            for local_only, monitor, expected_mic, expected_speakers in (
                (False, False, 0.17, 0.0),
                (False, True, 0.17, 0.17),
                (True, True, 0.0, 0.17),
            ):
                with self.subTest(local_only=local_only, monitor=monitor):
                    engine.play_sfx(path, local_only=local_only, monitor=monitor)
                    output = np.empty((480, 2), dtype=np.float32)
                    engine._on_output(output, len(output), None, None)
                    np.testing.assert_allclose(output, expected_mic)
                    engine._on_monitor(output, len(output), None, None)
                    np.testing.assert_allclose(output, expected_speakers)

    def test_corrupt_and_empty_wav_fail_fast(self):
        import time

        player = server.SoundpadPlayer()
        with TemporaryDirectory() as directory:
            bad = Path(directory) / "corrupt.wav"
            bad.write_bytes(b"NOT_A_VALID_RIFF_WAV_HEADER_123456")
            t0 = time.perf_counter()
            with self.assertRaises(RuntimeError):
                player.play(str(bad), playback_id=1)
            self.assertLess(time.perf_counter() - t0, 2.0)

            empty = Path(directory) / "empty.wav"
            empty.write_bytes(b"")
            with self.assertRaises(RuntimeError):
                player.play(str(empty), playback_id=2)


if __name__ == "__main__":
    unittest.main()
