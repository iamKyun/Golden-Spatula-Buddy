"""Offline PC shop-name experiments using only local fonts and the season list."""
import argparse
import hashlib
import json
import random
import re
from functools import lru_cache
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import torch
from torch import nn

from train_names import CHECK, FONTS, TRAIN, UNKNOWN

# Over-sample the smallest sizes. These bins refer to the font before the
# 128 × 32 crop is built, not to the pixel height of the application window.
HUD_HEIGHTS = (8, 9, 9, 10, 10, 10, 11, 11, 12, 13, 14, 15, 16, 16, 17, 19, 21, 24, 28, 31)
MASK_H, MASK_W = 32, 128


@lru_cache(maxsize=64)
def cached_font(family, size):
    return ImageFont.truetype(str(FONTS / family), size)


@lru_cache(maxsize=8192)
def draw(text, family, size, stroke):
    font = cached_font(family, size)
    im = Image.new("L", (640, 104))
    ImageDraw.Draw(im).text((4, 0), text, 255, font=font, stroke_width=stroke, stroke_fill=255)
    return np.asarray(im.crop(im.getbbox()))


def example(text, fonts, rng, height):
    family = rng.choice(fonts)
    size = rng.choice((24, 28, 31, 36, 40, 44))
    stroke = int(rng.random() < .19)
    a = draw(text, family, size, stroke)
    # Rasterise at the actual HUD height first. Simulate subpixel shifts on
    # a supersampled mask and an outline over a coloured card, then scale up
    # a second time like the native fast path.
    width = max(2, round(height * a.shape[1] / a.shape[0] * rng.uniform(.93, 1.08)))
    hi = cv2.resize(a, (width * 3, height * 3), interpolation=cv2.INTER_LINEAR)
    dx, dy = rng.randrange(3), rng.randrange(3)
    hi = cv2.copyMakeBorder(hi, dy + 3, 6 - dy, dx + 3, 6 - dx, cv2.BORDER_CONSTANT)
    mask = cv2.resize(hi, (width + 3, height + 3), interpolation=cv2.INTER_AREA)
    if rng.random() < .64:
        mask = cv2.GaussianBlur(mask, (3, 3), rng.uniform(.27, .75))
    bg = rng.randrange(18, 145)
    ink = cv2.convertScaleAbs(mask, alpha=(rng.randrange(230, 259) - bg) / 255., beta=bg)
    if rng.random() < .32:
        quality = rng.randrange(45, 95)
        buf = cv2.imencode(".jpg", ink, [cv2.IMWRITE_JPEG_QUALITY, quality])[1]
        ink = cv2.imdecode(buf, cv2.IMREAD_GRAYSCALE)
    threshold = max(bg + 22, min(196, int(ink.max()) - 16, rng.randrange(160, 184)))
    x, y, w, h = cv2.boundingRect((ink >= threshold).astype(np.uint8))
    out = np.zeros((MASK_H, MASK_W), np.uint8)
    if not w or not h:
        return out
    th = rng.choice((23, 24, 24, 24, 25, 26))
    tw = min(120, max(2, round(w / h * th * rng.uniform(.95, 1.05))))
    left, top = rng.randrange(2, 6), rng.randrange(2, 6)
    a = ink[y:y+h, x:x+w]
    if rng.random() < .62:
        resized = cv2.resize(a, (tw, th), interpolation=cv2.INTER_CUBIC)
        patch = resized >= min(200, 164 + bg // 3) + rng.randrange(-16, 13)
    else:
        patch = cv2.resize(a, (tw, th), interpolation=cv2.INTER_NEAREST) >= threshold
    out[top:top+th, left:left+tw] = patch
    return out


def samples(names, n, fonts, seed, device):
    rng = random.Random(seed)
    chars = "".join(names)
    rows = []
    for _ in range(n):
        for i, name in enumerate(names + [""] * 28):
            if not name:
                name = (rng.choice(UNKNOWN) if rng.random() < .4 else
                        "".join(rng.choices(chars, k=rng.randint(1, 5))))
                if name in names:
                    continue
            height = rng.choice(HUD_HEIGHTS)
            rows.append((example(name, fonts, rng, height), min(i, len(names)), height))
    x, y, heights = zip(*rows)
    return (torch.tensor(np.stack(x), device=device).unsqueeze(1),
            torch.tensor(y, device=device), torch.tensor(heights, device=device))


def model(classes):
    layers = []
    channels = [1, 20, 40, 64, 80]
    for a, b in zip(channels, channels[1:]):
        layers += [nn.Conv2d(a, b, 3, padding=1, bias=False), nn.BatchNorm2d(b), nn.ReLU(), nn.MaxPool2d(2)]
    stride = 2 ** (len(channels) - 1)
    features = channels[-1] * (MASK_H // stride) * (MASK_W // stride)
    return nn.Sequential(*layers, nn.Flatten(), nn.Dropout(.12), nn.Linear(features, classes + 1))


@torch.inference_mode()
def evaluate(net, val, classes):
    """Report raw confidence before native width, price and reread checks."""
    net.eval()
    x, ids, heights = val
    p, top = torch.cat([net(v.float()) for v in x.split(256)]).softmax(1).max(1)
    accepted = (p >= .995) & (top < classes)

    def group(g):
        return dict(known=int((g & (ids < classes)).sum()), other=int((g & (ids >= classes)).sum()),
                    correct=int((g & accepted & (top == ids)).sum()),
                    wrong=int((g & accepted & (top != ids)).sum()))

    return dict(small=group(heights <= 12), medium=group((heights > 12) & (heights <= 17)),
                large=group(heights > 17))


def season_labels(db):
    entries = []
    if (not isinstance(db, dict) or type(db.get("set")) is not int or db["set"] <= 0
            or not isinstance(db.get("heroes"), list)):
        raise ValueError("Missing season or shop roster")
    for hero in db["heroes"]:
        if not isinstance(hero, dict):
            raise ValueError("Invalid shop entry")
        key, name = hero.get("id"), hero.get("name")
        if (not isinstance(key, str) or not re.fullmatch(r"[1-9][0-9]*", key) or
                not isinstance(name, str) or not name.strip() or name.strip() != name):
            raise ValueError("Invalid shop ID or name")
        entries.append((key, name))
    if (len(entries) <= 30 or len(set(n for _, n in entries)) != len(entries)
            or len(set(i for i, _ in entries)) != len(entries)):
        raise ValueError("Expected distinct season IDs and names")
    return sorted(entries)


def output_directory(work, trial):
    if not re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}", trial):
        raise ValueError("Invalid trial name")
    root = work.resolve(strict=True) / "name-trials"
    root.mkdir(exist_ok=True)
    if root.resolve() != root:
        raise ValueError("Keep trials in the local workspace")
    path = root / trial
    path.mkdir(exist_ok=False)
    return path


@torch.inference_mode()
def verify_export(path, net, examples):
    import onnxruntime as ort

    config = ort.SessionOptions()
    config.intra_op_num_threads = config.inter_op_num_threads = 1
    session = ort.InferenceSession(str(path), config, providers=["CPUExecutionProvider"])
    smoke = examples[:128].cpu().float()
    expected = net(smoke).numpy()
    result = np.concatenate([session.run(["logits"], {"mask": x[None]})[0]
                             for x in smoke.numpy()])
    if not np.isfinite(result).all() or not np.allclose(result, expected, rtol=3e-4, atol=4e-4):
        raise ValueError("CPU and training outputs disagree")


def train(db, work, trial, device):
    entries = season_labels(db)
    if set(TRAIN).intersection(CHECK):
        raise ValueError("Keep evaluation font files out of training")
    if device == "auto":
        device = "cuda" if torch.cuda.is_available() else "cpu"
    for family in TRAIN + CHECK:
        cached_font(family, 24)
    path = output_directory(work, trial)
    seed = 54702
    torch.manual_seed(seed)
    cv2.setNumThreads(1)
    torch.set_num_threads(3)
    names = [n for _, n in entries]
    print("render", trial, len(names), device, flush=True)
    x, y, _ = samples(names, 448, TRAIN, seed, device)
    val = samples(names, 54, CHECK, seed + 1, device)
    net = model(len(names)).to(device)
    opt = torch.optim.AdamW(net.parameters(), lr=.0024)
    epochs = 40
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, epochs)
    print("train", len(y), "valid", len(val[1]), flush=True)
    for ep in range(epochs):
        net.train()
        for ix in torch.randperm(len(y), device=device).split(256):
            opt.zero_grad(set_to_none=True)
            loss = nn.functional.cross_entropy(net(x[ix].float()), y[ix])
            loss.backward()
            opt.step()
        sched.step()
        if (ep + 1) % 4 == 0:
            report = evaluate(net, val, len(names))
            print(ep + 1, json.dumps(report), flush=True)
    from safetensors.torch import save_file
    file = path / "names.onnx"
    save_file(net.cpu().eval().state_dict(), str(path / "names.safetensors"))
    torch.onnx.export(net.cpu().eval(), torch.zeros(1, 1, MASK_H, MASK_W), str(file),
                      input_names=["mask"], output_names=["logits"], opset_version=17, dynamo=False)
    # Re-open the exact graph with the CPU backend used by the app. A torch
    # report alone says nothing about whether the exported graph is usable.
    verify_export(file, net, val[0])
    meta = {"set": db["set"], "labels": entries, "sha256": hashlib.sha256(file.read_bytes()).hexdigest()}
    (path / "names.json").write_text(json.dumps(meta, ensure_ascii=False), encoding="utf-8")
    stats = {"synthetic": True, "train": len(y), "valid": len(val[1]), "epochs": epochs, "seed": seed,
             "train_fonts": TRAIN, "valid_fonts": CHECK, "scores": report}
    (path / "names-eval.json").write_text(json.dumps(stats, indent=2), encoding="utf-8")


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--library", type=Path, required=True)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--trial", required=True)
    p.add_argument("--device", choices=["auto", "cuda", "cpu"], default="auto")
    a = p.parse_args()
    train(json.loads(a.library.read_text(encoding="utf-8")), a.work, a.trial, a.device)
