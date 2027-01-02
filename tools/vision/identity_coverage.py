"""Report where reviewed board/bench crops are missing, without publishing captures."""
import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from classifiers import check_labels
from eval_identity import active_spec, checked_spec, recording_groups

SPLITS = ("train", "valid", "test")
ZONES = ("f", "b")


def coverage(library, records, model_ids=None):
    roster = sorted([[str(h["id"]), h["name"]] for h in library["heroes"]])
    check_labels(roster)
    names = dict(roster)
    model = set(model_ids or [])
    if not names or not model.issubset(names):
        raise ValueError("Unknown model or empty season roster")
    groups = recording_groups(records)
    counts = Counter()
    simulated = Counter()
    sources = defaultdict(set)
    views = Counter()
    for row in records:
        key, split, zone = row["label"], row["split"], row["zone"]
        view = row.get("view", "unknown")
        if (key != "?" and key not in names) or split not in SPLITS or zone not in ZONES:
            raise ValueError("Unknown label, split or zone")
        if view not in ("own", "unknown", "opponent"):
            raise ValueError("Invalid board owner")
        if type(row.get("synthetic", False)) is not bool:
            raise ValueError("Invalid synthetic marker")
        if row.get("synthetic"):
            if split != "train" or view != "unknown" or key == "?" or "game" in row or "session" in row:
                raise ValueError("Simulated views are only for offline training")
            simulated[key] += 1
            continue
        views[view] += 1
        if view == "opponent":
            continue
        source = groups[row["source"].strip().casefold()]
        counts[key, split, zone] += 1
        sources[key, split, zone].add(source)

    def split_stats(key, split):
        field, bench = [sources[key, split, z] for z in ZONES]
        return {"field": counts[key, split, "f"], "bench": counts[key, split, "b"],
                "field_sources": len(field), "bench_sources": len(bench),
                "recordings": len(field | bench)}

    def hero(key):
        stats = {split: split_stats(key, split) for split in SPLITS}
        return {"id": key, "name": names[key], "synthetic": simulated[key],
                "model": None if model_ids is None else key in model,
                "gaps": [s + "/" + z for s in SPLITS for z in ZONES if not counts[key, s, z]],
                **stats}

    rows = [hero(key) for key in names]
    return {"set": library["set"], "heroes": len(names), "views": dict(views),
            "model_classes": None if model_ids is None else len(model),
            "synthetic_classes": len(simulated),
            "synthetic_only": sum(bool(r["synthetic"]) and not r["train"]["recordings"] for r in rows),
            "train_classes": sum(r["train"]["recordings"] > 0 for r in rows),
            "train_both_zones": sum(bool(r["train"]["field"] and r["train"]["bench"]) for r in rows),
            "all_splits_both_zones": sum(not r["gaps"] for r in rows),
            "unlabeled": {s: split_stats("?", s) for s in SPLITS}, "rows": rows}


def markdown(report):
    def safe(s):
        return " ".join(s.split()).replace("|", "｜").replace("<", "＜").replace(">", "＞")

    def cells(r):
        return [str(r["field"]), str(r["bench"]), str(r["recordings"])]

    lines = [
        f"# S{report['set']} 弈子身份样本覆盖",
        "",
        f"名录 {report['heroes']} 个，训练有正样本 {report['train_classes']} 个，"
        f"其中场上和备战席都有训练样本 {report['train_both_zones']} 个。"
        f"三组中都覆盖两个位置的有 {report['all_splits_both_zones']} 个。",
        "",
        f"模拟训练覆盖 {report['synthetic_classes']} 个，其中 {report['synthetic_only']} 个还没有真实训练裁片。"
        "模拟裁片在末列单独列出，不计入实战覆盖或录像数。",
        "",
        "只统计己方和视角未知的裁片。同场直播、同局和近重复画面关联的录像合并计数。数量不代表识别准确率。"
        "「未知」表示尚未确认的身份，不保证是空格或负样本。",
        "",
        "| 弈子 | 编号 | 已启用 | 训练场上 | 训练席 | 录像 | 验证场上 | 验证席 | 录像 | 测试场上 | 测试席 | 录像 | 模拟训练 |",
        "|---|---|---|" + "---:|" * 10,
    ]
    rows = sorted(report["rows"], key=lambda r: (r["train"]["recordings"], r["id"]))
    for row in rows + [dict(report["unlabeled"], name="未知", id="?", model=None)]:
        included = {None: "—", True: "是", False: "否"}[row["model"]]
        if row["id"] in report.get("withdrawn_ids", ()):
            included = "已停用"
        fields = [safe(row["name"]), row["id"], included]
        for split in SPLITS:
            fields.extend(cells(row[split]))
        fields.append(str(row.get("synthetic", 0)))
        lines.append("| " + " | ".join(fields) + " |")
    if "links" in report:
        links = report["links"]
        lines.extend(["", "## 重播核对", "",
                      f"有时间戳的录像 {links['timed_recordings']} 段，缺时间戳的真实裁片 {links['missing_time']} 张。"
                      f"发现 {len(links['leads'])} 对疑似重播，其中 {links['unlinked']} 对还没有关联。",
                      "下列序号从记录文件的第 1 条开始。请核对两处画面和时间线，未发现相似片段也不能证明对局独立。"])
        split_name = {"train": "训练", "valid": "验证", "test": "测试"}
        for pair in links["leads"]:
            first, last = pair["examples"]
            state = "已关联" if pair["linked"] else "待核对"
            where = " / ".join(split_name[k] for k in pair["splits"])
            lines.append(f"- {state} · {where} · "
                         f"第 {first[0]}、{first[1]} 条与第 {last[0]}、{last[1]} 条")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser()
    for arg in ("library", "records", "out"):
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--model", type=Path)
    args = parser.parse_args()
    from train_identity import dataset, read, write
    library = read(args.library)
    spec = active_spec(checked_spec(args.model, library))[0] if args.model else None
    # Use the trainer's checks for crop size and source, game and duplicate isolation.
    from identity_links import scan
    rows, images, _ = dataset(args.records, ["?"] + [str(h["id"]) for h in library["heroes"]])
    report = coverage(library, rows, spec["ids"] if spec else None)
    if spec:
        report["withdrawn_ids"] = spec["withdrawn_ids"]
    report["links"] = scan(rows, images)
    args.out.mkdir(parents=True, exist_ok=True)
    target = args.out / "coverage.json"
    if target.resolve() in (args.library.resolve(), args.records.resolve()):
        parser.error("Use a separate report directory")
    write(target, report)
    (args.out / "coverage.md").write_text(markdown(report), encoding="utf-8")
    summary = {k: v for k, v in report.items() if k not in ("unlabeled", "rows", "links")}
    print(json.dumps(dict(summary, unlinked=report["links"]["unlinked"])))


if __name__ == "__main__":
    main()
