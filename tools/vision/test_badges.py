"""Synthetic, CPU-only checks. No recordings, ONNX or GPU required."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest

import numpy as np
from PIL import Image

import train_badges as badges


class BadgeReview(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        self.records = root / "records.json"
        self.views = root / "views"
        self.views.mkdir()
        self.out = root / "experiment"
        self.labels = self.out / "labels.json"
        self.rows = []
        rng = np.random.default_rng(140)
        for group, split in enumerate(("train", "train", "valid", "test")):
            for i, zone in enumerate(("f", "b", "b")):
                key = f"clip{group}-{i}-0"
                patch = rng.integers(0, 256, (150 if zone == "f" else 145, 127, 3), dtype=np.uint8)
                Image.fromarray(patch).save(self.views / f"{key}.jpg")
                self.rows.append(dict(source=f"clip{group}", split=split, zone=zone,
                                      path=f"raw/{key}.png", label="identity ignored"))
        badges.write(self.records, self.rows)

    def prepare(self):
        with contextlib.redirect_stdout(io.StringIO()):
            badges.prepare(self.records, self.out, 140, [1, 1, 0])
        return badges.read(self.labels)

    def review(self):
        data = self.prepare()
        for row in data["rows"]:
            if row["split"] != "test":
                row.update(star=1, reviewer="human")
        badges.write(self.labels, data)
        return data

    def test_isolate_recordings_and_views(self):
        self.assertEqual(len(badges.index(self.records)), 12)
        for bad in (dict(split="test"), dict(source="different"), dict(zone="invalid"),
                    dict(path="../clip0-0-0.png"), dict(path="raw/clip0-1-0.png")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                badges.write(self.records, [dict(self.rows[0], **bad), *self.rows[1:]])
                badges.index(self.records)
        with self.assertRaisesRegex(ValueError, "geometry"):
            badges.crop(self.views / "clip0-0-0.jpg", "b")

    def test_sampling_per_recording_zone_and_blind_label_sheet(self):
        data = self.prepare()
        self.assertEqual(len(data["rows"]), 9)
        self.assertTrue(all(r["star"] is None and r["reviewer"] is None for r in data["rows"]))
        self.assertNotIn("identity ignored", self.labels.read_text(encoding="utf-8"))
        self.assertTrue(all((self.out / f"{s}-0.png").exists() for s in badges.SPLITS))
        with self.assertRaisesRegex(ValueError, "before running"):
            badges.review_set(self.records, self.out)
        with self.assertRaisesRegex(ValueError, "overwrite"):
            self.prepare()
        with self.assertRaisesRegex(ValueError, "substitute"):
            data["rows"].pop()
            badges.write(self.labels, data)
            badges.review_set(self.records, self.out)
        with self.assertRaises(ValueError):
            list(badges.selection({}, 140, [0, -1, 0]))

    def test_reject_duplicate_pixels_across_recordings(self):
        (self.views / "clip3-0-0.jpg").write_bytes((self.views / "clip0-0-0.jpg").read_bytes())
        with self.assertRaisesRegex(ValueError, "Duplicate badge"):
            self.prepare()

    def test_require_visual_review_and_unchanged_split_and_pixels(self):
        data = self.review()
        first = data["rows"][0]
        for bad in (dict(star=True), dict(star=4), dict(reviewer="pc_badge"),
                    dict(split="test"), dict(sha256="invalid")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                data["rows"][0] = dict(first, **bad)
                badges.write(self.labels, data)
                badges.review_set(self.records, self.out)
        data["rows"][0] = first
        badges.write(self.labels, data)
        target = self.views / (first["key"] + ".jpg")
        Image.new("RGB", (127, 145 if first["zone"] == "b" else 150)).save(target)
        with self.assertRaisesRegex(ValueError, "View changed"):
            badges.review_set(self.records, self.out)

    def test_model_selection_excludes_test_labels_and_freezes_inputs(self):
        data = self.review()
        sig, fit = badges.review_set(self.records, self.out)
        self.assertEqual([r[0] for r in fit], ["train"] * 4 + ["valid"] * 2)
        with self.assertRaisesRegex(ValueError, "before running"):
            badges.review_set(self.records, self.out, include_test=True)
        for row in data["rows"]:
            if row["split"] == "test":
                row.update(star=0, reviewer="assistant-visual")
        badges.write(self.labels, data)
        hold_sig, hold = badges.review_set(self.records, self.out, include_test=True)
        self.assertEqual(hold_sig, sig)
        self.assertEqual([r[0] for r in hold], ["test"] * 3)
        path = self.out / "candidate.onnx"
        path.write_bytes(b"synthetic test")
        frozen = dict(records=badges.sha(self.records), manifest=sig, model=badges.sha(path),
                      schema=badges.SCHEMA)
        badges.write(self.out / "frozen.json", frozen)
        path.write_bytes(b"modified")
        with self.assertRaisesRegex(ValueError, "Frozen"):
            badges.evaluate(self.records, self.out)
        path.write_bytes(b"synthetic test")
        data["rows"][0]["star"] = 2
        badges.write(self.labels, data)
        with self.assertRaisesRegex(ValueError, "Frozen"):
            badges.evaluate(self.records, self.out)
        badges.write(self.out / "test.json", {})
        with self.assertRaisesRegex(ValueError, "already evaluated"):
            badges.evaluate(self.records, self.out)


class BadgeScoring(unittest.TestCase):
    def test_selective_classification(self):
        scores = np.array([[.99, .01, 0, 0], [.05, .95, 0, 0], [.01, .05, .94, 0],
                           [0, 0, 0, 1], [.01, 0, .99, 0]])
        self.assertEqual(badges.predict(scores, .95, {1, 2}).tolist(), [0, 1, 0, 0, 2])
        with self.assertRaises(ValueError):
            badges.predict(scores[:, :2], .95, {1})

    def test_known_miss_wrong_unknown_and_synthetic_are_separate(self):
        patch = np.zeros((badges.HEIGHT, badges.WIDTH, 3), dtype=np.uint8)
        rows = [("test", "private-clip", zone, star, "assistant-visual", patch)
                for zone, star in (("b", 1), ("f", 2), ("f", 3), ("f", 0))]
        report = badges.summary(rows, [1, 0, 2, 1], [1, 1, 0, 0])
        self.assertNotIn("private-clip", str(report))
        self.assertEqual(report["all"]["human_review_pending"], 4)
        counts = report["all"]["candidate"]
        self.assertEqual(counts["known"], 3)
        for key in ("correct", "missed", "wrong", "unknown", "false_accept"):
            self.assertEqual(counts[key], 1)
        self.assertEqual(report["all"]["synthetic_mask"]["false_accept"], 2)
        self.assertEqual(report["b"]["candidate"]["unverified"], [0, 2, 3])
        self.assertEqual(report["b"]["less_than_two_recordings"], [0, 1, 2, 3])
        self.assertTrue(report["b"]["natural_rejection_unverified"])
        self.assertFalse(report["f"]["natural_rejection_unverified"])
        self.assertEqual(badges.metrics([], [])["unverified"], [0, 1, 2, 3])
        for truth, preds in (([0], []), ([4], [1]), ([1], [-1]), ([[0]], [[0]])):
            with self.assertRaises(ValueError):
                badges.metrics(truth, preds)

    def test_rule_emulation_requires_paired_bar_and_plurality(self):
        patch = np.zeros((badges.HEIGHT, badges.WIDTH, 3), dtype=np.uint8)
        patch[10, 32] = (0, 245, 0)
        patch[11:14, 27:31] = (255, 215, 15)
        self.assertEqual(badges.baseline(patch), 0)
        patch[10, 33] = (0, 245, 0)
        for i, rgb in enumerate(((170, 110, 75), (130, 170, 193), (255, 215, 15)), 1):
            patch[11:14, 27:31] = rgb
            self.assertEqual(badges.baseline(patch), i)
        patch[11:14, 27:29] = (130, 170, 193)
        self.assertEqual(badges.baseline(patch), 0)

    def test_mask_is_repeatable_and_keeps_real_data_unchanged(self):
        source = np.random.default_rng(140).integers(
            0, 256, (2, badges.HEIGHT, badges.WIDTH, 3), dtype=np.uint8)
        original = source.copy()
        control = badges.masked(source, 123)
        np.testing.assert_array_equal(source, original)
        np.testing.assert_array_equal(control, badges.masked(source, 123))
        self.assertFalse(np.array_equal(source[:, :, 25:32], control[:, :, 25:32]))
        tensor = badges.normalize(source)
        self.assertEqual(tensor.shape, (2, 3, 26, 40))
        self.assertEqual(tensor.dtype, np.float32)


if __name__ == "__main__":
    unittest.main()
