"""Offline source checks with synthetic in-memory HUD patterns only."""
import json
from pathlib import Path
import tempfile
import unittest

import cv2
import numpy as np

from replay_sources import audit, extract


class ReplaySources(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.image = np.random.default_rng(42).integers(0, 256, (720, 1280, 3), dtype=np.uint8)
        self.label = [490, 460, "b", "7"]
        self.row = dict(source="private-recording", path="train.png", split="train",
                        session="stream-day", game="match", cluster="duplicate")
        self.save("train.png", np.zeros((48, 40, 3), np.uint8))

    def save(self, name, data, level=3):
        success, encoded = cv2.imencode(".png", data, [cv2.IMWRITE_PNG_COMPRESSION, level])
        self.assertTrue(success)
        (self.root / name).write_bytes(encoded.tobytes())

    def records(self, *rows):
        path = self.root / "records.json"
        path.write_text(json.dumps(rows or [self.row]), encoding="utf-8")
        return [path]

    def replay(self, name="gameA", image=None, source="unseen", **fields):
        frame = {"file": f"{name}.png", "labels": [self.label], **fields}
        self.save(frame["file"], self.image if image is None else image)
        path = self.root / (name + ".json")
        path.write_text(json.dumps({"set": 19, "source": source, "frames": [frame]}), encoding="utf-8")
        return path

    def test_isolated_replay_discloses_only_counts(self):
        result = audit(self.records(), [self.replay()])
        self.assertTrue(result["batches"][0]["separate"])
        self.assertEqual(result["batches"][0]["missing_groups"], 1)
        for text in ["private", "unseen", "match", "train.png", "gameA", "duplicate"]:
            self.assertNotIn(f'"{text}"', json.dumps(result))

    def test_training_and_validation_links_survive_normalization_and_transitive_joins(self):
        for field in ("source", "game", "session", "cluster"):
            with self.subTest(field=field):
                replay = self.replay(**{field: " " + self.row[field].upper()})
                row = audit(self.records(), [replay])["batches"][0]
                self.assertEqual(row["linked_to_fit"], 1)
                self.assertFalse(row["separate"])
        validation = dict(self.row, split="valid", source="other", session="other",
                          game="other", cluster="linked")
        check = audit(self.records(self.row, validation),
                      [self.replay(session="bridge"), self.replay("gameB", source="third",
                                                                session="bridge", cluster="linked")])
        self.assertEqual([b["linked_to_fit"] for b in check["batches"]], [1, 1])

    def test_identical_crop_cannot_be_renamed_into_holdout(self):
        for zone in ("f", "b"):
            self.label[2] = zone
            crop = extract(self.image, self.label)
            self.assertEqual(crop.shape, (48, 40, 3))
            self.save("train.png", crop, level=9)
            result = audit(self.records(), [self.replay()])
            row = result["batches"][0]
            self.assertFalse(row["separate"])
            self.assertEqual((row["matched_pixels"], row["linked_to_fit"]), (1, 0))

    def test_cross_batch_copies_and_reused_test_recordings_are_distinct(self):
        image = self.image.copy()
        image[1, 1] = 0
        result = audit(self.records(), [self.replay(), self.replay("gameB", image, "another")])
        for batch in result["batches"]:
            self.assertEqual((batch["shared_crops"], batch["shared_frames"]), (1, 0))
            self.assertFalse(batch["separate"])
        held = dict(self.row, source="fresh", split="test", session="B", game="b2", cluster="c3")
        batch = audit(self.records(self.row, held), [self.replay(source="fresh")])["batches"][0]
        self.assertTrue(batch["separate"])
        self.assertEqual(batch["linked_to_test"], 1)

    def test_missing_source_invalid_coordinates_and_synthetic_frames_fail(self):
        for fields in [dict(source=" "), dict(game=""), dict(synthetic=True),
                       dict(labels=[[-1, 200, "f", "?"]]), dict(labels=[[500, 300, "x", "?"]])]:
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                audit(self.records(), [self.replay(**fields)])
        with self.assertRaises(ValueError):
            audit(self.records(dict(self.row, path="../outside.png")), [self.replay()])


if __name__ == "__main__":
    unittest.main()
