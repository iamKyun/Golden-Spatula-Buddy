"""Independent offline PC star-badge experiment on native identity review views.

Run prepare, then read the numbered train and valid sheets. Numbers restart at
zero for each split. In labels.json enter star (1, 2, 3 or 0 for unreadable /
no unit) and reviewer ("human" or "assistant-visual"). Leave unreviewed cells
null. Never derive labels from the detector. Run fit before opening the
test sheets, then review the holdout and run evaluate once. Keep the output
directory private. Do not package these weights or run them in the reader.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
from typing import NamedTuple
import random
import re
import time

import numpy as np
from PIL import Image, ImageDraw
import frozen_run as run_files

SPLITS = ("train", "valid", "test")
ZONES = ("f", "b")
LABELS = (0, 1, 2, 3)
HEIGHT, WIDTH = 26, 40
PAGE = 100
SCHEMA = 1
THRESHOLDS = (.90, .95, .97, .98, .99, .995, .999)
SIZES = ((1280, 720), (1920, 1080), (2560, 1440))


class Review(NamedTuple):
    split: str
    source: str
    zone: str
    star: int
    reviewer: str
    height: int
    rule: int
    patch: np.ndarray


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def index(records):
    """Use only the original file key, recording split and board/bench zone."""
    result, groups = {}, {}
    root = records.resolve().parent
    for row in read(records):
        split, zone, source = row["split"], row["zone"], row["source"]
        if (not isinstance(source, str) or not re.fullmatch(r"[a-zA-Z0-9_]+", source)
                or split not in SPLITS or zone not in ZONES):
            raise ValueError("Invalid source, split or zone")
        key = Path(row["path"]).stem
        for field in ("source", "game", "cluster"):
            if field in row:
                group = row[field]
                if (not isinstance(group, str) or not group.strip()
                        or groups.setdefault((field, group.strip().casefold()), split) != split):
                    raise ValueError("Recording or sample group crosses splits")
        if (key in result or row["path"] != f"raw/{key}.png"
                or not re.fullmatch(rf"{source}-[0-9]+-[0-9]+", key)):
            raise ValueError("Duplicate or mismatched crop key")
        path = (root / "views" / (key + ".jpg")).resolve()
        if path.parent != root / "views" or not path.is_file():
            raise ValueError("Missing or invalid view")
        result[key] = (split, source, zone, path)
    return result


def badge_view(view, zone):
    # Match the review layout of the collector. Keep the native pixels for
    # the rule comparison and resize only the badge patch for the CNN.
    with Image.open(view) as im:
        for w, h in SIZES:
            margin = round(w * .005)
            size = w * 56 // 1000 + 2 * margin, h * (121 if zone == "f" else 116) // 1000 + h // 100 + margin
            if zone not in ZONES or im.size != size:
                continue
            native = im.crop((0, 0, round(WIDTH*h/1080), round(HEIGHT*h/1080))).convert("RGB")
            patch = native.resize((WIDTH, HEIGHT), Image.Resampling.BILINEAR)
            return np.asarray(patch), h, np.asarray(native)
    raise ValueError("Expected 720p, 1080p or 1440p PC review geometry")


def crop(view, zone):
    return badge_view(view, zone)[0]


def digest(x):
    return hashlib.sha256(x.tobytes()).hexdigest()


def selection(items, seed, caps):
    """Sampling is fixed by source/zone, before any label or score is read."""
    if len(caps) != len(SPLITS) or any(type(n) is not int or n < 0 for n in caps):
        raise ValueError("Use zero for all samples or a positive cap per split")
    samples = defaultdict(list)
    for key, (split, source, zone, _) in items.items():
        samples[(split, source, zone)].append(key)
    rng = random.Random(seed)
    for split, limit in zip(SPLITS, caps):
        keys = []
        for group in sorted(g for g in samples if g[0] == split):
            pool = sorted(samples[group])
            rng.shuffle(pool)
            keys.extend(pool[:limit or None])
        if not keys:
            raise ValueError(f"No views for {split}")
        yield split, keys


def prepare(records, out, seed, caps):
    run_files.require_unused(out / "test.json")
    if (out / "labels.json").exists():
        raise ValueError("Would overwrite existing reviews")
    require_new_candidate(out)
    out.mkdir(exist_ok=True, parents=True)
    rows, seen, items = [], set(), index(records)
    for split, keys in selection(items, seed, caps):
        for offset in range(0, len(keys), PAGE):
            sheet = Image.new("RGB", (10 * 128, 10 * 98), "#162033")
            draw = ImageDraw.Draw(sheet)
            for i, key in enumerate(keys[offset:offset+PAGE]):
                _, _, zone, view = items[key]
                x = crop(view, zone)
                sig = digest(x)
                if sig in seen:
                    raise ValueError("Duplicate badge crops, review the recording split")
                seen.add(sig)
                u, v = i % 10 * 128, i // 10 * 98
                sheet.paste(Image.fromarray(x).resize((120, 78), Image.Resampling.NEAREST), (u, v))
                draw.text((u + 5, v + 80), str(offset + i), fill="#ffffff")
                rows.append(dict(key=key, split=split, zone=zone, sha256=sig,
                                 star=None, reviewer=None))
            sheet.save(out / f"{split}-{offset//PAGE}.png")
        print(split, len(keys))
    write(out / "labels.json", dict(schema=SCHEMA, records=sha(records), seed=seed, caps=caps, rows=rows))


def load_reviews(out):
    try:
        raw = (out / "labels.json").read_bytes()
        return json.loads(raw.decode("utf-8-sig")), hashlib.sha256(raw).hexdigest()
    except (OSError, UnicodeError, json.JSONDecodeError) as exc:
        raise ValueError("Incomplete labels.json. " + run_files.RECOVER) from exc


def review_set(records, out, include_test=False, *, data=None):
    if data is None:
        data, _ = load_reviews(out)
    if (not isinstance(data, dict) or type(data.get("schema")) is not int or data["schema"] != SCHEMA
            or data.get("records") != sha(records)
            or type(data.get("seed")) is not int or not 0 <= data["seed"] < 2**32
            or not isinstance(data.get("caps"), list) or not isinstance(data.get("rows"), list)):
        raise ValueError("Wrong manifest version or recording list")
    items, seen, selected, signature = index(records), set(), [], []
    expected = [key for _, group in selection(items, data["seed"], data["caps"]) for key in group]
    columns = {"key", "split", "zone", "sha256", "star", "reviewer"}
    if (any(not isinstance(row, dict) or set(row) != columns for row in data["rows"])
            or [row["key"] for row in data["rows"]] != expected):
        raise ValueError("Do not remove or substitute individual review cells")
    for row in data["rows"]:
        split, source, zone, path = items[row["key"]]
        sig = row["sha256"]
        if (row["split"] != split or row["zone"] != zone or not isinstance(sig, str)
                or not re.fullmatch("[a-f0-9]{64}", sig) or sig in seen):
            raise ValueError("Split, zone or duplicate crop mismatch")
        seen.add(sig)
        fixed = (row["key"], split, zone, sig)
        # Fit must not read test labels or test pixels. When scoring, check
        # all of the selected views, including the training/validation ones.
        if split != "test" or include_test:
            x, height, native = badge_view(path, zone)
            if digest(x) != sig:
                raise ValueError("View changed after review")
        if split == "test":
            signature.append(fixed)
            if not include_test:
                continue
        else:
            signature.append((*fixed, row["star"], row["reviewer"]))
            if include_test:
                continue
        if row["star"] is None:
            continue
        if type(row["star"]) is not int or row["star"] not in LABELS:
            raise ValueError("Star labels must be integers 0 through 3")
        if row["reviewer"] not in ("human", "assistant-visual"):
            raise ValueError("Require visual labels independent of the classifier")
        selected.append(Review(split, source, zone, row["star"], row["reviewer"],
                               height, baseline(native, height), x))
    if not selected:
        raise ValueError("Review samples before running this step")
    frozen = hashlib.sha256(json.dumps([data["seed"], data["caps"], signature]).encode()).hexdigest()
    return frozen, selected


def baseline(x, height=1080):
    """Reference metal strip only. Native bar borders and crest checks require an intact frame."""
    w = height * 16 // 9
    y = round(w * .005)
    v = x[y].astype(int)
    green = (v[:, 1] > 175) & (v[:, 1] - v[:, 0] > 40) & (v[:, 1] - v[:, 2] > 50)
    start = next((i for i in range(25 * height // 1080, len(v) - 1) if green[i:i+2].all()), None)
    if start is None:
        return 0
    votes = [0, 0, 0]
    n = height * 5 // 1440
    for r, g, b in x[y+1:y+1+n, start-w*7//2560:start-w*2//2560].reshape(-1, 3).astype(int):
        if r > 164 and g >= 147 and b < 120:
            votes[2] += 1
        elif r > 125 and r - g > 25 and g - b > 18:
            votes[0] += 1
        elif r > 105 and b - r > 20 and g - r > 14:
            votes[1] += 1
    best = max(votes)
    return 1 + votes.index(best) if best >= max(n, 2) and 2 * best > sum(votes) else 0


def masked(x, seed):
    """Synthetic no-badge control. Never mix these examples into real metrics."""
    rng = np.random.default_rng(seed)
    answer = x.copy()
    for i, patch in enumerate(answer):
        end = rng.integers(32, WIDTH)
        if i % 2:
            patch[:, :end] = rng.integers(0, 256, size=(1, 1, 3))
        else:
            patch[:, :end] = np.tile(patch[:, :6], (1, 7, 1))[:, :end]
    return answer


def normalize(x):
    return np.ascontiguousarray(x.transpose(0, 3, 1, 2), dtype=np.float32) / 127.5 - 1


def predict(scores, threshold, supported):
    """Low confidence, no badge, and unsupported classes all abstain."""
    if (scores.ndim != 2 or scores.shape[1] != len(LABELS) or not 0 < threshold <= 1
            or not np.isfinite(scores).all() or not ((scores >= 0) & (scores <= 1)).all()):
        raise ValueError("Invalid classifier output or threshold")
    winner = scores.argmax(axis=1)
    accept = (scores.max(axis=1) >= threshold) & np.isin(winner, list(supported))
    return np.where(accept, winner, 0)


def metrics(y, pred):
    label = np.asarray(y)
    pred = np.asarray(pred)
    if (label.ndim != 1 or label.shape != pred.shape or not np.isin(label, LABELS).all()
            or not np.isin(pred, LABELS).all()):
        raise ValueError("Invalid metric inputs")
    tab = np.zeros((4, 4), dtype=int)
    np.add.at(tab, (label.astype(int), pred.astype(int)), 1)
    return dict(total=len(label), known=int(tab[1:].sum()), correct=int(tab[1:, 1:].trace()),
                missed=int(tab[1:, 0].sum()), wrong=int(tab[1:, 1:].sum() - tab[1:, 1:].trace()),
                unknown=int(tab[0].sum()), false_accept=int(tab[0, 1:].sum()), confusion=tab.tolist(),
                unverified=[k for k in LABELS if not tab[k].sum()])


def summary(rows, pred, rejected):
    pred, rejected = np.asarray(pred), np.asarray(rejected)
    truth = np.array([r.star for r in rows])
    zones = np.array([r.zone for r in rows])
    heights = np.array([r.height for r in rows])
    controls = np.zeros_like(truth)
    old = np.array([r.rule for r in rows])
    result = {}
    groups = {"all": np.ones(len(rows), dtype=bool), **{z: zones == z for z in ZONES}}
    for h in sorted(set(heights)):
        for z in ("all", *ZONES):
            groups[f"{h}p_{z}"] = (heights == h) & groups[z]
    for key, keep in groups.items():
        subset = [r for r, use in zip(rows, keep) if use]
        counts = [len({r.source for r in subset if r.star == i}) for i in LABELS]
        result[key] = dict(
            recordings_by_star=counts,
            less_than_two_recordings=[i for i in LABELS if counts[i] < 2],
            natural_rejection_unverified=counts[0] == 0,
            human_review_pending=sum(r.reviewer != "human" for r in subset),
            reviewers=dict(Counter(r.reviewer for r in subset)),
            rule_on_jpeg=metrics(truth[keep], old[keep]),
            candidate=metrics(truth[keep], pred[keep]),
            synthetic_mask=metrics(controls[keep], rejected[keep]),
        )
    return result


def ort_runner(model):
    import onnxruntime as ort
    options = ort.SessionOptions()
    options.intra_op_num_threads = options.inter_op_num_threads = 1
    runner = ort.InferenceSession(str(model), options, providers=["CPUExecutionProvider"])

    def run(x):
        return runner.run(None, {"rgb": normalize(x)})[0]
    return run


def require_new_candidate(out):
    if any((out / name).exists() for name in ("candidate.pt", "candidate.onnx", "frozen.json",
                                              "frozen.json.sha256")):
        raise ValueError("Already frozen or partially trained. Use a fresh directory. " + run_files.RECOVER)


def fit(records, out, seed, epochs):
    run_files.require_unused(out / "test.json")
    require_new_candidate(out)
    import torch
    from torch import nn
    if not 1 <= epochs <= 500 or not 0 <= seed < 2**32:
        raise ValueError("Expected 1..500 epochs and an unsigned 32-bit seed")
    torch.set_num_threads(2)
    torch.manual_seed(seed)
    prepared, _ = load_reviews(out)
    signature, reviews = review_set(records, out, data=prepared)
    train, valid = ([r for r in reviews if r.split == split] for split in SPLITS[:2])
    if not train or not valid:
        raise ValueError("Both training and validation reviews are required")
    x, y = np.stack([r.patch for r in train]), np.array([r.star for r in train])
    recordings = [len({r.source.casefold() for r in train if r.star == i}) for i in LABELS]
    supported = {k for k in LABELS[1:] if recordings[k] >= 2}
    if not supported:
        raise ValueError("Need positive examples from at least two training recordings")
    # Unsupported star classes are never made part of the accepted output.
    y = np.where(np.isin(y, list(supported)), y, 0)
    t = torch.from_numpy(normalize(np.concatenate((x, masked(x, seed)))))
    labels = torch.from_numpy(np.concatenate((y, np.zeros_like(y)))).long()
    weights = torch.bincount(labels, minlength=4).float().clamp(min=1).rsqrt()
    xv = np.stack([r.patch for r in valid])
    yv = np.array([r.star for r in valid])
    control = masked(xv, seed + 1)
    inputs = torch.from_numpy(normalize(np.concatenate((xv, control))))
    model = nn.Sequential(
        nn.Conv2d(3, 8, 3, padding=1), nn.ReLU(), nn.MaxPool2d(2),
        nn.Conv2d(8, 16, 3, padding=1), nn.ReLU(), nn.MaxPool2d(2),
        nn.Conv2d(16, 16, 3, padding=1), nn.ReLU(), nn.MaxPool2d(2),
        nn.Flatten(), nn.Linear(16 * 3 * 5, 4), nn.Softmax(dim=1))
    optimizer = torch.optim.AdamW(model.parameters(), lr=.003)
    best = None
    for epoch in range(epochs):
        model.train()
        for ix in torch.randperm(len(t)).split(48):
            # Tiny spatial jitter only; the badge must retain its visible shape.
            dx, dy = torch.randint(-1, 2, (2,)).tolist()
            batch = torch.roll(t[ix], (dy, dx), (2, 3))
            batch = (batch + .025 * torch.randn_like(batch)).clamp(-1, 1)
            optimizer.zero_grad(set_to_none=True)
            probs = model(batch)
            loss = nn.functional.nll_loss(probs.clamp_min(1e-8).log(), labels[ix], weight=weights)
            loss.backward()
            optimizer.step()
        model.eval()
        with torch.inference_mode():
            scores = model(inputs).numpy()
        for threshold in THRESHOLDS:
            pred = predict(scores, threshold, supported)
            stats = metrics(yv, pred[:len(yv)])
            mistakes = stats["wrong"] + stats["false_accept"] + int((pred[len(yv):] > 0).sum())
            merit = (-mistakes, stats["correct"], threshold)
            if best is None or merit > best:
                best = merit
                selected = (epoch + 1, threshold)
                state = {k: v.clone() for k, v in model.state_dict().items()}
    model.load_state_dict(state)
    with (out / "candidate.pt").open("xb") as weights_file:
        torch.save(model.state_dict(), weights_file)
    model.eval()
    path = out / "candidate.onnx"
    torch.onnx.export(model, inputs[:1], path, input_names=["rgb"], output_names=["probability"],
                      dynamic_axes={"rgb": {0: "n"}, "probability": {0: "n"}}, opset_version=17, dynamo=False)
    runner = ort_runner(path)
    scores = runner(np.concatenate((xv, control)))
    with torch.inference_mode():
        np.testing.assert_allclose(scores, model(inputs).numpy(), atol=1e-5, rtol=1e-4)
    pred = predict(scores, selected[1], supported)
    report = dict(schema=SCHEMA, experiment_only=True, seed=seed, epochs=epochs, epoch=selected[0],
                  sampling_seed=prepared["seed"], caps=prepared["caps"],
                  threshold=selected[1], records=prepared["records"], manifest=signature, model=sha(path),
                  weights_sha256=sha(out / "candidate.pt"), labels=list(LABELS),
                  train_counts=np.bincount([r.star for r in train], minlength=4).tolist(),
                  training_recordings=recordings,
                  supported=sorted(supported), valid=summary(valid, pred[:len(valid)], pred[len(valid):]))
    run_files.freeze(out / "frozen.json", report)
    print("Frozen", report["epoch"], report["threshold"], "valid", report["valid"]["all"]["candidate"])


def frozen_candidate(records, out):
    frozen = run_files.load_frozen(out / "frozen.json")
    recordings = frozen.get("training_recordings")
    supported = frozen.get("supported")
    caps = frozen.get("caps")
    if (frozen.get("schema") != SCHEMA or frozen.get("experiment_only") is not True
            or frozen.get("records") != sha(records) or frozen.get("labels") != list(LABELS)
            or type(frozen.get("seed")) is not int or not 0 <= frozen["seed"] < 2**32
            or type(frozen.get("sampling_seed")) is not int or not 0 <= frozen["sampling_seed"] < 2**32
            or not isinstance(caps, list) or len(caps) != len(SPLITS)
            or any(type(n) is not int or n < 0 for n in caps)
            or frozen.get("threshold") not in THRESHOLDS
            or not isinstance(recordings, list) or len(recordings) != len(LABELS)
            or any(type(n) is not int or n < 0 for n in recordings)
            or not isinstance(supported, list) or not supported or any(type(k) is not int for k in supported)
            or supported != [k for k in LABELS[1:] if recordings[k] >= 2]):
        raise ValueError("Frozen settings, classes or recording manifest changed. " + run_files.RECOVER)
    run_files.verify_file(out / "candidate.pt", frozen.get("weights_sha256"))
    run_files.verify_file(out / "candidate.onnx", frozen.get("model"))
    return frozen


def evaluate(records, out):
    result = out / "test.json"
    run_files.require_unused(result)
    frozen = frozen_candidate(records, out)
    data, reviews = load_reviews(out)
    signature, holdout = review_set(records, out, include_test=True, data=data)
    if (signature != frozen.get("manifest") or data["seed"] != frozen["sampling_seed"]
            or data["caps"] != frozen["caps"]):
        raise ValueError("Frozen weights or review selection changed. " + run_files.RECOVER)
    run = ort_runner(out / "candidate.onnx")
    unreviewed = sum(r["split"] == "test" and r["star"] is None for r in data["rows"])
    report = run_files.evaluate_once(result, lambda: measure(out, frozen, holdout, run, reviews, unreviewed))
    print("Held out", report["test"]["all"])
    print("Crop-only CPU µs P50/P95", report["crop_cpu_us_p50_p95"])


def measure(out, frozen, holdout, run, reviews, unreviewed):
    x = np.stack([r.patch for r in holdout])
    controls = masked(x, frozen["seed"] + 2)
    preds = predict(run(np.concatenate((x, controls))), frozen["threshold"], frozen["supported"])
    timing = []
    for patch in x:
        start = time.perf_counter_ns()
        run(patch[None, ...])
        timing.append((time.perf_counter_ns() - start) / 1000)
    report = dict(experiment_only=True, frozen=sha(out / "frozen.json"), reviews=reviews,
                  views=[f"{h}p PC JPEG" for h in sorted({r.height for r in holdout})],
                  labels=list(LABELS), recordings=len({r.source for r in holdout}),
                  unreviewed=unreviewed,
                  crop_cpu_us_p50_p95=np.percentile(timing, [50, 95]).round(2).tolist(),
                  test=summary(holdout, preds[:len(x)], preds[len(x):]))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("step", choices=("prepare", "fit", "evaluate"))
    parser.add_argument("--records", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--seed", type=int, default=140)
    parser.add_argument("--epochs", type=int, default=18)
    parser.add_argument("--caps", nargs=3, type=int, default=[50, 100, 0],
                        help="train valid test per recording per zone, 0 selects all")
    args = parser.parse_args()
    if not 0 < args.epochs <= 500 or not 0 <= args.seed < 2**32 or min(args.caps) < 0:
        parser.error("Expected 1..500 epochs, an unsigned 32-bit seed and nonnegative caps")
    args.out.mkdir(exist_ok=True, parents=True)
    if args.step == "prepare":
        prepare(args.records, args.out, args.seed, args.caps)
    elif args.step == "fit":
        fit(args.records, args.out, args.seed, args.epochs)
    else:
        evaluate(args.records, args.out)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from error
