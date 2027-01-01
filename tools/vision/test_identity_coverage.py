"""No Torch, local records or network required."""
import json
import unittest

from identity_coverage import coverage, markdown


LIB = {"set": 45, "heroes": [{"id": "2", "name": "乙"}, {"id": "1", "name": "甲"}]}


def case(label="1", source="private", zone="f", split="train", **kwargs):
    return dict(label=label, source=source, zone=zone, split=split, **kwargs)


class CoverageTest(unittest.TestCase):
    def test_catalog_train_model_and_holdout_are_distinct(self):
        rows = [case(), case(source=" PRIVATE "), case(zone="b"), case("?", "other"),
                case("1", "third", view="opponent"), case("2", "fourth", split="test")]
        report = coverage(LIB, rows, ["1"])
        self.assertEqual(report["train_classes"], 1)
        self.assertEqual(report["train_both_zones"], 1)
        self.assertEqual(report["all_splits_both_zones"], 0)
        a, b = report["rows"]
        self.assertEqual(a["train"]["field"], 2)
        self.assertEqual(a["train"]["bench"], 1)
        self.assertEqual(a["train"]["recordings"], 1)
        self.assertEqual(b["test"]["field"], 1)
        self.assertIn("train/b", b["gaps"])
        self.assertTrue(a["model"])
        self.assertFalse(b["model"])
        self.assertEqual(report["unlabeled"]["train"]["field"], 1)
        self.assertEqual(report["views"], {"opponent": 1, "unknown": 5})
        self.assertNotIn("private", json.dumps(report).lower())
        table = markdown(report)
        self.assertLess(table.index("| 乙 |"), table.index("| 甲 |"))
        self.assertNotIn("third", table)

    def test_linked_games_and_rebroadcasts_are_not_independent(self):
        rows = [case(source="a", session="One"), case(source="b", session=" one ", game="2"),
                case(source="c", game="2", cluster="three"), case(source="d", zone="b", cluster="Three"),
                case(source="e", zone="b", session="separate")]
        a = coverage(LIB, rows)["rows"][0]["train"]
        self.assertEqual((a["field"], a["bench"]), (3, 2))
        self.assertEqual((a["field_sources"], a["bench_sources"], a["recordings"]), (1, 2, 2))

    def test_simulations_are_reported_separately(self):
        fake = case("2", "simulation", synthetic=True)
        stats = coverage(LIB, [case(), fake], ["1", "2"])
        self.assertEqual(stats["train_classes"], 1)
        self.assertEqual(stats["synthetic_classes"], 1)
        self.assertEqual(stats["synthetic_only"], 1)
        self.assertEqual(stats["rows"][1]["train"]["recordings"], 0)
        self.assertEqual(stats["rows"][1]["synthetic"], 1)
        self.assertIn("模拟训练覆盖 1 个", markdown(stats))
        for override in (dict(split="valid"), dict(split="test"), dict(view="own"), dict(label="?")):
            with self.assertRaises(ValueError):
                coverage(LIB, [{**fake, **override}])

    def test_known_both_zones_need_all_three_splits(self):
        rows = [case("1", split, zone, split) for split in ("train", "valid", "test")
                for zone in ("f", "b")]
        self.assertEqual(coverage(LIB, rows)["all_splits_both_zones"], 1)
        self.assertEqual(coverage(LIB, rows[:-1])["all_splits_both_zones"], 0)
        self.assertIsNone(coverage(LIB, rows)["model_classes"])

    def test_mismatched_label_or_season_fails_closed(self):
        for row in (case("99"), case(view="both"), case(split="bogus"), case(zone="shop")):
            with self.assertRaises(ValueError):
                coverage(LIB, [row])
        with self.assertRaises(ValueError):
            coverage(LIB, [], ["99"])
        with self.assertRaises(ValueError):
            coverage({"set": 46, "heroes": LIB["heroes"] * 2}, [])


if __name__ == "__main__":
    unittest.main()
