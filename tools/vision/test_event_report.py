"""Only constructed, anonymous events. The JS integration is also synthetic."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

import event_report as report


OLD, NEW = "1.3.5", "1.4.0-local"


def example(index, kind, accept, before=(), after=(), **kwargs):
    return dict({"game": 1, "id": index, "kind": kind, "origin": "synthetic", "accept": accept,
                 "at": 100, "until": 500, "observed": {OLD: list(before), NEW: list(after)}}, **kwargs)


def document(*rows):
    return dict(schema=1, builds=[OLD, NEW], events=list(rows))


def grouped(*rows):
    return {g["kind"]: g["versions"][NEW] for g in report.score(document(*rows))["groups"]}


class Events(unittest.TestCase):
    def test_merged_rows_partial_marks_missed_shops_and_latency(self):
        rows = [example(1, "shop", ["mark:35"], after=[[110, "mark:3"], [170, "mark:35"]]),
                example(1, "shop", ["mark:35"], after=[[170, "mark:35"], [180, "mark:35"]]),
                example(2, "shop", ["mark:5"], after=[[180, "mark:4"], [240, "mark:5"]]),
                example(3, "shop", ["mark:2"], after=[[500, "mark:2"]]),
                example(4, "shop", ["mark:1"], until=260),
                example(5, "shop", None, after=[[115, "mark:2"]])]
        summary = report.score(document(*rows))
        self.assertEqual((summary["unique_events"], summary["duplicates"]), (5, 1))
        stats = summary["groups"][0]
        current = stats["versions"][NEW]
        self.assertEqual((current["excluded"], current["required"], current["correct"]), (1, 4, 2))
        self.assertEqual((current["missed"], current["late"], current["wrong_slot"]), (1, 1, 1))
        self.assertEqual((current["recovered"], current["new_harm"], current["clean"]), (1, 1, 1))
        self.assertEqual((current["clean_rate"], current["timely_rate"]), (0.25, 0.5))
        self.assertEqual(current["latency_ms"], {"n": 3, "p50": 140, "p95": 400})
        self.assertEqual(current["remaining_ms"], {"n": 2, "p50": 260, "p95": 330})
        self.assertEqual(stats["duration_ms"]["under_250"][NEW]["missed"], 1)
        self.assertEqual(stats["duration_ms"]["250_499"][OLD]["missed"], 3)

    def test_purchase_merge_swap_and_withdrawal(self):
        stats = grouped(
            example(1, "buy", ["buy:4558:3"], after=[[130, "buy:4558:3"], [130, "buy:4558:3"]]),
            example(2, "merge", ["merge:4558:2"], after=[[131, "buy:4558:3"]]),
            example(3, "swap", [], after=[[179, "merge:4558:2"]]),
            example(4, "swap", []),
            example(5, "clear", ["withdraw"], after=[[240, "withdraw"]]),
            example(6, "switch", ["withdraw"], after=[[90, "withdraw"], [290, "withdraw"]]),
            example(7, "merge", ["merge:4558:2"], after=[[180, "merge:4558:2"], [230, "merge:4558:2"]]))
        self.assertEqual(stats["buy"]["repeated_confirmation"], 0)
        self.assertEqual(stats["buy"]["correct"], 1)
        self.assertEqual(stats["merge"]["repeated_confirmation"], 1)
        self.assertEqual(stats["merge"]["false_confirmation"], 1)
        self.assertEqual(stats["merge"]["missed"], 1)
        self.assertEqual(stats["swap"]["false_confirmation"], 1)
        self.assertEqual(stats["swap"]["quiet"], 1)
        self.assertIsNone(stats["swap"]["timely_rate"])
        self.assertEqual(stats["clear"]["latency_ms"]["p95"], 140)
        self.assertEqual(stats["switch"]["latency_ms"]["p50"], 190)
        self.assertEqual(stats["switch"]["premature"], 1)

    def test_new_harms_and_quiet_opportunities(self):
        stats = grouped(
            example(1, "plan", ["level:9:5557", "hold"], [[180, "hold"]], [[150, "roll:4569:3:40"]]),
            example(2, "plan", ["buy:4558:3"], [], [[210, "buy:4558:3"]]),
            example(3, "plan", [], after=[[130, "stop"]]),
            example(4, "plan", None, after=[[115, "stop"]]),
            example(5, "plan", ["hold"], after=[[810, "hold"]]),
            example(6, "plan", ["stop"], after=[[115, "request:1"], [133, "request:1"]]))["plan"]
        self.assertEqual((stats["correct"], stats["required"], stats["late"]), (1, 4, 1))
        self.assertEqual((stats["new_misleading"], stats["disturbance"], stats["new_harm"]), (1, 1, 2))
        self.assertEqual((stats["lost"], stats["recovered"], stats["requests"]), (1, 1, 1))
        self.assertEqual(stats["wrong_roll"], 1)

    def test_same_observation_cannot_credit_two_opportunities(self):
        def shop(index, **kwargs):
            return example(index, "shop", ["mark:3"], after=[[138, "mark:3"]], **kwargs)

        with self.assertRaisesRegex(ValueError, "already assigned"):
            report.score(document(shop(1), shop(2, at=110)))
        result = report.score(document(shop(1), shop(2, game=2), shop(3, mode="timeout"), shop(4, origin="public")))
        self.assertEqual(result["unique_events"], 4)
        self.assertEqual(grouped(example(1, "plan", []))["plan"]["clean_rate"], None)

    def test_source_modes_and_builds_never_pool(self):
        rows = [example(i, "shop", ["mark:2"], origin=origin, mode=mode)
                for i, origin in enumerate(report.ORIGINS) for mode in report.MODES]
        groups = report.score(document(*rows))["groups"]
        self.assertEqual(len(groups), len(rows))
        for result in groups:
            self.assertEqual(set(result["versions"]), {NEW, OLD})
            self.assertEqual(result["versions"][NEW]["required"], 1)

    def test_refuse_sensitive_fields_incomplete_pairs_and_conflicting_annotations(self):
        first = example(1, "shop", ["mark:3"])
        for change in ({"name": "player"}, {"screenshot": "x.png"}, {"id": "player"},
                       {"game": True}, {"mode": "any"}, {"until": 100}, {"accept": ["mark:33"]},
                       {"accept": ["mark:6"]}, {"accept": ["buy:4558"]}, {"observed": {OLD: []}},
                       {"observed": {OLD: [], NEW: [[130, "any free text"]]}},
                       {"at": None, "until": None}, {"origin": "private"}):
            with self.assertRaises(ValueError):
                report.score(document({**first, **change}))
        for change in ({"accept": ["mark:2"]}, {"origin": "native"}, {"at": 99}):
            with self.assertRaises(ValueError):
                report.score(document(first, {**first, **change}))
        with self.assertRaises(ValueError):
            report.unique_fields([("schema", 1), ("schema", 1)])

    def test_cli_stdin(self):
        doc = document(example(1, "clear", ["withdraw"], after=[[120, "withdraw"]]))
        script = Path(report.__file__)
        result = subprocess.run([sys.executable, "-B", str(script), "--records", "-"],
                                input=json.dumps(doc), capture_output=True, text=True, check=True)
        self.assertEqual(json.loads(result.stdout), report.score(doc))

    @unittest.skipUnless(shutil.which("node"), "Node needed for bundled JS examples")
    def test_js_cases_have_no_fake_deadlines(self):
        result = report.score(report.rounds())
        self.assertEqual(result["unique_events"], 3)
        stats = result["groups"][0]["versions"][result["baseline"]]
        self.assertEqual(stats["clean"], 3)
        self.assertEqual(stats["latency_ms"], {"n": 0, "p50": None, "p95": None})


if __name__ == "__main__":
    unittest.main()
