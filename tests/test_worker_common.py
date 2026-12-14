import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "scripts", "workers"))
import worker_common as wc


class TestWorkerCommon(unittest.TestCase):
    def test_split_chunks_short(self):
        self.assertEqual(wc.split_chunks("  Halo   dunia. "), ["Halo dunia."])
        self.assertEqual(wc.split_chunks("   "), [])

    def test_split_chunks_long_sentences(self):
        text = "Kalimat pertama cukup panjang. " * 15
        chunks = wc.split_chunks(text, max_chunk=80)
        self.assertGreater(len(chunks), 1)
        for c in chunks:
            self.assertLessEqual(len(c), 80)

    def test_srt_time_formatting(self):
        self.assertEqual(wc.srt_time(0), "00:00:00,000")
        self.assertEqual(wc.srt_time(65.432), "00:01:05,432")
        self.assertEqual(wc.srt_time(3661.5), "01:01:01,500")
        self.assertEqual(wc.srt_time(-1.0), "00:00:00,000")

    def test_cooperative_cancel(self):
        wc.reset_cancel()
        wc.check_cancelled()

    def test_apply_edge_fade(self):
        try:
            import numpy as np
        except ImportError:
            self.skipTest("numpy not installed in system python")
        wav = np.ones(1000, dtype=np.float32)
        faded = wc.apply_edge_fade(wav, sr=16000, fade_ms=10)
        self.assertAlmostEqual(float(faded[0]), 0.0, places=5)
        self.assertAlmostEqual(float(faded[-1]), 0.0, places=5)
        self.assertAlmostEqual(float(faded[500]), 1.0, places=5)

    def test_make_shorts_cues(self):
        cues = [(0.0, 4.0, "Satu dua tiga empat lima enam tujuh delapan")]
        shorts = wc.make_shorts_cues(cues, max_words=4)
        self.assertEqual(len(shorts), 2)
        self.assertEqual(shorts[0][2], "Satu dua tiga empat")
        self.assertEqual(shorts[1][2], "lima enam tujuh delapan")
        self.assertAlmostEqual(shorts[0][0], 0.0)
        self.assertAlmostEqual(shorts[1][1], 4.0)  # should not raise
        wc._cancelled = True
        with self.assertRaises(wc.CancelledError):
            wc.check_cancelled()
        wc.reset_cancel()
        wc.check_cancelled()

    def test_apply_edge_fade(self):
        try:
            import numpy as np
        except ImportError:
            self.skipTest("numpy not installed in system python")
        wav = np.ones(1000, dtype=np.float32)
        faded = wc.apply_edge_fade(wav, sr=16000, fade_ms=10)
        self.assertAlmostEqual(float(faded[0]), 0.0, places=5)
        self.assertAlmostEqual(float(faded[-1]), 0.0, places=5)
        self.assertAlmostEqual(float(faded[500]), 1.0, places=5)

    def test_make_shorts_cues(self):
        cues = [(0.0, 4.0, "Satu dua tiga empat lima enam tujuh delapan")]
        shorts = wc.make_shorts_cues(cues, max_words=4)
        self.assertEqual(len(shorts), 2)
        self.assertEqual(shorts[0][2], "Satu dua tiga empat")
        self.assertEqual(shorts[1][2], "lima enam tujuh delapan")
        self.assertAlmostEqual(shorts[0][0], 0.0)
        self.assertAlmostEqual(shorts[1][1], 4.0)


if __name__ == "__main__":
    unittest.main()

class TestActingTags(unittest.TestCase):
    def test_parse_pause_and_style(self):
        parts = wc.parse_acting_tags("Halo [jeda 0,5] dunia [bisik] rahasia [normal] biasa")
        self.assertEqual(parts[1], ("pause", 0.5))
        self.assertEqual(parts[3][1], "rahasia")
        self.assertIn("berbisik", parts[3][2])
        self.assertIsNone(parts[4][2])

    def test_strip_keeps_scene_marker(self):
        self.assertEqual(wc.strip_acting_tags("[Hook] Halo [tekanan] dunia"),
                         "[Hook] Halo dunia")
        self.assertTrue(wc.has_acting_tags("[pause 0.25] Hai"))
        self.assertFalse(wc.has_acting_tags("Hai biasa"))
