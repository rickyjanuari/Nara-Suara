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
        wc.check_cancelled()  # should not raise
        wc._cancelled = True
        with self.assertRaises(wc.CancelledError):
            wc.check_cancelled()
        wc.reset_cancel()
        wc.check_cancelled()


if __name__ == "__main__":
    unittest.main()
