"""Check local PC board annotations against the identity trainer's input.

Only anonymous batch numbers and counts leave this process. Source metadata
is supplied by the reviewer, never guessed from a file name or a prediction.
"""
import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re

import cv2
import numpy as np

from eval_identity import recording_groups

GROUPS = ("source", "session", "game", "cluster")


def metadata(row, defaults=None):
    if row.get("synthetic"):
        raise ValueError("A rendered view is not a recording")
    fields = {k: row.get(k, v) for k, v in (defaults or {}).items() if k in GROUPS}
    fields.update({k: row[k] for k in GROUPS if k in row})
    if "source" not in fields or any(not isinstance(s, str) or not s.strip() for s in fields.values()):
        raise ValueError("Missing or empty recording identifiers")
    return {k: s.strip().casefold() for k, s in fields.items()}


def load_png(root, name, board=False):
    if not isinstance(name, str) or (board and not re.fullmatch(r"[a-zA-Z0-9_.-]+[.]png", name)):
        raise ValueError("Invalid local image name")
    path = (root / name).resolve()
    if (Path(name).is_absolute() or not path.is_relative_to(root) or not path.is_file()
            or (board and path.parent != root)):
        raise ValueError("Invalid image location")
    image = cv2.imdecode(np.frombuffer(path.read_bytes(), np.uint8), cv2.IMREAD_COLOR)
    if image is None:
        raise ValueError("Unreadable image")
    h, w = image.shape[:2]
    if board:
        if not (1280 <= w <= 4096 and abs(w * 9 - h * 16) <= h * 16 // 100):
            raise ValueError("Expected a native wide PC frame")
    elif (w, h) != (40, 48):
        raise ValueError("Expected a 40 by 48 identity crop")
    return image


def fingerprint(image):
    return hashlib.sha256(image.tobytes()).digest()


def extract(image, annotation):
    # Use the same pixel centres as pieces::crop. Annotation coordinates
    # are used here for duplicate detection only, never for model scoring.
    h, w = image.shape[:2]
    x, y, zone, _ = annotation
    if (type(x) is not int or type(y) is not int or not (0 <= x < w and 0 <= y < h)
            or zone not in ("f", "b")):
        raise ValueError("Invalid board annotation")
    side, height = w * 56 // 1000, h * (116 if zone == "b" else 121) // 1000
    xx = x - side // 2 + side * (np.arange(40) * 2 + 1) // 80
    yy = y + h * 10 // 1000 + height * (np.arange(48) * 2 + 1) // 96
    if xx.min() < 0:
        raise ValueError("Cropped bar outside the board")
    return image[yy.clip(max=h - 1)[:, None], xx.clip(max=w - 1)[None, :]]


def audit(records, replays):
    origins, participants = [], []
    trained, known_test = set(), set()
    for path in records:
        root = path.resolve().parent
        for row in json.loads(path.read_text(encoding="utf-8-sig")):
            split = row["split"]
            if split not in ("train", "valid", "test") or type(row.get("synthetic", False)) is not bool:
                raise ValueError("Invalid training split")
            if row.get("synthetic"):
                if split != "train":
                    raise ValueError("Synthetic views cannot enter validation or tests")
                trained.add(fingerprint(load_png(root, row["path"])))
                continue
            origins.append(metadata(row))
            participants.append(split)
            if split in ("train", "valid"):
                trained.add(fingerprint(load_png(root, row["path"])))
            else:
                known_test.add(fingerprint(load_png(root, row["path"])))
    if "train" not in participants or not replays:
        raise ValueError("Expected real training records and at least one annotated batch")
    batches, seen, crops, sets = [], defaultdict(set), defaultdict(set), set()
    for index, path in enumerate(replays, 1):
        root = path.resolve().parent
        dataset = json.loads(path.read_text(encoding="utf-8-sig"))
        if (type(dataset["set"]) is not int or dataset["set"] <= 0 or not dataset["frames"]
                or dataset.get("synthetic")):
            raise ValueError("Invalid native replay batch")
        sets.add(dataset["set"])
        batch = dict(batch=index, frames=len(dataset["frames"]), positions=0, matched_pixels=0,
                     known_test_pixels=0, repeated_frames=0, missing_groups=0)
        batches.append(batch)
        for frame in dataset["frames"]:
            meta = metadata(frame, dataset)
            batch["missing_groups"] += int(not all(k in meta for k in GROUPS))
            origins.append(meta)
            participants.append(index)
            if not frame["labels"]:
                raise ValueError("Empty frame annotations")
            image = load_png(root, frame["file"], board=True)
            token = fingerprint(image)
            if index in seen[token]:
                batch["repeated_frames"] += 1
            seen[token].add(index)
            for label in frame["labels"]:
                key = fingerprint(extract(image, label))
                crops[key].add(index)
                batch["positions"] += 1
                batch["matched_pixels"] += int(key in trained)
                batch["known_test_pixels"] += int(key in known_test)
    if len(sets) != 1:
        raise ValueError("Use one season per comparison")
    groups = recording_groups(origins)
    members = defaultdict(set)
    for row, tag in zip(origins, participants, strict=True):
        members[groups[row["source"]]].add(tag)
    for batch in batches:
        k = batch["batch"]
        related = [tags for tags in members.values() if k in tags]
        batch.update(recordings=len(related),
                     linked_to_fit=sum(bool(tags & {"train", "valid"}) for tags in related),
                     linked_to_test=sum("test" in tags for tags in related),
                     shared_groups=sum(any(isinstance(t, int) and t != k for t in tags) for tags in related),
                     shared_crops=sum(k in tags and len(tags) > 1 for tags in crops.values()),
                     shared_frames=sum(k in tags and len(tags) > 1 for tags in seen.values()))
        batch["separate"] = not any(batch[key] for key in
                                    ("linked_to_fit", "matched_pixels", "shared_groups", "shared_frames", "shared_crops"))
    return {"set": sets.pop(), "batches": batches}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=Path, required=True, action="append")
    parser.add_argument("replays", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        report = audit(args.records, args.replays)
    except (ValueError, KeyError, TypeError, OSError, AttributeError, cv2.error):
        parser.error("Check recording IDs, splits, local paths and annotated native frames.")
    print(json.dumps(report, indent=2))
    if not all(row["separate"] for row in report["batches"]):
        raise SystemExit("Overlapping batches are for regression checks only.")


if __name__ == "__main__":
    main()
