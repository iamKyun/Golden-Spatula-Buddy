import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np
import torch

import train_shop_names as shop


class StudyTests(unittest.TestCase):
    def test_graph_takes_the_same_glyph_size_as_the_reader(self):
        net = shop.model(35).eval()
        with torch.inference_mode():
            result = net(torch.zeros((2, 1, 32, 128)))
        self.assertEqual(list(result.shape), [2, 36])  # roster plus unknown
        self.assertTrue(torch.isfinite(result).all())

    def test_isolated_trial_never_replaces_files(self):
        with tempfile.TemporaryDirectory() as root:
            work = Path(root)
            for tag in ("", ".", "../live", r"dir\trial", ".cache", "A" * 49):
                with self.assertRaises(ValueError):
                    shop.output_directory(work, tag)
            path = shop.output_directory(work, "name-test_01")
            self.assertEqual(path, work.resolve() / "name-trials" / "name-test_01")
            (path / "names.onnx").write_bytes(b"keep")
            with self.assertRaises(FileExistsError):
                shop.output_directory(work, "name-test_01")
            self.assertEqual((path / "names.onnx").read_bytes(), b"keep")

    def test_sorted_distinct_labels_are_bound_to_this_season(self):
        heroes = [dict(id=str(n), name=f"甲{n}") for n in range(35, 0, -1)]
        labels = shop.season_labels(dict(set=7, heroes=heroes))
        self.assertEqual(labels, sorted((r["id"], r["name"]) for r in heroes))
        for row in [dict(id="1", name="乙"), dict(id="38", name="甲2"),
                    dict(id="A", name="乙"), dict(id="38", name=" "), None]:
            with self.assertRaises(ValueError):
                shop.season_labels(dict(set=7, heroes=heroes + [row]))
        for season in (0, "7", None, True):
            with self.assertRaises(ValueError):
                shop.season_labels(dict(set=season, heroes=heroes))

    def test_font_holdout_and_two_stage_masks_are_repeatable(self):
        self.assertFalse(set(shop.CHECK) & set(shop.TRAIN))
        # A simulated glyph allows this regression test to run on non-Chinese hosts.
        ink = np.zeros((23, 24), np.uint8)
        ink[::4, :] = 255
        ink[:, ::5] = 255
        with patch.object(shop, "draw", return_value=ink):
            a = shop.samples(["甲", "乙乙"], 4, ["demo"], 41, "cpu")
            b = shop.samples(["甲", "乙乙"], 4, ["demo"], 41, "cpu")
        self.assertTrue(all(torch.equal(x, y) for x, y in zip(a, b)))
        x, y, h = a
        self.assertEqual(list(x.shape[1:]), [1, 32, 128])
        self.assertEqual(set(x.unique().tolist()), {0, 1})
        self.assertEqual((int((y == 0).sum()), int((y == 1).sum())), (4, 4))
        self.assertGreater(int((y == 2).sum()), 4)
        self.assertTrue((h <= 12).any() and (h > 17).any())

    def test_report_counts_confident_errors_and_unknowns_for_each_size(self):
        class Fixed(torch.nn.Module):
            def forward(self, x):
                return x.float()

        y = torch.tensor([0, 1, 1, 2, 0, 2])
        heights = torch.tensor([8, 12, 14, 17, 18, 30])
        scores = torch.tensor([[10, 0, 0], [8, 9, 0], [10, 0, 0], [0, 0, 10],
                               [0, 0, 10], [10, 0, 0]])
        result = shop.evaluate(Fixed(), (scores, y, heights), 2)
        self.assertEqual(result["small"], dict(known=2, other=0, correct=1, wrong=0))
        self.assertEqual(result["medium"], dict(known=1, other=1, correct=0, wrong=1))
        self.assertEqual(result["large"], dict(known=1, other=1, correct=0, wrong=1))


if __name__ == "__main__":
    unittest.main()
