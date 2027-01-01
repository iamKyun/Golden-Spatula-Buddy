"""Audit an existing identity sidecar against grouped board crops on CPU.

Reports contain counts, season IDs and record ordinals only. A rejection on a
known but uncovered champion is still a miss. No changes to the runtime model.
"""
import argparse
from collections import Counter
import json
from pathlib import Path

from classifiers import check_labels, decode, sha


def checked_spec(model, library):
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
    train = Counter(r["label"] for r in rows if r["split"] == "train")
    test = [(i, r) for i, r in enumerate(rows) if r["split"] == "test"]
    if not test or len(test) != len(predictions):
        raise ValueError("Missing or incomplete held-out predictions")
    cases, review = [], []
    for (i, row), pred in zip(test, predictions):
        label = row["label"]
        if (label != "?" and label not in roster) or (pred != "?" and pred not in spec["ids"]):
            raise ValueError("Unexpected season ID or output")
        cases.append((row.get("view", "unknown"), row["zone"], label, pred))
        if label != pred:
            review.append({"index": i, "expected": label, "predicted": pred})

    def subset(view=None, zone=None):
        return counts([(label, pred) for v, z, label, pred in cases
                       if (view is None or v == view) and (zone is None or z == zone)])

    by_id = {}
    for key in roster:
        actual = [p for _, _, y, p in cases if y == key]
        by_id[key] = {"covered": key in spec["ids"], "train": train[key],
                      "test": len(actual), "correct": actual.count(key) if actual else None,
                      "miss": actual.count("?"), "false_name": sum(y != key and p == key for _, _, y, p in cases)}
    return {"set": spec["set"], "model_sha256": spec["sha256"], "threshold": spec["threshold"],
            "classes": len(spec["ids"]), "roster": len(roster),
            "tested_classes": sum(by_id[k]["test"] > 0 for k in spec["ids"]),
            "test_sources": len({r["source"] for _, r in test}),
            "all": subset(), "field": subset(zone="f"), "bench": subset(zone="b"),
            "by_view": {view: {zone: subset(view, zone) for zone in ("f", "b")}
                        for view in ("own", "opponent", "unknown")},
            "by_id": by_id, "review": review}


def compare(current, baseline):
    # This gate only nominates a candidate for event replay. No deployment.
    for field in ("set", "records_sha256", "crops_sha256", "roster_sha256"):
        if not current.get(field) or current[field] != baseline.get(field):
            raise ValueError("Compare only the same held-out split, images and roster")
    better = False
    for group in ("field", "bench"):
        now, prev = current[group], baseline[group]
        if (now["known"], now["negative"]) != (prev["known"], prev["negative"]):
            raise ValueError("Different evaluation counts")
        diff = now["correct"] - prev["correct"]
        wrong = now["wrong_id"] + now["false_name"] - prev["wrong_id"] - prev["false_name"]
        if not now["known"] or not now["negative"] or not now["correct"] or diff < 0 or wrong > 0:
            return False
        better |= diff > 0 or wrong < 0
    return better


def main():
    parser = argparse.ArgumentParser()
    for arg in ("model", "library", "records", "out"):
        parser.add_argument("--" + arg, required=True, type=Path)
    parser.add_argument("--baseline", type=Path)
    args = parser.parse_args()
    from train_identity import dataset, downsample_filter, read, session, write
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
    ids = ["?"] + spec["ids"]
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
    report.update(records_sha256=sha(args.records.read_bytes()), crops_sha256=sha(x.tobytes()),
                  roster_sha256=sha(json.dumps(spec["roster"], ensure_ascii=False).encode()))
    if args.baseline:
        report["improved_for_replay"] = compare(report, read(args.baseline))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    write(args.out, report)
    print(json.dumps({k: v for k, v in report.items() if k not in ("by_id", "review", "by_view")}))


if __name__ == "__main__":
    main()
