"""Audit an existing identity sidecar against grouped board crops on CPU.

Reports contain counts, season IDs and record ordinals only. A rejection on a
known but uncovered champion is still a miss. No changes to the runtime model.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

from classifiers import IDENTITY_SPEC_BYTES, check_identity_size, check_labels, decode, sha

VIEWS = ("own", "opponent", "unknown")
ZONES = ("f", "b")


def recording_groups(rows):
    """Join split recordings linked by a session, shared game or near-duplicate group."""
    parent, first = {}, {}

    def root(key):
        while parent[key] != key:
            parent[key] = parent[parent[key]]
            key = parent[key]
        return key

    for row in rows:
        if row.get("synthetic"):
            continue
        source = row["source"].strip().casefold()
        if not source:
            raise ValueError("Missing recording ID")
        parent.setdefault(source, source)
        for field in ("session", "game", "cluster"):
            if field in row:
                token = row[field].strip().casefold()
                if not token:
                    raise ValueError("Missing recording group")
                other = first.setdefault((field, token), source)
                parent[root(source)] = root(other)
    return {key: root(key) for key in parent}


def checked_spec(model, library):
    check_identity_size(model / "identity.json", IDENTITY_SPEC_BYTES)
    check_identity_size(model / "identity.onnx")
    spec = decode((model / "identity.json").read_bytes())
    roster = sorted([[str(h["id"]), h["name"]] for h in library["heroes"]])
    check_labels(roster)
    ids = spec["ids"]
    if (type(spec["format"]) is not int or spec["format"] != 1
            or type(spec["set"]) is not int or spec["set"] != library["set"]
            or spec["roster"] != roster or not isinstance(ids, list)
            or not all(isinstance(k, str) for k in ids) or ids != sorted(set(ids))
            or len(ids) < 2 or not set(ids) <= set(dict(roster))
            or not isinstance(spec["threshold"], (float, int))
            or not .95 <= spec["threshold"] < 1
            or spec["sha256"] != sha((model / "identity.onnx").read_bytes())):
        raise ValueError("Check identity model digest, season, classes and threshold")
    return spec


def withheld_labels(spec, rules=None):
    """Apply the same graph-specific, season-scoped exclusions as the desktop."""
    if rules is None:
        from register import source_path
        rules = decode(source_path("season-rules.json").read_bytes())
    exclusions = rules.get(str(spec["set"]), {}).get("withdrawnIdentityLabels", {})
    labels = dict(spec["roster"])
    return {record["id"] for record in exclusions.get(spec["sha256"], [])
            if record["id"] in spec["ids"] and labels.get(record["id"]) == record["name"]}


def active_spec(spec, rules=None):
    """Keep the original logit order for decoding. Coverage uses only enabled labels."""
    withdrawn = withheld_labels(spec, rules)
    columns = ["?"] + ["?" if key in withdrawn else key for key in spec["ids"]]
    return dict(spec, ids=[key for key in spec["ids"] if key not in withdrawn],
                withdrawn_ids=sorted(withdrawn)), columns


def counts(pairs):
    known = sum(label != "?" for label, _ in pairs)
    correct = sum(pred == label != "?" for label, pred in pairs)
    wrong = sum(pred != "?" and label != "?" and label != pred for label, pred in pairs)
    false_name = sum(label == "?" and pred != "?" for label, pred in pairs)
    named = correct + wrong + false_name
    negative = len(pairs) - known
    return {"known": known, "correct": correct, "miss": known - correct - wrong,
            "wrong_id": wrong, "negative": negative, "false_name": false_name,
            "precision": [correct, named], "recall": [correct, known],
            "false_positive_rate": [false_name, negative]}


def summarize(spec, rows, predictions):
    roster = dict(spec["roster"])
    if any(r.get("synthetic") and r["split"] != "train" for r in rows):
        raise ValueError("Synthetic views cannot be used for validation or held-out scoring")
    train = Counter(r["label"] for r in rows if r["split"] == "train" and not r.get("synthetic"))
    simulated = Counter(r["label"] for r in rows if r.get("synthetic"))
    test = [(i, r) for i, r in enumerate(rows) if r["split"] == "test"]
    if not test or len(test) != len(predictions):
        raise ValueError("Missing or incomplete held-out predictions")
    cases, review = [], []
    for (i, row), pred in zip(test, predictions):
        label = row["label"]
        if (label != "?" and label not in roster) or (pred != "?" and pred not in spec["ids"]):
            raise ValueError("Unexpected season ID or output")
        view = row.get("view", "unknown")
        if view not in VIEWS or row["zone"] not in ZONES:
            raise ValueError("Invalid view or zone")
        cases.append((view, row["zone"], label, pred))
        if label != pred:
            review.append({"index": i, "expected": label, "predicted": pred})

    def subset(view=None, zone=None):
        pairs = [(label, pred) for v, z, label, pred in cases
                 if (view is None or v == view) and (zone is None or z == zone)]
        result = counts(pairs)
        result["uncovered"] = sum(y != "?" and y not in spec["ids"] for y, _ in pairs)
        result["status"] = "measured" if result["known"] and result["negative"] else "unverified"
        return result

    groups = recording_groups(r for _, r in test)
    by_id = {}
    for key in roster:
        actual = [p for _, _, y, p in cases if y == key]
        zones = {}
        for zone in ZONES:
            part = [r for _, r in test if r["label"] == key and r["zone"] == zone]
            zones[zone] = {
                "status": "measured" if part else "unverified",
                "samples": len(part),
                "recordings": len({groups[r["source"].strip().casefold()] for r in part}),
                "games": len({r["game"].strip().casefold() for r in part})
                if part and all(r.get("game") for r in part) else None,
            }
        by_id[key] = {"covered": key in spec["ids"], "train": train[key], "synthetic": simulated[key],
                      "status": "measured" if actual else "unverified", "zones": zones,
                      "test": len(actual), "correct": actual.count(key) if actual else None,
                      "miss": actual.count("?"), "wrong_id": sum(p not in ("?", key) for p in actual),
                      "false_name": sum(y == "?" and p == key for _, _, y, p in cases),
                      "confused_for": sum(y not in ("?", key) and p == key for _, _, y, p in cases)}
    return {"set": spec["set"], "model_sha256": spec["sha256"], "threshold": spec["threshold"],
            "classes": len(spec["ids"]), "roster": len(roster),
            "withdrawn_ids": spec.get("withdrawn_ids", []),
            "experiment_only": True,
            "tested_classes": sum(by_id[k]["test"] > 0 for k in spec["ids"]),
            "test_sources": len(set(groups.values())),
            "all": subset(), "field": subset(zone="f"), "bench": subset(zone="b"),
            "by_view": {view: {zone: subset(view, zone) for zone in ZONES} for view in VIEWS},
            "by_id": by_id, "review": review}


def paired_changes(current, baseline, rows):
    """Match the exact test positions. Net accuracy can hide a lost correct name."""
    test = {i: row for i, row in enumerate(rows) if row["split"] == "test"}
    if not test:
        raise ValueError("No matching held-out records")

    def predictions(report):
        # Older reports store only errors, indexed in the original records file.
        output = {i: row["label"] for i, row in test.items()}
        seen = set()
        for case in report["review"]:
            i = case["index"]
            if (type(i) is not int or i not in test or i in seen
                    or case["expected"] != test[i]["label"]
                    or case["predicted"] == case["expected"]
                    or case["predicted"] != "?" and case["predicted"] not in report["by_id"]):
                raise ValueError("Invalid position in review")
            seen.add(i)
            output[i] = case["predicted"]
        for zone, group in zip(ZONES, ("field", "bench")):
            measured = counts([(row["label"], output[i]) for i, row in test.items() if row["zone"] == zone])
            if any(report[group].get(k) != v for k, v in measured.items()):
                raise ValueError("Incomplete review or different evaluation records")
        return output

    old, new = predictions(baseline), predictions(current)
    groups = {zone: dict(gained=0, lost=0, new_wrong=0, new_unverified=0,
                         removed_wrong=0, removed_unverified=0) for zone in ZONES}
    changed = []
    for i, row in test.items():
        a, b, label = old[i], new[i], row["label"]
        if a == b:
            continue
        zone = row["zone"]
        group = groups[zone]
        if label == "?":
            group["new_unverified"] += int(b != "?")
            group["removed_unverified"] += int(a != "?")
        else:
            group["gained"] += int(b == label)
            group["lost"] += int(a == label)
            group["new_wrong"] += int(b not in ("?", label))
            group["removed_wrong"] += int(a not in ("?", label))
        changed.append(dict(index=i, zone=zone, expected=label, before=a, after=b))
    return dict(field=groups["f"], bench=groups["b"], changes=changed,
                no_new_errors=all(not (v["lost"] or v["new_wrong"] or v["new_unverified"])
                                  for v in groups.values()))


def compare(current, baseline):
    # This gate only nominates a candidate for event replay. No deployment.
    for field in ("set", "records_sha256", "crops_sha256", "roster_sha256"):
        if not current.get(field) or current[field] != baseline.get(field):
            raise ValueError("Compare only the same held-out split, images and roster")
    def changes(now, prev):
        if (now["known"], now["negative"]) != (prev["known"], prev["negative"]):
            raise ValueError("Different evaluation counts")
        # A wrong champion and a false acceptance are different failures.
        return (now["correct"] - prev["correct"], prev["wrong_id"] - now["wrong_id"],
                prev["false_name"] - now["false_name"])

    better = False
    for zone, group in zip(ZONES, ("field", "bench")):
        now = current[group]
        delta = changes(now, baseline[group])
        if not now["known"] or not now["negative"] or not now["correct"] or min(delta) < 0:
            return False
        better |= max(delta) > 0
        # Do not let a gain in unidentified recordings hide a regression on
        # an explicitly observed board. Empty strata are not evidence.
        for view in VIEWS:
            try:
                delta = changes(current["by_view"][view][zone], baseline["by_view"][view][zone])
            except KeyError as error:
                raise ValueError("Missing view or zone in comparison report") from error
            if min(delta) < 0:
                return False
    return better


def main():
    parser = argparse.ArgumentParser()
    for arg in ("model", "library", "records", "out"):
        parser.add_argument("--" + arg, required=True, type=Path)
    parser.add_argument("--baseline", type=Path)
    args = parser.parse_args()
    protected = [args.records, args.library, args.model / "identity.json", args.model / "identity.onnx"]
    if args.baseline:
        protected.append(args.baseline)
    if args.out.resolve() in {path.resolve() for path in protected}:
        parser.error("Use a separate output file")
    from train_identity import dataset, downsample_filter, read, session, split_summary, write
    import cv2
    import numpy as np
    cv2.setNumThreads(1)
    spec = checked_spec(args.model, read(args.library))
    # Validate the entire split, but run inference only on the held-out frames.
    rows, x, _ = dataset(args.records, ["?"] + list(dict(spec["roster"])))
    test = [i for i, r in enumerate(rows) if r["split"] == "test"]
    if not test:
        raise ValueError("No held-out data")
    x = downsample_filter(x[test])
    model = session(args.model / "identity.onnx")
    spec, ids = active_spec(spec)
    predictions = []
    for i in range(0, len(x), 32):
        batch = x[i:i+32]
        logits = model.run(None, {"rgb": batch})[0]
        if logits.shape != (len(batch), len(ids)) or not np.isfinite(logits).all():
            raise ValueError("Invalid classifier output")
        p = 1 / np.exp(logits - logits.max(axis=1, keepdims=True)).sum(axis=1)
        predictions.extend(ids[k] if prob >= spec["threshold"] else "?"
                           for k, prob in zip(logits.argmax(axis=1), p))
    report = summarize(spec, rows, predictions)
    report.update(splits=split_summary(rows), records_sha256=sha(args.records.read_bytes()), crops_sha256=sha(x.tobytes()),
                  roster_sha256=sha(json.dumps(spec["roster"], ensure_ascii=False).encode()))
    if args.baseline:
        baseline = read(args.baseline)
        improved = compare(report, baseline)
        report["paired"] = paired_changes(report, baseline, rows)
        report["improved_for_replay"] = improved and report["paired"]["no_new_errors"]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    write(args.out, report)
    print(json.dumps({k: v for k, v in report.items() if k not in ("by_id", "review", "by_view", "paired")}))


if __name__ == "__main__":
    main()
