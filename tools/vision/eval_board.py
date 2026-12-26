"""Evaluate the exported model on full-resolution, held-out frames (one CPU thread)."""
import argparse
import json
from pathlib import Path
from time import perf_counter
import zipfile

import cv2
import numpy as np
import onnxruntime as ort


def iou(a, b):
    lo = np.maximum(a[:2], b[:2])
    hi = np.minimum(a[2:], b[2:])
    inter = np.prod(np.maximum(0, hi - lo))
    return inter / (np.prod(a[2:] - a[:2]) + np.prod(b[2:] - b[:2]) - inter + 1e-8)


def infer(session, frame):
    # Midpoint sampling in each 5x5 pixel block matches the Rust 2560x1440 path.
    a = frame[2::5, 2::5, ::-1].transpose(2, 0, 1)
    x = np.ascontiguousarray(a, np.float32)[None] / 255
    y = session.run(None, {"images": x})[0][0].T
    keep = []
    for cx, cy, w, h, score in sorted(y[y[:, 4] >= .48], key=lambda p: -p[4]):
        box = np.asarray([cx-w/2, cy-h/2, cx+w/2, cy+h/2])
        if not any(iou(box, b) > .45 for b in keep):
            keep.append(box)
    return keep


def run(work):
    cv2.setNumThreads(1)
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = opts.inter_op_num_threads = 1
    opts.add_session_config_entry("session.intra_op.allow_spinning", "0")
    session = ort.InferenceSession(str(work / "board.onnx"), opts, providers=["CPUExecutionProvider"])
    frames = []
    with zipfile.ZipFile(work / "s13.zip") as archive:
        for s in json.loads((work / "board/split.json").read_text()):
            if s["split"] != "test" or s["size"] != [2560, 1440]:
                continue
            name = s["image"]
            im = cv2.imdecode(np.frombuffer(archive.read(f"images/{name}.jpg"), np.uint8), 1)
            boxes = []
            for label in (work / f"board/labels/test/{name}.txt").read_text().splitlines():
                _, x, y, w, h = map(float, label.split())
                boxes.append(np.array([x-w/2, y-h/2, x+w/2, y+h/2]) * [512, 288, 512, 288])
            frames.append((im, boxes))
    tp = fp = fn = 0
    times = []
    infer(session, frames[0][0])
    for im, boxes in frames:
        found = infer(session, im)
        for box in found:
            val, idx = max(((iou(box, b), k) for k, b in enumerate(boxes)), default=(0, 0))
            if val >= .5:
                boxes.pop(idx)
                tp += 1
            else:
                fp += 1
        fn += len(boxes)
        for _ in range(5):
            t = perf_counter()
            infer(session, im)
            times.append((perf_counter() - t) * 1000)
    report = dict(frames=len(frames), tp=tp, fp=fp, fn=fn, precision=tp/max(tp+fp, 1),
                  recall=tp/max(tp+fn, 1), median_ms=np.median(times), p95_ms=np.percentile(times, 95))
    print(report)
    (work / "board-eval.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", default=".work/ml", type=Path)
    run(parser.parse_args().work)
