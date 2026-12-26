"""Train a small shop-name recognizer from the synced season and rendered text."""
import argparse
import json
import os
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageFont, ImageDraw
import torch
from torch import nn

FONTS = Path(os.environ["WINDIR"]) / "Fonts"
TRAIN = ["msyh.ttc", "msyhbd.ttc", "Dengb.ttf", "simhei.ttf"]
CHECK = ["Deng.ttf", "msyhl.ttc"]
UNKNOWN = "升级 刷新 锁定 购买 出售 经验 商店 备战 金币 剩余 关闭 星级 试炼 法师 斗士 护卫 刺客 赛季 奖励 回合 商品 敌方 强化 任务 等级 胜利 失败 装备 确定 卡牌 商城 阵容 0123 1234 4 5 0 3 6 7 8 9".split()


def sample(text, font, rng):
    im = Image.new("L", (440, 80))
    ImageDraw.Draw(im).text((4, 0), text, 255, font=font, stroke_width=int(rng.random() < .15), stroke_fill=255)
    a = np.asarray(im)
    a = cv2.GaussianBlur(a, (5, 5), rng.uniform(.15, 1.2))
    _, mask = cv2.threshold(a, int(rng.integers(67, 188)), 255, cv2.THRESH_BINARY)
    x, y, w, h = cv2.boundingRect(mask)
    out = np.zeros((32, 128), np.uint8)
    if not w or not h:
        return out
    th = int(rng.integers(23, 27))
    tw = min(120, max(2, round(w / h * th * rng.uniform(.90, 1.09))))
    left, top = rng.integers(2, 6, size=2)
    out[top:top+th, left:left+tw] = cv2.resize(mask[y:y+h, x:x+w], (tw, th), interpolation=cv2.INTER_NEAREST)
    return out


def generate(names, count, fonts, rng):
    fonts = [ImageFont.truetype(str(FONTS / f), size) for f in fonts for size in (21, 24, 27, 29, 32, 35, 38, 41)]
    chars = list("".join(names))
    x, y = [], []
    for _ in range(count):
        for i, name in enumerate(names + [""] * 18):
            if not name:
                name = rng.choice(UNKNOWN) if rng.random() < .5 else "".join(rng.choice(chars, size=int(rng.integers(2, 5))))
                if name in names:
                    continue
            x.append(sample(name, fonts[int(rng.integers(len(fonts)))], rng))
            y.append(min(i, len(names)))
    return torch.tensor(np.stack(x), device="cuda").unsqueeze(1), torch.tensor(y, device="cuda")


def train(db, work, epochs):
    torch.manual_seed(1942)
    rng = np.random.default_rng(1942)
    cv2.setNumThreads(1)
    entries = sorted([(str(h["id"]), h["name"]) for h in db["heroes"]])
    assert len(entries) == len(set(n for _, n in entries)) > 30
    names = [n for _, n in entries]
    x, y = generate(names, 96, TRAIN, rng)
    val, labels = generate(names, 16, CHECK, rng)
    print("train", len(y), "held-out", len(labels), "classes", len(entries) + 1)
    layers = []
    for a, b in [(1, 16), (16, 32), (32, 48), (48, 64)]:
        layers += [nn.Conv2d(a, b, 3, padding=1, bias=False), nn.BatchNorm2d(b), nn.ReLU(), nn.MaxPool2d(2)]
    model = nn.Sequential(*layers, nn.Flatten(), nn.Dropout(.18), nn.Linear(1024, len(entries)+1)).cuda()
    opt = torch.optim.AdamW(model.parameters(), lr=.002)
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, epochs)
    for ep in range(epochs):
        model.train()
        for ix in torch.randperm(len(y), device="cuda").split(128):
            opt.zero_grad(set_to_none=True)
            loss = nn.functional.cross_entropy(model(x[ix].float() / 255), y[ix])
            loss.backward()
            opt.step()
        sched.step()
        model.eval()
        with torch.inference_mode():
            score, pred = torch.cat([model(v.float() / 255) for v in val.split(128)]).softmax(1).max(1)
            eligible = labels < len(entries)
            ok = (pred == labels)
            accepted = (pred < len(entries)) & (score >= .995)
            report = dict(known=int(eligible.sum()), correct=int((ok & eligible).sum()),
                          accepted=int(accepted.sum()), false_accepts=int((accepted & ~ok).sum()),
                          unknown=int((~eligible).sum()), train=len(y), test=len(labels))
            print(ep+1, report)
    (work / "names-eval.json").write_text(json.dumps(report))
    (work / "names.json").write_text(json.dumps({"set": db["set"], "labels": entries}, ensure_ascii=False), encoding="utf8")
    torch.onnx.export(model.cpu(), torch.zeros(1, 1, 32, 128), str(work / "names.onnx"),
                      input_names=["mask"], output_names=["logits"], opset_version=17, dynamo=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--library", default="GoldenSpatulaBuddy/data/library.json", type=Path)
    parser.add_argument("--work", default=".work/ml", type=Path)
    parser.add_argument("--epochs", default=24, type=int)
    args = parser.parse_args()
    train(json.loads(args.library.read_text(encoding="utf8")), args.work, args.epochs)
