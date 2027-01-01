"""Private-data-free checks for training-only unit view preparation."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from classifiers import fingerprint


@unittest.skipUnless(all(importlib.util.find_spec(x) for x in ("cv2", "numpy", "onnxruntime", "torch")),
                     "Optional vision dependencies")
class UnitViews(unittest.TestCase):
    def setUp(self):
        import numpy as np
        import cv2
        from identity_views import prepare
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.records = self.root / "records.json"
        self.manifest = self.root / "views.json"
        self.output = self.root / "more.json"
        self.prepare = prepare
        self.lib = {"set": 7, "heroes": [{"id": "1", "name": "A"}, {"id": "2", "name": "B"}]}
        self.unit = {"id": "1", "name": "A", "views": ["a.png", "b.png"]}
        self.views = {"set": 7, "roster": fingerprint([["1", "A"], ["2", "B"]]), "heroes": [self.unit]}
        self.rows = []
        for i, key in enumerate(("train", "valid", "test")):
            path = key + ".png"
            self.rows.append(dict(source=key, zone="b", path=path, split=key, label="2"))
            (self.root / path).write_bytes(cv2.imencode(".png", np.full((48, 40, 3), i, np.uint8))[1].tobytes())
        self.records.write_text(json.dumps(self.rows))
        view = np.zeros((96, 80, 4), dtype=np.uint8)
        view[28:76, 20:64] = [50, 180, 90, 255]
        for name in self.unit["views"]:
            (self.root / name).write_bytes(cv2.imencode(".png", view)[1].tobytes())

    def build(self, views=None):
        self.manifest.write_text(json.dumps(views or self.views))
        return self.prepare(self.lib, self.records, self.manifest, self.output, 3186)

    def test_training_only_preserves_real_rows_and_repeats_with_same_seed(self):
        from train_identity import dataset
        self.assertEqual(self.build(), 2)
        rows, x, _ = dataset(self.output, ["?", "1", "2"])
        self.assertEqual(rows[:3], self.rows)
        self.assertEqual(json.loads(self.records.read_text()), self.rows)
        self.assertEqual([r["zone"] for r in rows[3:]], ["f", "b"])
        self.assertTrue(all(r["split"] == "train" and r["synthetic"] and r["label"] == "1"
                            and "game" not in r and "view" not in r for r in rows[3:]))
        self.assertEqual(x.shape, (5, 3, 48, 40))
        with self.assertRaises(ValueError):
            self.build()
        self.output = self.root / "other.json"
        self.build()
        self.assertEqual(x.tobytes(), dataset(self.output, ["?", "1", "2"])[1].tobytes())

    def test_invalid_identity_and_path_cannot_create_output(self):
        for changed in ({"set": 8}, {"roster": "not-current"}, {"heroes": []},
                        {"heroes": [dict(self.unit, name="B")]},
                        {"heroes": [dict(self.unit, views=["../elsewhere.png"])]},
                        {"heroes": [dict(self.unit, views=["a.png", "a.png"])]},
                        {"heroes": [dict(self.unit, views=["train.png"])]},
                        {"heroes": [dict(self.unit, views=["a.png"]),
                                    dict(id="2", name="B", views=["b.png"])]}):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                self.build(dict(self.views, **changed))
            self.assertFalse(self.output.exists())
            self.assertFalse(self.output.with_suffix("").exists())

    def test_prepared_manifest_cannot_be_mixed_in_twice(self):
        self.build()
        self.records = self.output
        self.output = self.root / "other.json"
        with self.assertRaises(ValueError):
            self.build()


if __name__ == "__main__":
    unittest.main()
