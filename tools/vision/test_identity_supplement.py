"""Supplemental identity training must preserve old answers and reject unverified IDs."""
import importlib.util
import unittest


@unittest.skipUnless(all(importlib.util.find_spec(x) for x in ("cv2", "torch", "onnxruntime", "numpy")),
                     "Optional local vision dependencies not installed")
class SupplementTests(unittest.TestCase):
    def test_only_real_classes_from_distinct_training_recordings(self):
        from identity_supplement import eligible_ids
        rows = [dict(split="train", label="1", source="A", path=f"{i}.png") for i in range(8)]
        for row in (dict(source="b", synthetic=True), dict(source="b", split="valid"),
                    dict(source="b", split="test"), dict(source=" a ")):
            self.assertFalse(eligible_ids(rows + [{**rows[1], **row}], set()))
        more = rows + [dict(split="train", label="1", source="b", path="new.png")]
        self.assertEqual(eligible_ids(more, set()), {"1"})
        self.assertEqual(eligible_ids(more, {"1"}), set())
        self.assertEqual(eligible_ids(more[2:], set()), set())
        self.assertEqual(eligible_ids([dict(r, time=13) for r in more], set()), set())
        self.assertEqual(eligible_ids(more[2:] * 4, set()), set())

    def test_shared_sessions_and_matching_frames_are_one_piece_of_evidence(self):
        from identity_supplement import eligible_ids
        rows = [dict(split="train", label="2", path=f"{i}.png", source="a" if i < 4 else "b")
                for i in range(8)]
        self.assertEqual(eligible_ids(rows, set()), {"2"})
        for key in ("session", "game", "cluster"):
            same = [dict(r) for r in rows]
            same[0][key], same[4][key] = "set-a", " SET-A "
            self.assertFalse(eligible_ids(same, set()))
        rows[0]["cluster"] = rows[1]["cluster"] = "duplicates"
        self.assertFalse(eligible_ids(rows, set()))

    def test_calibration_rejects_singletons_and_ambiguous_names(self):
        import numpy as np
        from identity_supplement import calibrate
        ids = ["?", "1", "2", "3"]
        scores = np.array([[0, 0, 10, 0], [0, 0, 10, 0], [0, 0, 6, 0],
                           [0, 12, 0, 0], [0, 0, 0, 10]], dtype=np.float32)
        expected = np.array(["2", "2", "?", "1", "3"])
        available = np.array([True, True, True, False, True])
        recordings = np.array([1, 2, 2, 2, 3, 1, 2])
        zones = np.array(list("fffffbb"))
        expected = np.append(expected, ["2", "2"])
        scores = np.vstack([scores, scores[:2]])
        available = np.append(available, [True, True])

        def fit():
            return calibrate(scores, ids, expected, available, {"2", "3"}, .95, recordings, zones)
        recordings[0] = 2
        self.assertEqual(fit(), ({}, 0))
        recordings[0] = 1
        zones[-1] = "f"
        self.assertEqual(fit(), ({}, 0))
        zones[-1] = "b"
        self.assertEqual(fit(), ({"2": .995}, 4))
        scores[2, 2] = 10
        self.assertEqual(fit(), ({}, 0))
        available[2] = False
        self.assertEqual(fit(), ({"2": .99}, 4))
        zones[1] = "?"
        with self.assertRaisesRegex(ValueError, "Mismatched"):
            fit()
        zones[1] = "f"
        scores[1, 0] = float("nan")
        with self.assertRaises(ValueError):
            fit()

    def test_agreement_requires_both_votes_at_the_selected_gate(self):
        import torch
        from identity_supplement import Agreement, SupplementalClassifier

        class Slice(torch.nn.Module):
            def __init__(self, start):
                super().__init__()
                self.start = start

            def forward(self, x):
                return x[:, self.start:self.start+3]

        pair = Agreement(Slice(3), Slice(6))
        net = SupplementalClassifier(Slice(0), pair, ["?", "2", "4"], ["?", "1", "3"],
                                     .95, {"1": .99, "3": .99})
        x = torch.tensor([[0., 0, 12, 0, 12, 0, 0, 12, 0],
                          [12., 0, 0, 0, 12, 0, 0, 0, 12],
                          [12., 0, 0, 0, 12, 0, 0, 4, 0],
                          [12., 0, 0, 0, 4, 0, 0, 12, 0],
                          [0., 0, 0, 0, 0, 8, 0, 0, 12],
                          [0., 0, 0, 0, 12, 0, 0, 8, 0]])
        confidence, y = torch.softmax(net(x), 1).max(1)
        self.assertEqual([net.ids[i] if p >= .95 else "?" for i, p in zip(y, confidence)],
                         ["4", "?", "?", "?", "3", "1"])
        torch.testing.assert_close(confidence[-2:], torch.softmax(x[-2:, 3:6], 1)[0, 2].expand(2))
        # Both votes round to 100% in float32. Preserve the weaker branch's
        # other class scores, regardless of input order.
        strong = torch.tensor([[0., 34., -2.]])
        weak = torch.tensor([[3., 28., -4.]])
        self.assertEqual(torch.softmax(strong, 1)[0, 1], torch.softmax(weak, 1)[0, 1])
        for left, right in [(strong, weak), (weak, strong)]:
            torch.testing.assert_close(pair(torch.cat([strong, left, right], 1)), weak)

    @unittest.skipUnless(importlib.util.find_spec("safetensors") and importlib.util.find_spec("onnx"),
                         "Optional classifier export dependencies not installed")
    def test_agreement_binds_each_parent_to_the_same_records_and_rebuilds_the_graph(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from types import SimpleNamespace
        import torch
        from classifiers import editable_model, export, sha
        from identity_supplement import Agreement, SupplementalClassifier, load_agreement
        from train_identity import build, read, write
        from safetensors.torch import save

        torch.set_num_threads(1)
        roster = ["1", "2", "3", "4", "5"]
        ids, old = ["?"] + roster, ["?", "2", "4"]
        plan = SimpleNamespace(roster=roster, ids=ids, digest="primary", threshold=.95)
        spec = {"format": 1, "set": 7, "roster": [[k, "hero " + k] for k in roster],
                "threshold": .95, "ids": ["1", "2", "4"]}
        library = {"set": 7, "heroes": [dict(id=k, name=n) for k, n in spec["roster"]]}

        def candidate(extra):
            return SupplementalClassifier(build(3), extra, old, ids, .95, {"1": .99}, roster).eval()

        def record(path, model):
            graph = export("identity", model)
            weights = save(model.state_dict())
            (path / "identity.onnx").write_bytes(graph)
            (path / "identity.safetensors").write_bytes(weights)
            write(path / "identity.json", dict(spec, sha256=sha(graph)))
            write(path / "metrics.json", dict(validation_only=True, records_sha256="same",
                  supplement={"primary_sha256": plan.digest}, model_sha256=sha(graph),
                  editable_sha256=sha(weights), recipe="classic", seed=1, epochs=2, best_epoch=1,
                  balance_zones=False, synthetic_fraction=0))

        with TemporaryDirectory() as tmp:
            a, b = Path(tmp) / "a", Path(tmp) / "b"
            a.mkdir()
            b.mkdir()
            left = candidate(build(6))
            record(a, left)
            record(b, candidate(build(6, True)))
            pair, parents = load_agreement([a, b], library, "same", plan)
            self.assertIsInstance(pair, Agreement)
            self.assertEqual(len(parents), 2)
            combined = candidate(pair)
            editable_model("identity", combined.state_dict(), spec, export("identity", combined))
            for paths, digest in (([a, a], "same"), ([a, b], "other")):
                with self.assertRaises(ValueError):
                    load_agreement(paths, library, digest, plan)
            meta = read(b / "metrics.json")
            write(b / "metrics.json", dict(meta, validation_only=False))
            with self.assertRaises(ValueError):
                load_agreement([a, b], library, "same", plan)
            record(b, combined)
            with self.assertRaisesRegex(ValueError, "single supplemental"):
                load_agreement([a, b], library, "same", plan)
            record(b, candidate(left.extra))
            with self.assertRaisesRegex(ValueError, "Duplicate"):
                load_agreement([a, b], library, "same", plan)

    def test_jittered_positions_can_only_remove_or_tighten_a_gate(self):
        import numpy as np
        from identity_supplement import calibrate
        ids = ["?", "1", "2"]
        scores = np.tile([0., 0., 12.], (4, 1))
        expected = np.array(["2"] * 4)
        recordings = np.array(["a", "b", "a", "b"])
        zones = np.array(list("ffbb"))
        stress = np.zeros((2, len(ids)), dtype=np.float32)

        def fit():
            return calibrate(scores, ids, expected, np.ones(4, bool), {"2"}, .95,
                             recordings, zones, stress)

        self.assertEqual(fit(), ({"2": .99}, 4))
        stress[1, 2] = .996
        self.assertEqual(fit(), ({"2": .998}, 4))
        stress[0, 2] = .991
        self.assertEqual(fit(), ({}, 0))
        stress[0, 2] = 0
        stress[1, 2] = .99999
        self.assertEqual(fit(), ({}, 0))
        stress[1, 2] = 0
        recordings[3] = "a"
        self.assertEqual(fit(), ({}, 0))
        for bad in (np.nan, -1., 1.5):
            stress[0, 1] = bad
            with self.assertRaisesRegex(ValueError, "stability"):
                fit()

    def test_stability_uses_distinct_positions_and_rechecks_export(self):
        import numpy as np
        import torch
        from identity_stability import check_export, conflicts, measure, transform
        ids = ["?", "1", "2"]
        expected = np.array(["1", "2", "?"])
        batch = np.zeros((3, 3, 48, 40), np.float32)
        batch[:, 0, 20, 20] = 1.
        shifted = transform(torch.from_numpy(batch), (1, 0, 1., 1.))
        self.assertAlmostEqual(shifted[0, 0, 20, 19].item(), 1., places=4)
        self.assertEqual(batch[0, 0, 20, 20], 1.)

        def predict(x):
            return np.eye(3)[[2 if x[0, 0, 20, 19] > .9 else 1, 2, 1]] * 12.

        risk = measure(batch, ids, expected, predict)
        self.assertGreater(risk[0, 2], .99)
        self.assertGreater(risk[1, 1], .99)
        self.assertEqual(risk[0, 1], 0.)
        self.assertEqual(risk[1, 2], 0.)
        with self.assertRaisesRegex(ValueError, "conflicting"):
            check_export(batch, ids, expected, predict, {"2": .995}, .95)
        # Primary output and rejected crops do not qualify as extra hits.
        def primary(x):
            return np.eye(3)[[1, 1, 0]] * 12.
        self.assertEqual(check_export(batch, ids, expected, primary, {"2": .99}, .95), 12)
        with self.assertRaisesRegex(ValueError, "stability"):
            measure(batch[:1], ids, expected, predict)
        with self.assertRaisesRegex(ValueError, "stability"):
            conflicts(np.zeros((2, 3)), ids, expected)
        with self.assertRaises(ValueError):
            conflicts(np.full((3, 3), np.nan), ids, expected)

    def test_primary_name_always_wins_and_disabled_classes_stay_unknown(self):
        import torch
        from identity_supplement import SupplementalClassifier
        class First(torch.nn.Module):
            def forward(self, x):
                return x[:, :3]
        class Second(torch.nn.Module):
            def forward(self, x):
                return x[:, 3:]
        net = SupplementalClassifier(First(), Second(), ["?", "2", "4"],
                                     ["?", "1", "2", "3"], .95, {"1": .995})
        self.assertEqual(net.ids, ["?", "1", "2", "4"])
        x = torch.tensor([[0, 20, 0, 0, 12, 0, 0],
                          [0, 0, 20, 0, 12, 0, 0],
                          [8, 0, 0, 0, 12, 0, 0],
                          [0, 0, 0, 0, 12, 0, 0],
                          [0, 0, 0, 0, 5, 0, 0],
                          [0, 0, 0, 0, 0, 0, 18],
                          [0, 0, 0, 0, 0, 18, 0]], dtype=torch.float32)
        p = torch.softmax(net(x), dim=1)
        result = [net.ids[a] if b >= .95 else "?" for a, b in zip(p.argmax(1), p.max(1).values)]
        self.assertEqual(result, ["2", "4", "1", "1", "?", "?", "?"])
        torch.testing.assert_close(p[2, 1], torch.softmax(x[2, 3:], dim=0)[1])
        for bad in ({}, {"2": .999}, {"1": .8}, {"1": 1.0}, {"5": .999}):
            with self.assertRaises(ValueError):
                SupplementalClassifier(First(), Second(), ["?", "2"], ["?", "1", "2"], .95, bad)

    @unittest.skipUnless(importlib.util.find_spec("safetensors") and importlib.util.find_spec("onnx"),
                         "Optional classifier export dependencies not installed")
    def test_editable_cnn_restores_rejected_classes_and_reproduces_graph(self):
        import torch
        from classifiers import editable_model, export, restore
        from identity_supplement import SupplementalClassifier
        from safetensors.torch import load, save
        from train_identity import build
        roster = ["1", "2", "3", "4", "5", "6"]
        spec = {"roster": [[k, "hero " + k] for k in roster], "threshold": .95,
                "ids": ["1", "2", "4", "6"]}
        torch.set_num_threads(1)
        for wide in (True, False):
            net = SupplementalClassifier(build(3), build(5, wide), ["?", "2", "4"],
                                         ["?", "1", "2", "3", "6"], .95,
                                         {"1": .99, "6": .999}, roster).eval()
            graph = export("identity", net)
            editable, checked = editable_model("identity", net.state_dict(), spec, graph)
            self.assertEqual(checked.ids, net.ids)
            torch.testing.assert_close(checked.roster_ix, torch.tensor([0, 1, 2, 5]))
            for key, i, replacement in (("roster_ix", 0, -1), ("roster_ix", 3, 4),
                                        ("extra_ix", 0, 3), ("base_mask", 0, False),
                                        ("base_ix", 2, 0), ("gates", 1, .98),
                                        ("gates", 3, .99), ("discard", 1, 1)):
                bad = load(editable)
                bad[key][i] = replacement
                with self.subTest(key=key, index=i), self.assertRaises(ValueError):
                    restore("identity", save(bad), spec)

    def test_withdrawn_winner_is_pooled_never_promoted_and_can_be_relearned(self):
        import torch
        from identity_supplement import PrimaryProjection, withheld_labels, SupplementalClassifier
        original = ["?", "1", "2", "3"]
        roster = ["1", "2", "3"]
        rules = {"11": {"withdrawnIdentityLabels": {"digest": [{"id": "2", "name": "乙"}]}}}
        spec = dict(set=11, ids=roster, roster=[["1", "甲"], ["2", "乙"], ["3", "丙"]], sha256="digest")
        self.assertEqual(withheld_labels(spec, rules), {"2"})
        for changed in (dict(set=9), dict(sha256="updated"), dict(roster=[["2", "另一个名字"]])):
            self.assertFalse(withheld_labels(dict(spec, **changed), rules))
        active = ["?", "1", "3"]
        net = PrimaryProjection(torch.nn.Identity(), original, active, roster)
        x = torch.tensor([[0., 7., 14., -9.], [0., 0., 2., 10.], [0., 1., -3., 2.]])
        y = torch.softmax(net(x), 1)
        p = torch.softmax(x, 1)
        torch.testing.assert_close(y[:, 0], p[:, 0] + p[:, 2])
        torch.testing.assert_close(y[:, 1:], p[:, [1, 3]])
        self.assertEqual(y.argmax(1).tolist(), [0, 2, 2])
        extra = SupplementalClassifier(net, torch.nn.Identity(), active, original, .95, {"2": .995}, roster)
        self.assertEqual(extra.ids, original)
        # A new classifier must independently reach its own calibrated gate.
        self.assertEqual(extra(x).argmax(1).tolist(), [2, 3, 3])
        with self.assertRaisesRegex(ValueError, "Invalid primary"):
            PrimaryProjection(torch.nn.Identity(), original, ["?", "3", "1"], roster)

    @unittest.skipUnless(importlib.util.find_spec("safetensors") and importlib.util.find_spec("onnx"),
                         "Optional classifier export dependencies not installed")
    def test_withdrawn_projection_is_checked_during_editable_restore(self):
        from classifiers import editable_model, export, restore
        from identity_supplement import PrimaryProjection, SupplementalClassifier
        from safetensors.torch import load, save
        from train_identity import build
        import torch
        torch.set_num_threads(1)
        roster = ["1", "2", "3", "4", "5"]
        active = ["?", "1", "4"]
        base = PrimaryProjection(build(4), ["?", "1", "2", "4"], active, roster)
        net = SupplementalClassifier(base, build(6), active, ["?"]+roster, .95, {"2": .995}, roster).eval()
        spec = {"roster": [[k, "hero " + k] for k in roster], "threshold": .95, "ids": net.ids[1:]}
        graph = export("identity", net)
        editable, _ = editable_model("identity", net.state_dict(), spec, graph)
        self.assertEqual(export("identity", restore("identity", editable, spec)), graph)
        for key in ("base.keep", "base.pool", "base.original_ix"):
            changed = load(editable)
            changed[key][0] = 99
            with self.assertRaises(ValueError):
                restore("identity", save(changed), spec)

    def test_export_is_checked_against_every_previous_decision(self):
        from identity_supplement import SupplementPlan
        import numpy as np
        plan = SupplementPlan.__new__(SupplementPlan)
        plan.withdrawn = set()
        plan.threshold, plan.digest = .95, "frozen"
        plan.old = np.array(["1", "?", "?", "?", "?", "?", "?"])
        plan.expected = np.array(["1", "2", "?", "2", "2", "2", "2"])
        plan.hits, plan.gates = 4, {"2": .995}
        plan.accepted = np.array([False, True, False, True, True, True, False])
        plan.recordings = np.array(["a", "a", "b", "a", "a", "b", "a"])
        plan.zones = np.array(list("ffffbbf"))
        logits = np.eye(3)[[1, 2, 0, 2, 2, 2, 0]] * 11.
        ids = ["?", "1", "2"]
        with self.assertRaisesRegex(ValueError, "independent"):
            plan.audit(logits, ids)
        plan.recordings[3] = "b"
        report = plan.audit(logits, ids)
        self.assertEqual(report["validation_added"], 4)
        self.assertEqual(report["validation_recordings_by_id"], {"2": 2})
        self.assertEqual(report["validation_recordings_by_zone"], {"2": {"field": 2, "bench": 2}})
        # Same class, hit count and independent recordings, different position.
        moved = logits.copy()
        moved[[1, 6]] = moved[[6, 1]]
        with self.assertRaisesRegex(ValueError, "supplemental"):
            plan.audit(moved, ids)
        for idx in (0, 1, 2):
            changed = logits.copy()
            changed[idx] = [0, 11, 0] if idx else [0, 0, 11]
            with self.assertRaises(ValueError):
                plan.audit(changed, ids)


if __name__ == "__main__":
    unittest.main()
