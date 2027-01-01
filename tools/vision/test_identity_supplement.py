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

    def test_calibration_rejects_singletons_and_ambiguous_names(self):
        import numpy as np
        from identity_supplement import calibrate
        ids = ["?", "1", "2", "3"]
        scores = np.array([[0, 0, 10, 0], [0, 0, 10, 0], [0, 0, 6, 0],
                           [0, 12, 0, 0], [0, 0, 0, 10]], dtype=np.float32)
        expected = np.array(["2", "2", "?", "1", "3"])
        available = np.array([True, True, True, False, True])
        def fit():
            return calibrate(scores, ids, expected, available, {"2", "3"}, .95)
        self.assertEqual(fit(), ({"2": .995}, 2))
        scores[2, 2] = 10
        self.assertEqual(fit(), ({}, 0))
        available[2] = False
        self.assertEqual(fit(), ({"2": .99}, 2))
        scores[1, 0] = float("nan")
        with self.assertRaises(ValueError):
            fit()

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

    def test_export_is_checked_against_every_previous_decision(self):
        from identity_supplement import SupplementPlan
        import numpy as np
        plan = SupplementPlan.__new__(SupplementPlan)
        plan.threshold, plan.digest = .95, "frozen"
        plan.old, plan.expected = np.array(["1", "?", "?"]), np.array(["1", "2", "?"])
        plan.hits, plan.gates = 1, {"2": .995}
        logits = np.array([[0., 11., 0.], [0., 0., 11.], [0., 0., 0.]])
        ids = ["?", "1", "2"]
        self.assertEqual(plan.audit(logits, ids)["validation_added"], 1)
        for idx in (0, 1, 2):
            changed = logits.copy()
            changed[idx] = [0, 11, 0] if idx else [0, 0, 11]
            with self.assertRaises(ValueError):
                plan.audit(changed, ids)


if __name__ == "__main__":
    unittest.main()
