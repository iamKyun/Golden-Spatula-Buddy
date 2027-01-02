"""Synthetic reports and optional local-array checks. No model or training."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

from classifiers import sha
from eval_identity import active_spec, checked_spec, compare, counts, paired_changes, summarize


def report(field, bench, view="unknown"):
    return dict(set=19, records_sha256="labels", crops_sha256="crops", roster_sha256="ids",
                field=counts(field), bench=counts(bench),
                by_view={key: {"f": counts(field if key == view else []),
                               "b": counts(bench if key == view else [])}
                         for key in ("own", "opponent", "unknown")})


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
        self.assertEqual(report["by_id"]["2"]["status"], "unverified")
        self.assertEqual(report["by_id"]["1"]["zones"]["b"]["recordings"], 1)
        self.assertIsNone(report["by_id"]["1"]["zones"]["b"]["games"])
        self.assertEqual(report["by_view"]["own"]["b"]["status"], "unverified")
        self.assertEqual(report["all"]["uncovered"], 1)
        self.assertFalse(report["by_id"]["3"]["covered"])
        self.assertEqual(report["by_id"]["3"]["miss"], 1)
        self.assertEqual([r["index"] for r in report["review"]], [2, 3])
        with self.assertRaises(ValueError):
            summarize(spec, rows, ["1", "3", "?"])

    def test_withdrawn_column_stays_in_score_order_but_not_coverage(self):
        from identity_coverage import coverage, markdown
        spec = dict(ids=["1", "2", "3"], roster=[["1", "A"], ["2", "B"], ["3", "C"]],
                    set=19, sha256="hash", threshold=.95)
        rules = {"19": {"withdrawnIdentityLabels": {"hash": [{"id": "2", "name": "B"}]}}}
        active, labels = active_spec(spec, rules)
        self.assertEqual(spec["ids"], ["1", "2", "3"])
        self.assertEqual(labels, ["?", "1", "?", "3"])
        self.assertEqual(active["ids"], ["1", "3"])
        self.assertEqual(active_spec(dict(spec, sha256="retrained"), rules)[1], ["?", "1", "2", "3"])
        rows = [dict(source="test", label=k, split="test", zone="f") for k in ["1", "2", "?", "3"]]
        report = summarize(active, rows, [labels[i] for i in [1, 2, 2, 3]])
        self.assertEqual(report["withdrawn_ids"], ["2"])
        self.assertEqual((report["classes"], report["tested_classes"]), (2, 2))
        self.assertEqual((report["all"]["miss"], report["all"]["uncovered"]), (1, 1))
        self.assertEqual(report["all"]["false_name"], 0)
        library = dict(set=19, heroes=[dict(id=i, name=n) for i, n in spec["roster"]])
        audit = coverage(library, rows, active["ids"])
        audit["withdrawn_ids"] = active["withdrawn_ids"]
        self.assertEqual(audit["model_classes"], 2)
        self.assertIn("| B | 2 | 已停用 |", markdown(audit))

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

    def test_candidate_matches_desktop_size_limits(self):
        from classifiers import IDENTITY_MODEL_BYTES, IDENTITY_SPEC_BYTES, check_identity_size
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            for name, limit in (("identity.json", 64 * 1024), ("identity.onnx", 2 * 1024**2)):
                path = directory / name
                for length in [0, limit + 1]:
                    path.write_bytes(bytes(length))
                    with self.assertRaisesRegex(ValueError, "desktop limit"):
                        checked_spec(directory, {})
                path.write_bytes(bytes(limit))
                check_identity_size(path, IDENTITY_SPEC_BYTES if name.endswith("json") else IDENTITY_MODEL_BYTES)

    def test_visible_improvement_cannot_hide_a_lost_card_in_the_same_zone(self):
        rows = [dict(source="private", label=k, zone=z, split="test")
                for k, z in zip("112??2?", "fffffbb")]
        spec = dict(ids=["1", "2"], roster=[["1", "A"], ["2", "B"]],
                    set=19, sha256="hash", threshold=.97)
        def run(predictions):
            return dict(summarize(spec, rows, predictions), records_sha256="labels",
                        crops_sha256="crops", roster_sha256="ids")
        old, new = run("1??1?2?"), run("?12?12?")
        self.assertTrue(compare(new, old))
        detail = paired_changes(new, old, rows)
        self.assertFalse(detail["no_new_errors"])
        self.assertEqual(detail["field"]["gained"], 2)
        self.assertEqual(detail["field"]["lost"], 1)
        self.assertEqual(detail["field"]["new_unverified"], 1)
        self.assertEqual(detail["field"]["removed_unverified"], 1)
        self.assertNotIn("private", json.dumps(detail))
        safe = paired_changes(run("112??2?"), old, rows)
        self.assertTrue(safe["no_new_errors"])
        self.assertEqual(safe["field"]["gained"], 2)
        self.assertEqual(safe["bench"]["lost"], 0)
        self.assertEqual(paired_changes(run("112??1?"), old, rows)["bench"]["new_wrong"], 1)
        for invalid in [[], old["review"] * 2, [dict(index=1, expected="2", predicted="1")]]:
            with self.assertRaises(ValueError):
                paired_changes(new, dict(old, review=invalid), rows)

    def test_replay_gate_rejects_trading_one_zone_for_another(self):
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
        with self.assertRaises(ValueError):
            compare(report(good, good), dict(old, by_view={}))

    def test_false_names_must_not_replace_wrong_ids_or_vice_versa(self):
        fixed = [("a", "a"), ("?", "?")]
        for before, after in (([("b", "a"), ("?", "?")], [("b", "?"), ("?", "a")]),
                              ([("b", "?"), ("?", "a")], [("b", "a"), ("?", "?")])):
            old = report(fixed + before + [("a", "?")], fixed)
            new = report(fixed + after + [("a", "a")], fixed)
            self.assertFalse(compare(new, old))

    def test_stronger_unknown_data_cannot_hide_regression_on_an_owned_board(self):
        fixed = [("a", "a"), ("?", "?")]
        for view in ("own", "opponent"):
            for other in ([("a", "b"), ("?", "?")], [("a", "a"), ("?", "b")], [("a", "?"), ("?", "?")]):
                def aggregate(explicit, unknown):
                    result = report(explicit + unknown, fixed)
                    result["by_view"][view]["f"] = counts(explicit)
                    result["by_view"]["unknown"]["f"] = counts(unknown)
                    return result
                old = aggregate(fixed, [("a", "b"), ("b", "?"), ("?", "b")])
                new = aggregate(other, [("a", "a"), ("b", "b"), ("?", "?")])
                self.assertFalse(compare(new, old))

    def test_per_hero_independent_games_and_confusions(self):
        rows = [dict(source="private-recording", game=game, split="test", label=label, zone="f")
                for game, label in [("private-one", "1"), ("private-one", "1"),
                                    ("private-two", "1"), ("private-two", "?")]]
        spec = dict(ids=["1", "2"], roster=[["1", "A"], ["2", "B"]], set=19,
                    sha256="hash", threshold=.97)
        result = summarize(spec, rows, ["1", "2", "?", "2"])
        self.assertNotIn("private", json.dumps(result))
        self.assertTrue(result["experiment_only"])
        one, two = result["by_id"].values()
        self.assertEqual(one["zones"]["f"], {
            "games": 2, "recordings": 1, "samples": 3, "status": "measured"})
        self.assertEqual((one["miss"], one["wrong_id"]), (1, 1))
        self.assertEqual((two["false_name"], two["confused_for"]), (1, 1))
        self.assertEqual(result["by_view"]["unknown"]["f"]["status"], "measured")
        self.assertEqual(result["by_view"]["own"]["f"]["status"], "unverified")


@unittest.skipUnless(all(importlib.util.find_spec(x) for x in ("cv2", "torch", "onnxruntime", "numpy")),
                     "Optional local vision dependencies not installed")
class IdentityInputs(unittest.TestCase):
    def test_simulations_never_become_recordings_or_independent_evidence(self):
        import numpy as np
        from train_identity import check_groups, split_summary, training_weights
        trial = dict(source="render", label="1", split="train", zone="f", synthetic=True)
        for override in (dict(split="test"), dict(split="valid"), dict(view="own"), dict(label="?"),
                         dict(synthetic="false"), dict(game="not-an-actual-game")):
            with self.assertRaises(ValueError):
                check_groups({**trial, **override}, {})
        check_groups(trial, {})
        info = split_summary([trial])["train"]
        self.assertEqual((info["recordings"], info["synthetic"], info["synthetic_classes"]), (0, 1, 1))
        labels, zones = np.array([0, 1, 2, 2, 2, 2]), np.array(list("fbfbfb"))
        fake = labels == 2
        w = training_weights(labels, zones, True, True, fake, .25)
        self.assertAlmostEqual(w[fake].sum(), .25)
        self.assertAlmostEqual(w[~fake].sum(), .75)
        for fraction in (0, .51):
            with self.assertRaises(ValueError):
                training_weights(labels, zones, False, False, fake, fraction)

    def test_trial_averaging_and_shapes(self):
        import copy
        import numpy as np
        import torch
        from train_identity import build, sample_weights, update_average
        torch.set_num_threads(2)
        original = build(5).eval()
        wider = build(5, wide=True).eval()
        self.assertEqual(original[0].out_channels, 20)
        self.assertEqual(wider[0].out_channels, 24)
        for net in (original, wider):
            self.assertEqual(tuple(net(torch.zeros((2, 3, 48, 40))).shape), (2, 5))
        shadow = copy.deepcopy(wider).requires_grad_(False)
        with torch.no_grad():
            wider[0].weight.fill_(3.)
            shadow[0].weight.zero_()
            wider[1].num_batches_tracked.fill_(7)
        update_average(shadow, wider, 0)
        self.assertTrue(torch.allclose(shadow[0].weight, torch.ones_like(shadow[0].weight)))
        self.assertEqual(shadow[1].num_batches_tracked.item(), 7)
        self.assertTrue(torch.all(wider[0].weight == 3.))
        y, z = np.array([0, 0, 1, 2]), np.array(["f", "b", "b", "f"])
        regular, trial = sample_weights(y, z, False), sample_weights(y, z, False, wide=True)
        self.assertAlmostEqual(trial.sum(), 1.)
        self.assertGreater(trial[0], regular[0])


    def test_epoch_ranking_requires_a_working_rejection_threshold(self):
        import numpy as np
        from train_identity import valid_checkpoint, validation_threshold
        truth = np.array([0, 1, 2])
        bad = np.array([[0., 30., 0.], [0., 25., 0.], [0., 0., 20.]])
        noisy = np.array([[0., 4., 0.], [0., 25., 0.], [0., 0., 20.]])
        good = noisy.copy()
        good[0] = [5., 0., 0.]
        self.assertIsNone(valid_checkpoint(bad, truth))
        self.assertGreater(valid_checkpoint(good, truth), valid_checkpoint(noisy, truth))
        self.assertEqual(valid_checkpoint(good, truth)[0], 2)
        self.assertGreater(validation_threshold(noisy, truth), .95)
        with self.assertRaises(ValueError):
            valid_checkpoint(good * np.nan, truth)

    def test_validation_breakdown_never_uses_test_classes_or_paths(self):
        import numpy as np
        from train_identity import validation_breakdown
        rows = [dict(split=part, label=key, zone=zone, path="private") for part, key, zone in
                [("train", "1", "b"), ("valid", "2", "f"), ("valid", "3", "b"),
                 ("test", "test-only", "b"), ("valid", "?", "f"), ("valid", "1", "f")]]
        logits = np.array([[0., 0., 10.], [10., 0., 0.], [0., 10., 0.], [0., 1., 0.]])
        report = validation_breakdown(rows, ["?", "1", "2"], logits, .95)
        self.assertEqual(set(report), {"1", "2", "3", "?"})
        self.assertEqual(report["2"]["f"]["correct"], 1)
        self.assertEqual(report["3"]["b"]["miss"], 1)
        self.assertEqual(report["1"]["f"]["miss"], 1)
        self.assertEqual(report["?"]["f"]["wrong"], 1)
        self.assertNotIn("private", json.dumps(report))
        with self.assertRaises(ValueError):
            validation_breakdown(rows, ["?", "1", "2"], logits[1:], .95)

    def test_held_out_only_labels_are_positive_but_never_training_outputs(self):
        import cv2
        import numpy as np
        from train_identity import dataset, metrics, split_summary

        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            rows = []
            for i, (split, label) in enumerate((("train", "1"), ("valid", "3"),
                                                  ("test", "3"), ("test", "?"))):
                name = str(i) + ".png"
                self.assertTrue(cv2.imwrite(str(root / name), np.full((48, 40, 3), i, dtype=np.uint8)))
                rows.append(dict(source="private-" + split, split=split, label=label, zone="f", path=name))
            file = root / "records.json"
            file.write_text(json.dumps(rows))
            classes = ["?", "1", "2"]
            data, _, y = dataset(file, classes, {"1", "2", "3"})
            self.assertEqual(classes, ["?", "1", "2"])
            self.assertEqual(y.tolist(), [1, 3, 3, 0])
            self.assertNotIn("private", json.dumps(split_summary(data)))
            self.assertIsNone(split_summary(data)["test"]["games"])
            logits = np.array([[0., 10., 0.], [10., 0., 0.], [0., 10., 0.], [0., 10., 0.]])
            result = metrics(logits, y, np.ones(4, dtype=bool), .95)
            self.assertEqual((result["known"], result["uncovered"], result["correct"]), (3, 2, 1))
            self.assertEqual((result["miss"], result["wrong_id"], result["false_name"]), (1, 1, 1))
            with self.assertRaises(ValueError):
                dataset(file, classes, {"1", "2"})
            rows[0]["label"] = "3"
            file.write_text(json.dumps(rows))
            with self.assertRaises(ValueError):
                dataset(file, classes, {"1", "2", "3"})

    def test_source_game_and_cluster_groups_are_case_insensitive(self):
        from train_identity import check_groups
        for key in ("source", "session", "game", "cluster"):
            groups = {}
            check_groups(dict(source="one", session="original", game="first", cluster="sample", split="train"), groups)
            test = dict(source="two", game="second", cluster="other", split="test")
            test[key] = {"source": " ONE ", "session": "Original", "game": "First", "cluster": "Sample"}[key]
            with self.assertRaisesRegex(ValueError, "split across sets"):
                check_groups(test, groups)

    def test_validation_cannot_pass_by_rejecting_everything(self):
        import numpy as np
        from train_identity import validation_threshold

        logits = np.array([[10., 0.], [0., 10.]])
        self.assertEqual(validation_threshold(logits, np.array([0, 1])), .95)
        # Index 2 is a real hero outside the two-column model, not the
        # unknown category. Even blanking it leaves no correct names.
        with self.assertRaises(ValueError):
            validation_threshold(logits, np.array([0, 2]))
        with self.assertRaises(ValueError):
            validation_threshold(logits[[0, 0]], np.array([0, 1]))
        with self.assertRaises(ValueError):
            validation_threshold(logits, np.array([1, 1]))


if __name__ == "__main__":
    unittest.main()
