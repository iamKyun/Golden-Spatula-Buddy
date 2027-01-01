"""No model downloads or training environment required."""
import json
from pathlib import Path
import tempfile
import unittest

from classifiers import sha
from eval_identity import checked_spec, compare, counts, summarize


class IdentityReport(unittest.TestCase):
    def test_unknown_different_from_miss_or_wrong_identity(self):
        pairs = [("a", "a"), ("a", "b"), ("b", "?"), ("?", "a"), ("?", "?")]
        self.assertEqual(counts(pairs), {
            "known": 3, "correct": 1, "miss": 1, "wrong_id": 1,
            "negative": 2, "false_name": 1, "precision": [1, 3], "recall": [1, 3],
            "false_positive_rate": [1, 2]})

    def test_uncovered_is_a_miss_and_unseen_is_untested(self):
        rows = [dict(source="private", label=hero, zone=zone, split=split, view=view)
                for hero, zone, split, view in [("1", "f", "train", "own"),
                                                ("1", "b", "test", "own"),
                                                ("3", "f", "test", "opponent"),
                                                ("?", "b", "test", "unknown")]]
        spec = dict(ids=["1", "2"], roster=[["1", "A"], ["2", "B"], ["3", "C"]],
                    set=19, sha256="hash", threshold=.97)
        report = summarize(spec, rows, ["1", "?", "2"])
        self.assertNotIn("private", json.dumps(report))
        self.assertEqual(report["by_view"]["opponent"]["f"]["miss"], 1)
        self.assertEqual(report["all"]["known"], 2)
        self.assertEqual(report["bench"]["precision"], [1, 2])
        self.assertEqual(report["tested_classes"], 1)
        self.assertIsNone(report["by_id"]["2"]["correct"])
        self.assertFalse(report["by_id"]["3"]["covered"])
        self.assertEqual(report["by_id"]["3"]["miss"], 1)
        self.assertEqual([r["index"] for r in report["review"]], [2, 3])
        with self.assertRaises(ValueError):
            summarize(spec, rows, ["1", "3", "?"])

    def test_digest_threshold_and_output_order_must_match(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            library = dict(set=19, heroes=[dict(id=1, name="A"), dict(id=2, name="B")])
            manifest = dict(format=1, set=19, roster=[["1", "A"], ["2", "B"]],
                            ids=["1", "2"], threshold=.95, sha256=sha(b"fake"))
            (path / "identity.onnx").write_bytes(b"fake")
            for fields in [{}, {"ids": ["2", "1"]}, {"threshold": .94}, {"set": 18},
                           {"sha256": "x"}, {"roster": [["1", "A"], ["2", "C"]]}]:
                (path / "identity.json").write_text(json.dumps({**manifest, **fields}))
                if fields:
                    with self.assertRaises(ValueError):
                        checked_spec(path, library)
                else:
                    self.assertEqual(checked_spec(path, library), manifest)

    def test_replay_gate_rejects_trading_one_zone_for_another(self):
        def report(a, b):
            return dict(set=19, records_sha256="labels", crops_sha256="crops", roster_sha256="ids",
                        field=counts(a), bench=counts(b))
        weak = [("a", "a"), ("b", "?"), ("?", "?")]
        good = [("a", "a"), ("b", "b"), ("?", "?")]
        bad = [("a", "a"), ("b", "b"), ("?", "b")]
        old = report(weak, weak)
        self.assertTrue(compare(report(good, weak), old))
        self.assertFalse(compare(report(weak, weak), old))
        self.assertFalse(compare(report(good, bad), old))
        self.assertFalse(compare(report(weak, good), report(good, weak)))
        self.assertFalse(compare(report([("a", "?"), ("b", "?"), ("?", "?")], good), old))
        with self.assertRaises(ValueError):
            compare(report(good, good), dict(old, crops_sha256="different"))


if __name__ == "__main__":
    unittest.main()
