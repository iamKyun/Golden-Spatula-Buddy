"""Build local, synthetic 2K panels for bench::archive_2k using cached S19 icons."""

import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

WORK = Path(__file__).resolve().parents[2] / ".work"
LIBRARY = WORK / "sync-test"
HEROES = ("4558", "1554", "1551", "1556", "3555", "4550", "4569", "5557")
GOLD = "#f5d596"


def panel(variant, names):
    frame = Image.new("RGB", (2560, 1440), "#0a1728")
    draw = ImageDraw.Draw(frame)

    def text(x, y, value, size=34, color="#ffffff"):
        draw.text((x, y), value, font=ImageFont.truetype("msyh.ttc", size), fill=color)

    draw.rounded_rectangle((138, 155, 2382, 1311), radius=30, fill="#132941",
                           outline="#977943", width=3)
    text(172, 48, "阵容详情", 44)
    text(1950, 50, "S16" if variant == "other" else "S19")
    text(258, 210, "阵容名称：爵士天使", 40, GOLD)
    text(1436, 211, "主C：凯尔", 35)
    text(264, 338, "成型阵容", 38, GOLD)
    for i, hero in enumerate(HEROES):
        x = 285 + i * 246
        with Image.open(LIBRARY / "img" / f"19-h{hero}.png") as image:
            icon = image.convert("RGB").resize((124, 124), Image.Resampling.LANCZOS)
        draw.rounded_rectangle((x - 4, 446, x + 127, 577), radius=8, fill="#e2b751")
        frame.paste(icon, (x, 450))
        if variant != "faces":
            text(x, 590, names[hero], 32)
    text(270, 775, "运营思路", 38, GOLD)
    text(270, 844, "前期用两星前排过渡，保留经济。")
    text(270, 901, "优先做凯尔的装备。")
    text(1290, 775, "搜牌节奏", 38, GOLD)
    text(1290, 844, "升八级再搜主力，血量低时提前启动。")
    if variant == "tips":
        text(270, 1045, "站位分析", 38, GOLD)
        text(270, 1120, "后排分散站位，避开对面的控制。")
    text(2000, 1215, "应用阵容", 33)
    frame.save(WORK / f"roster-{variant}.png")


if __name__ == "__main__":
    db = json.loads((LIBRARY / "library.json").read_text(encoding="utf-8"))
    if db["set"] != 19:
        raise ValueError("此测试需要 S19 的模拟阵容库")
    for sample in ("names", "faces", "other", "tips"):
        panel(sample, {h["id"]: h["name"] for h in db["heroes"]})
