"""Offline scene experiment. A detection can only withdraw a stale suggestion.

Input is local JSON with schema=1, label_version and rows. Each row describes
an anonymized 128x64 RGB PNG, composed of four 64x32 tiles (return button,
phase indicator, replay control, edge highlights). Never accept a raw frame,
a player name, an automatic label as ground truth, or a request to resume play.
Run --check-only, train in a new directory, then run --evaluate independently.
"""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re
import time

import numpy as np
from PIL import Image
import frozen_run as run_files

SPLITS = ("train", "valid", "test")
HEADS = {
    "view": ("own", "opponent", "unknown"),
    "phase": ("prep", "combat", "unknown"),
    "mode": ("live", "replay", "unknown"),
    "visibility": ("clear", "transition", "covered"),
}
ORIGINS = ("native", "letterbox", "scaled", "synthetic")
REAL = ("native", "letterbox")
SIZE = (128, 64)
POLICY = "withdraw-only"
COLUMNS = {"source", "game", "cluster", "path", "ms", "width", "height",
           "reviewed", "baseline", "split", "origin", *HEADS}
VERSION = 1
MAX_GAP_MS = 500


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n",
                    encoding="utf-8")


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def code(value):
    return isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]{0,63}", value)


def crop(root, value):
    if not isinstance(value, str) or not value.lower().endswith(".png"):
        raise ValueError("Expected a relative PNG path")
    path = Path(value)
    if path.is_absolute() or path.drive or ".." in path.parts:
        raise ValueError("Crop path outside the records directory")
    image = (root / path).resolve()
    if not image.is_relative_to(root) or not image.is_file():
        raise ValueError("Missing or external crop")
    with Image.open(image) as im:
        if im.format != "PNG" or im.mode != "RGB" or im.size != SIZE or im.n_frames != 1:
            raise ValueError("Only anonymized 128x64 RGB PNG tiles are allowed")
        pixels = np.array(im)
    # Right-hand player row: only eight pixels on either edge may survive.
    if pixels[32:, 72:120].any():
        raise ValueError("The center of the right-hand row must be black")
    return pixels


def signature(pixels):
    # A coarse visual check supplements operator-assigned cluster IDs. PNGs
    # with different metadata, brightness shifts or tiny noise must not leak.
    small = np.asarray(Image.fromarray(pixels).resize((32, 16), Image.Resampling.BOX))
    # If two mean absolute errors are below 3, their mean brightness falls
    # in the same or adjacent bins. Exact edge hashes would miss subtle noise.
    return int(small.mean() // 3), small.astype(np.int16)


def group_name(row):
    if row["origin"] != "native":
        return row["origin"]
    return {(1920, 1080): "1080p", (2560, 1440): "1440p"}.get(
        (row["width"], row["height"]), "other_native")


def manifest(records):
    raw = records.read_bytes()
    doc = json.loads(raw.decode("utf-8-sig"))
    if (not isinstance(doc, dict) or set(doc) != {"schema", "label_version", "rows"} or
            type(doc["schema"]) is not int or doc["schema"] != VERSION or
            not code(doc["label_version"]) or not isinstance(doc["rows"], list) or not doc["rows"]):
        raise ValueError("Expected schema=1, label_version and nonempty rows")
    root = records.resolve().parent
    groups, seen, appearances = {}, {}, defaultdict(list)
    fingerprint = sha256(raw)
    moments = set()
    rows = doc["rows"]
    for i, row in enumerate(rows, start=1):
        if (not isinstance(row, dict) or set(row) != COLUMNS or
                row["split"] not in SPLITS or row["origin"] not in ORIGINS or
                any(row[k] not in choices for k, choices in HEADS.items()) or
                any(type(row[k]) is not bool for k in ("reviewed", "baseline")) or
                any(type(row[k]) is not int for k in ("ms", "width", "height")) or
                row["ms"] < 0 or not 480 <= row["width"] <= 16384 or
                not 270 <= row["height"] <= 8192 or row["height"] > row["width"]):
            raise ValueError(f"Invalid scene row {i}")
        split = row["split"]
        for field in ("source", "game", "cluster"):
            if not code(row[field]):
                raise ValueError(f"Missing anonymous {field} code at row {i}")
            key = field, row[field].casefold()
            if groups.setdefault(key, split) != split:
                raise ValueError(f"{field} crosses dataset splits at row {i}")
        moment = sequence(row) + (row["origin"], row["width"], row["height"], row["ms"])
        if moment in moments:
            raise ValueError(f"Duplicate timestamp for one recording at row {i}")
        moments.add(moment)
        pixels = crop(root, row["path"])
        sha = sha256(pixels.tobytes()).digest()
        fingerprint.update(sha)
        labels = tuple(row[k] for k in HEADS)
        first = sha not in seen
        if seen.setdefault(sha, (split, labels)) != (split, labels):
            raise ValueError(f"Duplicate crop in other split or conflicting labels at row {i}")
        if first:
            brightness, small = signature(pixels)
            for other in SPLITS:
                if other == split:
                    continue
                for bucket in range(brightness - 1, brightness + 2):
                    for ref in appearances[other, bucket]:
                        if np.abs(small - ref).mean() < 3:
                            raise ValueError(f"Near-identical crop across splits at row {i}")
            appearances[split, brightness].append(small)
        row["_hash"] = sha
    return rows, doc["label_version"], fingerprint.hexdigest()


def sequence(row):
    return row["source"].casefold(), row["game"].casefold(), row["origin"]


def hazard(row):
    return any(row[k] != labels[0] for k, labels in HEADS.items())


def describe(rows):
    return {"frames": len(rows), "reviewed": sum(r["reviewed"] for r in rows),
            "unreviewed": sum(not r["reviewed"] for r in rows),
            "unique_tiles": len({r["_hash"] for r in rows}),
            "games": len({r["game"].casefold() for r in rows}),
            "recordings": len({r["source"].casefold() for r in rows}),
            "groups": dict(Counter(group_name(r) for r in rows)),
            "classes": {key: dict(Counter(r[key] for r in rows if r["reviewed"])) for key in HEADS}}


def data(records, rows):
    root = records.resolve().parent
    batch, labels = [], []
    for r in rows:
        if not r["reviewed"]:
            raise ValueError("Unreviewed label cannot enter a model run")
        pixels = crop(root, r["path"])
        if sha256(pixels.tobytes()).digest() != r["_hash"]:
            raise ValueError("Crop changed after manifest validation")
        batch.append(pixels)
        labels.append([int(hazard(r))] + [v.index(r[k]) for k, v in HEADS.items()])
    x = np.ascontiguousarray(np.stack(batch).transpose(0, 3, 1, 2), dtype=np.float32)
    return x / 127.5 - 1, np.asarray(labels, dtype=np.int64)


def build():
    from torch import nn
    layers = []
    for a, b in ((3, 12), (12, 20), (20, 24), (24, 32)):
        layers += [nn.Conv2d(a, b, 3, padding=1), nn.ReLU(), nn.MaxPool2d(2)]
    # Retain geometry. A replay icon and a right-rail highlight are not interchangeable.
    return nn.Sequential(*layers, nn.AvgPool2d(2), nn.Flatten(), nn.Linear(256, 14))


def session(path):
    import onnxruntime as ort
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    for name in ("intra_op", "inter_op"):
        options.add_session_config_entry(f"session.{name}.allow_spinning", "0")
    return ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])


def scores(logits):
    if logits.ndim != 2 or logits.shape[1] != 14 or not np.isfinite(logits).all():
        raise ValueError("Invalid scene model outputs")
    gap = logits[:, 0].astype(np.float64) - logits[:, 1]
    return 1 / (1 + np.exp(gap.clip(-600, 600)))


def select_threshold(probabilities, danger):
    # A screen may only gain a withdrawal, so reject every false withdrawal on
    # the validation set using a strict comparison. Never tune on test.
    if set(danger.tolist()) != {0, 1}:
        raise ValueError("Both eligible and dangerous moments are required for calibration")
    return max(0.5, float(probabilities[danger == 0].max()))


def outputs(runtime, x):
    return np.concatenate([runtime.run(None, {"rgb": image[None]})[0] for image in x])


def rates(hit, truth):
    def ratio(a, b):
        return {"numerator": int(a), "denominator": int(b), "rate": float(a / b) if b else None}
    good = hit & truth
    return {"withdraw_precision": ratio(good.sum(), hit.sum()),
            "withdraw_recall": ratio(good.sum(), truth.sum()),
            "unnecessary": ratio((hit & ~truth).sum(), (~truth).sum()),
            "missed": int((~hit & truth).sum())}


def percentiles(values):
    return {f"p{q}": float(np.percentile(values, q)) if len(values) else None for q in (50, 95)}


def transitions(rows, decisions):
    # Only time an observed safe->unsafe edge in one continuous local clip.
    # An unreviewed or missing frame cannot prove when a change began.
    sequences = defaultdict(list)
    for row, hit in zip(rows, decisions):
        sequences[sequence(row)].append((row, hit))
    total, false_alarms, delays = 0, 0, []
    for frames in sequences.values():
        previous = start = None
        false_alarm_open = False
        for row, hit in sorted(frames, key=lambda pair: pair[0]["ms"]):
            at = row["ms"]
            if (not row["reviewed"] or previous is None or at - previous["ms"] > MAX_GAP_MS or
                    any(row[k] != previous[k] for k in ("origin", "width", "height"))):
                start = None
                false_alarm_open = False
            elif not hazard(row):
                start = None
            elif not hazard(previous):
                total += 1
                start = at
            if start is not None and hit:
                delays.append(at - start)
                start = None
            unnecessary = row["reviewed"] and bool(hit) and not hazard(row)
            false_alarms += int(unnecessary and not false_alarm_open)
            false_alarm_open = unnecessary
            previous = row if row["reviewed"] else None
    return {"observed": total, "detected": len(delays), "missed": total - len(delays),
            "false_alarm_episodes": false_alarms,
            "first_detected_frame_offset_ms": percentiles(delays)}


def report(rows, logits, threshold):
    reviewed = np.array([r["reviewed"] for r in rows], dtype=bool)
    usable = [r for r in rows if r["reviewed"]]
    if not usable:
        return {"status": "unverified", "frames": 0}
    truth = np.array([hazard(r) for r in usable], dtype=bool)
    baseline = np.array([r["baseline"] for r in usable], dtype=bool)
    triggered = scores(logits) > threshold
    result = describe(usable)
    result["status"] = "measured" if truth.any() and (~truth).any() else "unverified"
    for name, calls in (("rules", baseline), ("model", triggered), ("combined", baseline | triggered)):
        all_hits = np.zeros(len(rows), dtype=bool)
        all_hits[reviewed] = calls
        result[name] = {**rates(calls, truth), "events": transitions(rows, all_hits)}
    result["extra_correct"] = int((triggered & ~baseline & truth).sum())
    result["extra_wrong"] = int((triggered & ~baseline & ~truth).sum())
    result["by_label"] = {}
    for i, (head, labels) in enumerate(HEADS.items()):
        pred = logits[:, 2 + i*3:5 + i*3].argmax(1)
        result["by_label"][head] = {}
        for j, label in enumerate(labels):
            mask = np.array([row[head] == label for row in usable])
            n = int(mask.sum())
            result["by_label"][head][label] = {
                "count": n, "predicted": int((pred == j).sum()),
                "correct": int((mask & (pred == j)).sum()),
                "status": "measured" if n else "unverified"}
    return result


def inventory(rows, version, fingerprint):
    splits = {}
    for split in SPLITS:
        subset = [r for r in rows if r["split"] == split]
        counts = describe(subset)
        # Keep the split membership without exposing file names or recording IDs.
        counts["recording_hashes"] = sorted({
            sha256(r["source"].casefold().encode()).hexdigest() for r in subset})
        if split == "test":
            del counts["classes"]
        splits[split] = counts
    return {"schema": VERSION, "label_version": version, "manifest_sha256": fingerprint,
            "splits": splits, "policy": POLICY, "experiment_only": True}


def development(rows):
    # Simulations can exercise the pipeline in isolation. They never fill in
    # missing classes for an experiment on physical captures.
    dev = [r for r in rows if r["split"] != "test" and r["reviewed"]]
    real = any(r["origin"] in REAL for r in dev)
    if real:
        dev = [r for r in dev if r["origin"] in REAL]
    train = list({r["_hash"]: r for r in dev if r["split"] == "train"}.values())
    valid = [r for r in dev if r["split"] == "valid"]
    for name, part in (("train", train), ("valid", valid)):
        if len({hazard(r) for r in part}) != 2:
            raise ValueError(f"{name} requires reviewed eligible and dangerous frames")
    return train, valid, real


def fit(records, out, rows, info, seed, epochs):
    run_files.require_unused(out / "scenes-test.json")
    if any((out / f"scenes.{ext}").exists() for ext in ("json", "json.sha256", "pt", "onnx")):
        raise ValueError("Train in a fresh directory to preserve frozen weights. " + run_files.RECOVER)
    if not 1 <= epochs <= 500 or not 0 <= seed < 2**32:
        raise ValueError("Expected 1..500 epochs and an unsigned 32-bit seed")
    train, valid, real = development(rows)
    import torch
    import torch.nn.functional as F

    torch.set_num_threads(2)
    torch.manual_seed(seed)
    torch.use_deterministic_algorithms(True)
    net = build().cpu()
    optimizer = torch.optim.AdamW(net.parameters(), lr=0.002)
    tx, ty = map(torch.from_numpy, data(records, train))
    vx, vy = data(records, valid)
    best = None
    for epoch in range(1, epochs + 1):
        net.train()
        for ids in torch.randperm(len(tx)).split(32):
            logits = net(tx[ids])
            target = ty[ids]
            loss = F.cross_entropy(logits[:, :2], target[:, 0])
            for i in range(len(HEADS)):
                loss += 0.25 * F.cross_entropy(logits[:, 2 + i*3:5 + i*3], target[:, i+1])
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
        net.eval()
        with torch.no_grad():
            pred = torch.cat([net(x) for x in torch.from_numpy(vx).split(32)])
            probs = scores(pred.numpy())
            cutoff = select_threshold(probs, vy[:, 0])
            # Prefer more hazards caught without losing a confirmed safe frame.
            loss = F.cross_entropy(pred[:, :2], torch.from_numpy(vy[:, 0])).item()
            criterion = int((probs > cutoff).sum()), -loss
            if best is None or criterion > best[0]:
                best = (criterion, epoch, {k: v.clone() for k, v in net.state_dict().items()})

    weights, onnx = out / "scenes.pt", out / "scenes.onnx"
    net.load_state_dict(best[2])
    with weights.open("xb") as weights_file:
        torch.save(net.state_dict(), weights_file)
    with torch.no_grad():
        torch.onnx.export(net, torch.from_numpy(vx[:1]), str(onnx), opset_version=17,
                          dynamo=False, input_names=["rgb"], output_names=["logits"],
                          dynamic_axes={"rgb": {0: "batch"}, "logits": {0: "batch"}})
        expected = torch.cat([net(x) for x in torch.from_numpy(vx).split(32)]).numpy()
    runtime = session(onnx)
    actual = outputs(runtime, vx)
    if not np.allclose(expected, actual, rtol=1e-4, atol=1e-5):
        raise ValueError("ONNX outputs differ from the selected PyTorch weights")
    threshold = select_threshold(scores(actual), vy[:, 0])
    valid_sequence = [r for r in rows if r["split"] == "valid" and (not real or r["origin"] in REAL)]
    frozen = {**info, "seed": seed, "epochs": epochs, "selected_epoch": best[1],
              "simulation_only": not real, "fit_unique_tiles": len(train),
              "input": "NCHW RGB 128x64, float32 / 127.5 - 1",
              "heads": {"withdraw": ["abstain", "withdraw"], **HEADS},
              "decision": "softmax(logits[0:2])[1] > threshold",
              "threshold": threshold, "onnx_sha256": digest(onnx), "weights_sha256": digest(weights),
              "validation": report(valid_sequence, actual, threshold)}
    run_files.freeze(out / "scenes.json", frozen)
    print(f"Frozen epoch {best[1]}, threshold {threshold:.6f}, simulation only: {not real}")


def frozen_run(out, info):
    frozen = run_files.load_frozen(out / "scenes.json")
    heads = {"withdraw": ["abstain", "withdraw"], **{k: list(v) for k, v in HEADS.items()}}
    if (any(frozen.get(k) != v for k, v in info.items())
            or frozen.get("heads") != heads or type(frozen.get("simulation_only")) is not bool
            or type(frozen.get("seed")) is not int or not 0 <= frozen["seed"] < 2**32
            or type(frozen.get("threshold")) not in (float, int)
            or not 0.5 <= frozen["threshold"] <= 1):
        raise ValueError("Dataset, label version or model differs from the frozen run. " + run_files.RECOVER)
    run_files.verify_file(out / "scenes.pt", frozen.get("weights_sha256"))
    run_files.verify_file(out / "scenes.onnx", frozen.get("onnx_sha256"))
    return frozen


def evaluate(records, out, rows, info):
    result = out / "scenes-test.json"
    run_files.require_unused(result)
    frozen = frozen_run(out, info)
    test = [r for r in rows if r["split"] == "test"]
    reviewed = [r for r in test if r["reviewed"]]
    if not reviewed:
        raise ValueError("No independently reviewed test frames")
    x, _ = data(records, reviewed)
    runtime = session(out / "scenes.onnx")
    summary = run_files.evaluate_once(result, lambda: measure(out, info, frozen, test, reviewed, x, runtime))
    print(f"Scored {len(x)} held-out tiles, real live: {summary['real_live']['status']}")


def measure(out, info, frozen, test, reviewed, x, runtime):
    runtime.run(None, {"rgb": x[:1]})
    timings, logits = [], []
    for image in x:
        start = time.perf_counter_ns()
        logits.append(runtime.run(None, {"rgb": image[None]})[0])
        timings.append((time.perf_counter_ns() - start) / 1e6)
    logits = np.concatenate(logits)
    threshold = frozen["threshold"]

    def subset(predicate):
        # Excluded rows break continuity, including changes in resolution.
        selected = [r if predicate(r) else {**r, "reviewed": False} for r in test]
        return report(selected, logits[[predicate(r) for r in reviewed]], threshold)

    # Real gameplay excludes replays. Scaled and synthetic cases stand alone.
    groups = {name: subset(lambda r: group_name(r) == name and r["mode"] == "live")
              for name in ("1080p", "1440p", "other_native", "letterbox")}
    groups.update({mode: subset(lambda r: r["origin"] in REAL and r["mode"] == mode)
                   for mode in ("replay", "unknown")})
    groups.update({origin: subset(lambda r: r["origin"] == origin)
                   for origin in ("scaled", "synthetic")})
    summary = {**info, "frozen_sha256": digest(out / "scenes.json"),
               "simulation_only": frozen["simulation_only"], "threshold": threshold,
               "onnx_cpu_single_tile_ms": {"count": len(x), **percentiles(timings)},
               "groups": groups,
               "real_live": subset(lambda r: r["origin"] in REAL and r["mode"] == "live"),
               "physical_including_replay": subset(lambda r: r["origin"] in REAL)}
    return summary


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--epochs", type=int, default=30)
    parser.add_argument("--seed", type=int, default=1401)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check-only", action="store_true")
    mode.add_argument("--evaluate", action="store_true")
    args = parser.parse_args(argv)
    if not 0 < args.epochs <= 500 or not 0 <= args.seed < 2**32:
        parser.error("Expected 1..500 epochs and an unsigned 32-bit seed")
    if args.evaluate:
        run_files.require_unused(args.out / "scenes-test.json")
    rows, version, fingerprint = manifest(args.records)
    info = inventory(rows, version, fingerprint)
    args.out.mkdir(exist_ok=True, parents=True)
    if args.check_only:
        write(args.out / "scenes-check.json", info)
        for name, values in info["splits"].items():
            print(name, "reviewed", values["reviewed"], "recordings", values["recordings"])
    elif args.evaluate:
        evaluate(args.records, args.out, rows, info)
    else:
        fit(args.records, args.out, rows, info, args.seed, args.epochs)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from error
