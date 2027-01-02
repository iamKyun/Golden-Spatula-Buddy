"""Privacy and split-isolation checks for rebroadcast review."""
import json
import unittest

import numpy as np

from identity_links import descriptor, mutual, scan
from identity_coverage import coverage, markdown


def example(shift=420, delay=120):
    # No shared labels, filenames or exact images. Same four appearances
    # on two sufficiently separated boards, with mild re-encoding noise.
    rng = np.random.default_rng(9)
    crops = rng.uniform(-1, 1, (8, 3, 12, 10)).repeat(4, axis=2).repeat(4, axis=3).astype("f")
    encoded = (crops + rng.normal(0, .018, crops.shape)).clip(-1, 1).astype("f")
    rows = [dict(source=f"private/{source}", split=source, zone="f" if i % 2 else "b",
                 label="?" if start else "1", time=start + (i // 4) * delay)
            for source, start in [("train", 0), ("valid", shift)] for i in range(8)]
    return rows, np.concatenate([crops, encoded])


class LinksTest(unittest.TestCase):
    def test_suspected_rebroadcast_does_not_modify_groups_or_publish_origins(self):
        rows, x = example()
        before = json.dumps(rows)
        report = scan(rows, x)
        self.assertEqual(json.dumps(rows), before)
        self.assertEqual(report["unlinked"], 1)
        pair, = report["leads"]
        self.assertEqual(pair["positions"], [4, 4])
        self.assertEqual(pair["splits"], ["train", "valid"])
        for i, j in pair["examples"]:
            self.assertEqual(j-i, 8)
            self.assertGreater(i, 0)
        db = {"set": 1, "heroes": [{"id": "1", "name": "角色"}]}
        table = markdown(dict(coverage(db, rows), links=report))
        self.assertIn("待核对", table)
        self.assertIn("训练 / 验证", table)
        self.assertNotIn("private", table + json.dumps(report))
        for row in rows:
            row.update(session="shared", split="train")
        report = scan(rows, x)
        self.assertTrue(report["leads"][0]["linked"])
        self.assertEqual(report["unlinked"], 0)

    def test_same_scene_or_inconsistent_timeline_is_insufficient(self):
        rows, x = example()
        for delay in (50, 0, -10, 370):
            for r in rows[-4:]:
                r["time"] = 420 + delay
            self.assertFalse(scan(rows, x)["leads"])
        rows, x = example()
        x[4:8] = x[:4]
        x[12:] = x[8:12]
        self.assertFalse(scan(rows, x)["leads"])
        self.assertFalse(scan(rows, np.ones_like(x))["leads"])

    def test_no_cross_zone_synthetic_or_untimed_votes(self):
        rows, x = example()
        rows[-1]["zone"] = "b"
        self.assertFalse(scan(rows, x)["leads"])
        rows[-1]["zone"] = "f"
        rows[-1]["synthetic"] = True
        result = scan(rows, x)
        self.assertFalse(result["leads"])
        self.assertEqual(result["timed_crops"], 15)
        rows[-1].pop("synthetic")
        for invalid in (None, True, -1, float("nan"), float("inf"), "3"):
            rows[-1]["time"] = invalid
            result = scan(rows, x)
            self.assertEqual(result["missing_time"], 1)
            self.assertFalse(result["leads"])

    def test_matching_is_one_to_one_and_stable_across_tiles(self):
        rows, x = example()
        v = descriptor(x)
        for size in (1, 3, 256):
            self.assertEqual(list(mutual(v[:8], v[8:], block=size)), [(i, i) for i in range(8)])
        self.assertEqual(len(list(mutual(v[:1], v[:1].repeat(5, axis=0), block=2))), 1)
        with self.assertRaises(ValueError):
            scan(rows[:-1], x)
        with self.assertRaises(ValueError):
            scan(rows, x[:, :, :-2])


if __name__ == "__main__":
    unittest.main()
