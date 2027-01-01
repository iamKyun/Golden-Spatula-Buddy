"""Synthetic-only checks of the offline scene training/evaluation workflow."""
from pathlib import Path
import tempfile
import unittest

import numpy as np
from PIL import Image

import train_scenes as scenes
import frozen_run


def tile(index):
    rng = np.random.default_rng(index)
    pixels = rng.integers(10, 230, size=(64, 128, 3), dtype=np.uint8)
    pixels[32:, 72:120] = 0
    return pixels


class SceneTests(unittest.TestCase):
    def setUp(self):
        scratch = Path(__file__).resolve().parents[2] / ".work" / "temp"
        scratch.mkdir(parents=True, exist_ok=True)
        self.tmp = tempfile.TemporaryDirectory(dir=scratch)
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.file, self.out = self.root / "records.json", self.root / "out"
        self.args = ["--records", str(self.file), "--out", str(self.out)]
        self.doc = {"schema": 1, "label_version": "test-1", "rows": []}
        self.rows = self.doc["rows"]
        for split in scenes.SPLITS:
            for i, change in enumerate(({}, {"view": "opponent"}, {"phase": "combat"},
                                        {"mode": "replay"}, {}, {"visibility": "covered"},
                                        {"reviewed": False, "view": "unknown"})):
                path = f"{split}-{i}.png"
                Image.fromarray(tile(len(self.rows))).save(self.root / path)
                self.rows.append(dict({"origin": "synthetic", "width": 2560, "height": 1440,
                                       "view": "own", "mode": "live", "phase": "prep",
                                       "visibility": "clear", "path": path, "baseline": i == 3,
                                       "reviewed": True, "split": split, "ms": i * 120,
                                       "source": f"clip-{split}", "game": f"g-{split}",
                                       "cluster": f"c-{split}-{i}"}, **change))
        scenes.write(self.file, self.doc)

    def verify(self):
        scenes.write(self.file, self.doc)
        return scenes.manifest(self.file)

    def test_require_relative_private_tiles(self):
        row = self.rows[0]
        original = row["path"]
        for path in ("../mock.png", str(self.root / original), "not-a-tile.jpg"):
            row["path"] = path
            with self.assertRaises(ValueError):
                self.verify()
        row["path"] = original
        pixels = tile(0)
        pixels[50, 84] = 1
        for image in (Image.fromarray(pixels), Image.new("RGB", (1920, 1080)),
                      Image.new("RGBA", scenes.SIZE)):
            image.save(self.root / original)
            with self.assertRaises(ValueError):
                self.verify()

    def test_cross_split_leaks(self):
        for key in ("source", "game", "cluster"):
            saved = self.rows[7][key]
            self.rows[7][key] = self.rows[0][key].upper()
            with self.assertRaisesRegex(ValueError, "crosses"):
                self.verify()
            self.rows[7][key] = saved
        for value in (90, 91):
            pixels = np.full((64, 128, 3), value, dtype=np.uint8)
            pixels[32:, 72:120] = 0
            Image.fromarray(pixels).save(self.root / self.rows[7]["path"])
            if value == 90:
                Image.fromarray(pixels).save(self.root / self.rows[0]["path"])
            with self.assertRaisesRegex(ValueError, "Duplicate|Near-identical"):
                self.verify()

    def test_unreviewed_or_simulated_cannot_fill_in_real_labels(self):
        self.rows[0]["reviewed"] = 1
        with self.assertRaises(ValueError):
            self.verify()
        self.rows[0]["reviewed"] = False
        self.rows[4]["reviewed"] = False
        checked, _, _ = self.verify()
        with self.assertRaisesRegex(ValueError, "train requires"):
            scenes.development(checked)
        with self.assertRaisesRegex(ValueError, "Unreviewed"):
            scenes.data(self.file, checked[:1])
        self.rows[0]["reviewed"] = True
        self.rows[0]["origin"] = "native"
        checked, _, _ = self.verify()
        with self.assertRaisesRegex(ValueError, "train requires"):
            scenes.development(checked)

    def test_repeated_frame_counted_once_for_training(self):
        self.rows[4]["path"] = self.rows[0]["path"]
        checked, _, _ = self.verify()
        train, valid, real = scenes.development(checked)
        self.assertEqual((len(train), len(valid), real), (5, 6, False))
        self.rows[4]["phase"] = "combat"
        with self.assertRaisesRegex(ValueError, "conflicting"):
            self.verify()

    def test_calibration_and_veto_only(self):
        cutoff = scenes.select_threshold(np.array([0.75, 0.9, 0.4]), np.array([0, 1, 1]))
        self.assertEqual(cutoff, 0.75)
        with self.assertRaises(ValueError):
            scenes.select_threshold(np.array([0.75]), np.array([1]))
        checked, _, _ = self.verify()
        safe = checked[:7]
        logits = np.zeros((6, 14), dtype=np.float32)
        logits[2, 1] = 4
        stats = scenes.report(safe, logits, cutoff)
        self.assertEqual(stats["model"]["withdraw_recall"]["numerator"], 1)
        self.assertEqual(stats["combined"]["withdraw_recall"]["numerator"], 2)
        self.assertEqual(stats["combined"]["unnecessary"]["numerator"], 0)
        self.assertEqual(stats["extra_correct"], 1)
        self.assertEqual(stats["rules"]["events"]["first_detected_frame_offset_ms"]["p50"], 240)
        events = stats["combined"]["events"]
        self.assertEqual((events["observed"], events["detected"], events["missed"]), (2, 1, 1))
        self.assertEqual(events["first_detected_frame_offset_ms"]["p50"], 120)
        self.assertEqual(stats["by_label"]["view"]["unknown"]["status"], "unverified")

    def test_discontinuous_clips_are_not_timed(self):
        for change in ({"ms": 750}, {"source": "other"}, {"game": "other"},
                       {"reviewed": False}, {"width": 1920}, {"origin": "scaled"}):
            frames = [self.rows[0], {**self.rows[1], **change}]
            self.assertEqual(scenes.transitions(frames, [False, True])["observed"], 0)

    def test_export_and_frozen_evaluation(self):
        scenes.main(self.args + ["--check-only"])
        check = scenes.read(self.out / "scenes-check.json")
        self.assertNotIn("classes", check["splits"]["test"])
        self.assertFalse((self.out / "scenes.onnx").exists())
        scenes.main(self.args + ["--epochs", "2"])
        self.assertFalse((self.out / "scenes-test.json").exists())
        with self.assertRaisesRegex(ValueError, "fresh directory"):
            scenes.main(self.args)
        self.doc["label_version"] = "test-2"
        scenes.write(self.file, self.doc)
        with self.assertRaisesRegex(ValueError, "Dataset"):
            scenes.main(self.args + ["--evaluate"])
        self.doc["label_version"] = "test-1"
        scenes.write(self.file, self.doc)
        for name in ("scenes.onnx", "scenes.pt", "scenes.json.sha256"):
            path = self.out / name
            saved = path.read_bytes()
            path.write_bytes(saved + b"bad")
            with self.assertRaisesRegex(ValueError, "model|threshold"):
                scenes.main(self.args + ["--evaluate"])
            path.unlink()
            with self.assertRaisesRegex(ValueError, "backup"):
                scenes.main(self.args + ["--evaluate"])
            path.write_bytes(saved)
        path = self.out / "scenes.json"
        saved = path.read_bytes()
        frozen = scenes.read(path)
        self.assertEqual(frozen["validation"]["combined"]["unnecessary"]["numerator"], 0)
        self.assertEqual(frozen["validation"]["frames"], 6)
        for key, value in (("threshold", 0.001), ("seed", 42), ("heads", {})):
            scenes.write(path, {**frozen, key: value})
            with self.assertRaisesRegex(ValueError, "threshold"):
                scenes.main(self.args + ["--evaluate"])
        path.write_bytes(saved)
        report_path = self.out / "scenes-test.json"
        self.assertFalse(frozen_run.pending(report_path).exists())
        scenes.main(self.args + ["--evaluate"])
        report = scenes.read(report_path)
        self.assertEqual(report["policy"], "withdraw-only")
        self.assertTrue(report["simulation_only"])
        self.assertEqual(report["groups"]["synthetic"]["frames"], 6)
        self.assertEqual(report["groups"]["1440p"]["status"], "unverified")
        self.assertEqual(report["real_live"]["frames"], 0)
        self.assertEqual(report["onnx_cpu_single_tile_ms"]["count"], 6)
        self.assertGreater(report["onnx_cpu_single_tile_ms"]["p95"], 0)
        self.assertNotIn(self.rows[0]["path"], str(report))
        original = report_path.read_bytes()
        self.assertEqual(scenes.digest(report_path), frozen_run.sidecar(report_path).read_text().strip())
        with self.assertRaisesRegex(ValueError, "already evaluated"):
            scenes.main(self.args + ["--evaluate"])
        self.assertEqual(original, report_path.read_bytes())
        report_path.unlink()
        with self.assertRaisesRegex(ValueError, "already evaluated"):
            scenes.main(self.args + ["--evaluate"])

    def test_interrupted_evaluation_requires_recovery_instead_of_another_look(self):
        self.out.mkdir()
        path = self.out / "scenes-test.json"

        def interrupted():
            with self.assertRaisesRegex(ValueError, "in progress"):
                frozen_run.evaluate_once(path, lambda: self.fail("Second evaluation started"))
            raise RuntimeError("simulated inference failure")

        with self.assertRaisesRegex(RuntimeError, "simulated"):
            frozen_run.evaluate_once(path, interrupted)
        self.assertTrue(frozen_run.pending(path).exists())
        self.assertFalse(path.exists())
        with self.assertRaisesRegex(ValueError, "interrupted.*new independent holdout"):
            scenes.main(self.args + ["--evaluate"])
        with self.assertRaisesRegex(ValueError, "interrupted"):
            scenes.main(self.args)

    def test_completed_pending_report_can_be_recovered_without_a_second_inference(self):
        self.out.mkdir()
        report = self.out / "scenes-test.json"
        pending = frozen_run.pending(report)
        frozen_run.write_new(pending, frozen_run.encoded({"report": "complete"}))
        frozen_run.write_new(frozen_run.sidecar(report), scenes.digest(pending).encode("ascii"))
        with self.assertRaisesRegex(ValueError, "renaming scenes-test.json.pending"):
            scenes.main(self.args + ["--evaluate"])
        pending.write_bytes(b"partial")
        with self.assertRaisesRegex(ValueError, "Incomplete holdout report.*backup"):
            scenes.main(self.args + ["--evaluate"])
        self.assertEqual(pending.read_bytes(), b"partial")


if __name__ == "__main__":
    unittest.main()
