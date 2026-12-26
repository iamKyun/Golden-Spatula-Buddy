"""Local, optional YOLO11n finetune. Only the board-unit geometry is learned."""
import argparse
import hashlib
import json
import shutil
import urllib.request
import zipfile
from pathlib import Path

import cv2
import numpy as np

DATA = "https://huggingface.co/datasets/Carey8175/spatula_s13_yolo_detection/resolve/afca42540aca3952b3b7dbf73ee3ac074dd69100/spatula_S13_yolo_format.zip"
BASE = "https://github.com/ultralytics/assets/releases/download/v8.4.0/yolo11n.pt"


def fetch(url, dest, digest):
    if not dest.is_file():
        with urllib.request.urlopen(url, timeout=180) as src, dest.open("wb") as out:
            shutil.copyfileobj(src, out)
    with dest.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != digest:
            raise ValueError(f"checksum: {dest}")


def prepare(work):
    archive = work / "s13.zip"
    fetch(DATA, archive, "057ef8f1734598a8479be16866516f20c8546adaf4c7728f2f30723ff10d93ce")
    fetch(BASE, work / "yolo11n.pt", "0ebbc80d4a7680d14987a577cd21342b65ecfd94632bd9a8da63ae6417644ee1")
    # Exclude pre-augmented copies. Split before applying training transforms.
    # Similar consecutive boards must not cross split boundaries.
    samples = []
    with zipfile.ZipFile(archive) as z:
        for name in sorted(z.namelist()):
            p = Path(name)
            if p.parent != Path("images") or p.suffix != ".jpg" or p.stem.count("_") != 1:
                continue
            raw = np.frombuffer(z.read(name), dtype=np.uint8)
            im = cv2.imdecode(raw, cv2.IMREAD_COLOR)
            h, w = im.shape[:2]
            thumb = cv2.resize(im[h//5:4*h//5, w//5:4*w//5], (96, 54), interpolation=cv2.INTER_AREA)
            labels = []
            for line in z.read(f"labels/{p.stem}.txt").decode().splitlines():
                _, cx, cy, bw, bh = map(float, line.split())
                x, y, r, b = max(0, cx-bw/2), max(0, cy-bh/2), min(1, cx+bw/2), min(1, cy+bh/2)
                if r > x and b > y:
                    labels.append(f"0 {(x+r)/2} {(y+b)/2} {r-x} {b-y}")
            if not labels:
                continue
            ids = {gid for _, _, _, small, gid in samples if cv2.absdiff(small, thumb).mean() < 8}
            gid = min(ids, default=len(samples))
            if len(ids) > 1:
                for s in samples:
                    if s[-1] in ids:
                        s[-1] = gid
            ratio = 768 / max(h, w)
            small = cv2.resize(im, (round(w*ratio), round(h*ratio)), interpolation=cv2.INTER_AREA)
            samples.append([p.stem, (w, h), (small, labels), thumb, gid])
    root = work / "board"
    if root.exists():
        raise FileExistsError("Use a fresh work directory to avoid mixing splits")
    rng = np.random.default_rng(2419)
    test = {s[-1] for s in samples if s[1] == (2560, 1440)}
    test = set(rng.permutation(sorted(test))[:9])
    val = set(rng.permutation(sorted({s[-1] for s in samples} - test))[:16])
    for split in ["train", "val", "test"]:
        (root / "images" / split).mkdir(parents=True)
        (root / "labels" / split).mkdir(parents=True)
    info = []
    for key, wh, (small, labels), _, gid in samples:
        split = "test" if gid in test else "val" if gid in val else "train"
        cv2.imwrite(str(root / "images" / split / f"{key}.jpg"), small, [cv2.IMWRITE_JPEG_QUALITY, 96])
        (root / "labels" / split / f"{key}.txt").write_text("\n".join(labels))
        info.append(dict(image=key, split=split, group=gid, size=wh, units=len(labels)))
    (root / "split.json").write_text(json.dumps(info, indent=2))
    (root / "board.yaml").write_text(f"path: {root.as_posix()}\ntrain: images/train\nval: images/val\ntest: images/test\nnames: [unit]\n")
    for split in ["train", "val", "test"]:
        subset = [i for i in info if i["split"] == split]
        print(split, len(subset), sum(s["units"] for s in subset), "boxes", sum(s["size"] == (2560, 1440) for s in subset), "native 2K")
    assert len(test) >= 5 and len(samples) > 120


def train(work, epochs):
    from ultralytics import YOLO
    import torch
    assert torch.cuda.is_available()
    model = YOLO(work / "yolo11n.pt")
    model.train(data=str(work / "board/board.yaml"), epochs=epochs, imgsz=512, batch=12,
                workers=0, device=0, cache="ram", project=str(work), name="board-run",
                seed=2419, patience=12, optimizer="AdamW", lr0=0.002, warmup_epochs=2,
                mosaic=0.45, close_mosaic=6, translate=0.08, scale=0.28, fliplr=0.4,
                amp=False, plots=False, verbose=False, save=True)
    best = YOLO(model.trainer.best)
    exported = best.export(format="onnx", imgsz=(288, 512), dynamic=False, opset=17, simplify=False, device="cpu")
    shutil.copyfile(exported, work / "board.onnx")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path, default=Path(".work/ml"))
    parser.add_argument("--epochs", type=int, default=40)
    parser.add_argument("--reuse-split", action="store_true")
    args = parser.parse_args()
    cv2.setNumThreads(2)
    base = args.work.resolve()
    base.mkdir(parents=True, exist_ok=True)
    if not args.reuse_split:
        prepare(base)
    train(base, args.epochs)
