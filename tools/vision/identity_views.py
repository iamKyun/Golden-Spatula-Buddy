"""Compose local transparent unit references into training-only identity crops.

Reference sheets and generated crops are private inputs. This command never
downloads assets, changes a validation/test record or produces model weights.
"""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile

import cv2
import numpy as np

from classifiers import fingerprint
from train_identity import dataset, read


def references(library, manifest):
    roster = sorted([[str(h["id"]), h["name"]] for h in library["heroes"]])
    names = dict(roster)
    data = read(manifest)
    if data["set"] != library["set"] or data["roster"] != fingerprint(roster):
        raise ValueError("Reference season or roster differs from the app library")
    root = manifest.resolve().parent
    seen, units = set(), set()
    for hero in data["heroes"]:
        key, views = hero["id"], hero["views"]
        if key not in names or key in units or hero["name"] != names[key]:
            raise ValueError("Unknown, duplicate or mismatched unit")
        if not isinstance(views, list) or not views:
            raise ValueError("Missing transparent unit views")
        units.add(key)
        for index, name in enumerate(views):
            if not isinstance(name, str) or Path(name).is_absolute():
                raise ValueError("Use a relative local PNG path")
            path = (root / name).resolve()
            if path in seen or not path.is_relative_to(root) or path.suffix.lower() != ".png":
                raise ValueError("Repeated or invalid local view path")
            seen.add(path)
            yield key, index, path
    if not units:
        raise ValueError("Empty reference set")


def load_view(path):
    raw = path.read_bytes()
    if not raw.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("Expected a PNG")
    img = cv2.imdecode(np.frombuffer(raw, np.uint8), cv2.IMREAD_UNCHANGED)
    if img is None or img.dtype != np.uint8 or img.ndim != 3 or img.shape[2] != 4:
        raise ValueError("Expected an 8-bit transparent PNG")
    alpha = img[:, :, 3]
    if min(alpha.shape) < 40 or np.count_nonzero(alpha >= 128) < 64 or not np.any(alpha == 0):
        raise ValueError("View is empty, opaque or too small")
    return img


def backdrop(zone, rng):
    # Draw terrain and bench seams from scratch. No game frames or splits are sampled.
    if zone == "f":
        colors = ((45, 99, 69), (62, 137, 112), (67, 144, 178), (59, 104, 151),
                  (84, 106, 98), (96, 85, 68), (73, 84, 120))
    else:
        colors = ((90, 117, 129), (114, 132, 150), (68, 91, 98), (83, 87, 108))
    bg = np.full((48, 40, 3), colors[rng.integers(len(colors))], dtype=np.float32)
    bg *= rng.uniform(.86, 1.16)
    bg += cv2.resize(rng.normal(0, 7, (7, 6)).astype(np.float32), (40, 48))[:, :, None]
    if zone == "b":
        x = int(rng.choice((2, 37)))
        cv2.line(bg, (x, 0), (x + int(rng.integers(-9, 10)), 48), (47, 55, 62), 2)
        bg[:rng.integers(1, 10)] *= .68
    else:
        x = int(rng.integers(-35, 21))
        points = np.array([[x, -2], [x + 25, 16], [x + 12, 42], [x - 18, 30]], np.int32)
        cv2.fillConvexPoly(bg, points, tuple(bg[0, 0].astype(float) * rng.uniform(.64, 1.25)))
    if rng.random() < .35:
        for i in range(rng.integers(1, 4)):
            bg[:6, i * 7:i * 7 + 7] = rng.integers(0, 205, (6, 7, 3))
    return bg


def compose(view, zone, rng):
    """The transparent canvas is a fixed field of view, preserving relative sizes."""
    bg = backdrop(zone, rng)
    h, w = view.shape[:2]
    scale = rng.uniform(66, 82) / h
    center = (20 + rng.uniform(-3, 3), 24 + rng.uniform(-3, 4))
    affine = np.array([[scale, 0, center[0] - w * scale / 2],
                       [0, scale, center[1] - h * scale / 2]], dtype=np.float32)
    alpha = view[:, :, 3].astype(np.float32) / 255
    rgb = view[:, :, :3].astype(np.float32)
    grey = rgb.mean(axis=2, keepdims=True)
    rgb = ((rgb - grey) * rng.uniform(1, 1.34) + grey) * rng.uniform(.87, 1.16)
    rgba = np.dstack((rgb * alpha[:, :, None], alpha))
    unit = cv2.warpAffine(rgba, affine, (40, 48))
    a = unit[:, :, 3]
    ys, xs = np.where(a > .45)
    if len(ys) < 12:
        raise ValueError("Unit outside crop")
    shadow = np.zeros_like(a)
    cv2.ellipse(shadow, (int(xs.mean() - 3), int(np.percentile(ys, 95))),
                (int(rng.integers(5, 11)), int(rng.integers(2, 5))), -16, 0, 360, .52, -1)
    shade = cv2.GaussianBlur(shadow, (5, 5), 1.0)
    edge = cv2.dilate(a, np.ones((3, 3), np.uint8))
    bg *= ((1 - shade) * (1 - rng.uniform(.14, .49) * edge))[:, :, None]
    out = bg * (1 - a[:, :, None]) + unit[:, :, :3]
    out += rng.normal(0, 4.0, out.shape)
    return np.clip(out, 0, 255).astype(np.uint8)


def prepare(library, records, manifest, output, seed):
    root, output = records.resolve().parent, output.resolve()
    folder = output.with_suffix("")
    if output.parent != root or output.suffix != ".json" or output.exists() or folder.exists():
        raise ValueError("Choose a new JSON filename beside the original records")
    refs = list(references(library, manifest))
    rows = read(records)
    if not rows or any(row.get("synthetic") for row in rows):
        raise ValueError("Start from unmodified real records")
    labels = ["?"] + sorted(str(h["id"]) for h in library["heroes"])
    dataset(records, labels)
    rng = np.random.default_rng(seed)
    hashes = {}
    with tempfile.TemporaryDirectory(dir=root) as temp:
        staging = Path(temp) / "crops"
        staging.mkdir()
        for key, index, path in refs:
            view = load_view(path)
            digest = hashlib.sha256(view.tobytes()).digest()
            if hashes.setdefault(digest, key) != key:
                raise ValueError("Identical unit view with conflicting labels")
            zone = "b" if index % 2 else "f"
            crop = compose(view, zone, rng)
            target = staging / f"{key}-{index}.png"
            target.write_bytes(cv2.imencode(".png", crop)[1].tobytes())
            rows.append({"source": "synthetic-" + key, "zone": zone, "label": key,
                         "path": (folder / target.name).relative_to(root).as_posix(),
                         "split": "train", "synthetic": True})
        staging.rename(folder)
    with output.open("x", encoding="utf-8", newline="\n") as f:
        json.dump(rows, f, ensure_ascii=False, indent=1)
    return len(refs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("library", "records", "manifest", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--seed", type=int, default=3186)
    args = parser.parse_args()
    cv2.setNumThreads(1)
    count = prepare(read(args.library), args.records, args.manifest, args.output, args.seed)
    print("Training-only synthetic crops:", count)


if __name__ == "__main__":
    main()
