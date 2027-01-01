"""Score annotated local events. Never read player profiles or live diagnostics.

--records accepts JSON (or '-' for stdin). Example of one annotated store
 {"schema":1,"builds":["1.3.5","1.4.0-local"],"events":[
   {"game":1,"id":7,"origin":"native","kind":"shop","at":100,"until":400,
    "accept":["mark:35"],"observed":{"1.3.5":[],"1.4.0-local":[[163,"mark:35"]]}}]}

Mark snapshots list every lit slot in order. Use a separate clear event from
shop change to actual removal of old marks. All times are milliseconds in the
same recording. Each action belongs to one event, including late arrivals.
An empty observation list is a measured miss. An empty accept list means silence.
Use null for insufficient evidence. --rounds runs three untimed local JS cases.
"""
import argparse
from collections import defaultdict
import json
from math import ceil
from pathlib import Path
import re
import subprocess
import sys

ORIGINS = ("native", "public", "replay", "scaled", "synthetic")
MODES = ("offline", "timeout", "stale", "online")
KINDS = {"shop": {"mark"}, "clear": {"withdraw"}, "switch": {"withdraw"},
         "buy": {"buy"}, "merge": {"merge"}, "swap": set(),
         "plan": {"buy", "level", "roll", "deploy", "hold", "stop"}}
FIELDS = {"game", "id", "origin", "kind", "at", "until", "accept", "observed"}
BUILD = re.compile(r"[0-9]{1,3}(?:[.][0-9]{1,3}){2}(?:-(?:alpha|beta|local|ai|rules|model)(?:[.][0-9]{1,4})?)?")
ACTION = re.compile(
    r"withdraw|hold|stop|request:[0-9]{1,6}|mark:[1-5]{1,5}|buy:[0-9]{1,6}(?::[1-5])?|"
    r"merge:[0-9]{1,6}:[23]|level:(?:[2-9]|10):[0-9]{1,6}|"
    r"roll:[0-9]{1,6}:[0-9]{1,2}:[0-9]{1,3}|deploy:[0-9]{1,6}:[1-9]:[1-4]:[1-7]")


def number(v):
    return type(v) is int and 0 <= v <= 86_400_000


def action(v):
    if not isinstance(v, str) or not ACTION.fullmatch(v):
        return False
    return not v.startswith("mark:") or v[5:] == "".join(sorted(set(v[5:])))


def unique_events(doc):
    if (not isinstance(doc, dict) or set(doc) != {"schema", "builds", "events"} or
            type(doc["schema"]) is not int or doc["schema"] != 1 or
            not isinstance(doc["events"], list) or not doc["events"]):
        raise ValueError("Expected schema 1, builds and a nonempty event list")
    builds = doc["builds"]
    if (not isinstance(builds, list) or not builds or
            not all(isinstance(v, str) and BUILD.fullmatch(v) for v in builds) or
            len(set(builds)) != len(builds)):
        raise ValueError("Use distinct numbered builds, baseline first")
    events, assigned = {}, {}
    for index, row in enumerate(doc["events"], 1):
        error = ValueError(f"Invalid anonymous event or inconsistent annotation at row {index}")
        if (not isinstance(row, dict) or set(row) - {"mode"} != FIELDS or
                not number(row["game"]) or not number(row["id"]) or
                row["origin"] not in ORIGINS or row.get("mode", "offline") not in MODES or
                not isinstance(row["kind"], str) or row["kind"] not in KINDS):
            raise error
        mode = row.get("mode", "offline")
        kind = row["kind"]
        untimed = row["at"] is None and row["until"] is None
        if untimed:
            if row["origin"] != "synthetic" or kind != "plan":
                raise error
        elif not number(row["at"]) or not number(row["until"]) or row["at"] >= row["until"]:
            raise error
        accept = row["accept"]
        if accept is not None:
            if (not isinstance(accept, list) or
                    any(not action(a) or a.split(":")[0] not in KINDS[kind] for a in accept)):
                raise error
            accept = sorted(set(accept))
        observed = row["observed"]
        if not isinstance(observed, dict) or set(observed) != set(builds):
            raise error
        key = row["game"], row["id"], mode
        truth = {**row, "accept": accept, "mode": mode}
        del truth["observed"]
        previous, observations = events.setdefault(key, (truth, {v: set() for v in builds}))
        if previous != truth:
            raise error
        for version, pairs in observed.items():
            if not isinstance(pairs, list):
                raise error
            for pair in pairs:
                if (not isinstance(pair, list) or len(pair) != 2 or not action(pair[1]) or
                        not (pair[0] is None if untimed else number(pair[0]))):
                    raise error
                if not untimed:
                    # IDs label opportunities, not actions. One observed event
                    # cannot make two stores look successful in the same run.
                    stamp = (row["origin"], mode, row["game"], version, *pair)
                    if assigned.setdefault(stamp, key) != key:
                        raise ValueError(f"Observation already assigned to another event at row {index}")
                observations[version].add(tuple(pair))
    return list(events.values())


def measure(event, observations):
    kind, accept = event["kind"], event["accept"]
    if accept is None:
        return None
    unseen = event["at"] is None
    start, end = (0, 1) if unseen else (event["at"], event["until"])
    first = None
    wrong = wrong_slot = roll = premature = False
    requests, confirmed = set(), set()
    for at, key in observations:
        at = 0 if unseen else at
        if key.startswith("request:"):
            requests.add(key)
            continue
        if key in accept and at >= start:
            if kind in ("buy", "merge"):
                confirmed.add((at, key))
            first = at if first is None else min(first, at)
            continue
        if key.startswith("mark:") and kind == "shop":
            # A verified subset is useful but cannot count as a full-store hit.
            if at >= start and any(set(key[5:]) < set(a[5:]) for a in accept):
                continue
            wrong_slot = key not in accept or wrong_slot
        premature |= at < start
        roll |= key.startswith("roll:")
        wrong = True
    timely = first is not None and first < end
    late = first is not None and first >= end
    repeated = len(confirmed) > 1
    return dict(required=bool(accept), correct=timely, late=late, missed=bool(accept) and first is None,
                repeated_confirmation=repeated, quiet=not accept and not wrong,
                false_confirmation=wrong and kind not in ("plan", "shop"),
                misleading=wrong and kind in ("plan", "shop") and bool(accept),
                disturbance=wrong and not accept, premature=premature,
                wrong_slot=wrong_slot, wrong_roll=roll, requests=len(requests),
                clean=timely and not wrong and not repeated, harm=wrong or repeated,
                latency_ms=first-start if first is not None and not unseen else None,
                remaining_ms=end-first if timely and kind == "shop" else None)


def distribution(values):
    values = sorted(v for v in values if v is not None)
    return {"n": len(values), **{f"p{p}": values[ceil(p * len(values) / 100) - 1] if values else None
                                for p in (50, 95)}}


def summary(results, baseline):
    valid = [(item, before) for item, before in zip(results, baseline) if item is not None]
    counts = {field: sum(item[field] for item, _ in valid)
              for field in ("required", "correct", "late", "missed", "false_confirmation",
                            "misleading", "disturbance", "premature", "wrong_slot", "wrong_roll",
                            "requests", "clean", "repeated_confirmation", "quiet")}
    return dict(events=len(results), excluded=len(results)-len(valid), **counts,
                clean_rate=counts["clean"]/counts["required"] if counts["required"] else None,
                timely_rate=counts["correct"]/counts["required"] if counts["required"] else None,
                latency_ms=distribution(item["latency_ms"] for item, _ in valid),
                remaining_ms=distribution(item["remaining_ms"] for item, _ in valid),
                recovered=sum(item["clean"] and not prev["clean"] for item, prev in valid),
                lost=sum(prev["clean"] and not item["clean"] for item, prev in valid),
                new_harm=sum(item["harm"] and not prev["harm"] for item, prev in valid),
                new_misleading=sum(item["misleading"] and not prev["misleading"] for item, prev in valid))


def score(doc):
    events = unique_events(doc)
    builds = doc["builds"]
    cohorts = defaultdict(list)
    for event, observations in events:
        cohorts[event["origin"], event["mode"], event["kind"]].append(
            (event, {v: measure(event, pairs) for v, pairs in observations.items()}))

    def compare(rows):
        baseline = [r[builds[0]] for _, r in rows]
        return {v: summary([r[v] for _, r in rows], baseline) for v in builds}

    groups = []
    for (origin, mode, kind), rows in sorted(cohorts.items()):
        group = dict(origin=origin, mode=mode, kind=kind, versions=compare(rows))
        if kind == "shop":
            spans = defaultdict(list)
            for event, results in rows:
                span = event["until"] - event["at"]
                name = "under_250" if span < 250 else "250_499" if span < 500 else "500_plus"
                spans[name].append((event, results))
            group["duration_ms"] = {name: compare(bucket) for name, bucket in sorted(spans.items())}
        groups.append(group)
    return dict(schema=1, baseline=builds[0], unique_events=len(events),
                duplicates=len(doc["events"])-len(events), groups=groups)


def rounds():
    # Only structural fields are extracted. A JS unit test is not a timing trace.
    script = r"""
const {turn}=require('./tests/rounds.cjs');
const level=turn('level'),pair=turn('pair'),buy=turn('buy');
function key(t){
  const p=t.pace, h=t.r.offer?.targets?.[0];
  if(h)return 'buy:'+h.heroId;
  if(p?.kind==='level'&&p.now&&p.fill)return ['level',p.level,p.fill].join(':');
  if(p?.kind==='roll')return ['roll',p.id,p.max,p.keep].join(':');
  return null;
}
console.log(JSON.stringify([level,pair,buy].map(key)));
"""
    root = Path(__file__).resolve().parents[2]
    build = json.loads((root / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["version"] + "-local"
    result = subprocess.run(["node", "-e", script], cwd=root, stdout=subprocess.PIPE,
                            check=True, timeout=60)
    actions = json.loads(result.stdout.splitlines()[-1])
    expected = ["level:9:5557", "roll:4569:2:54", "buy:4558"]
    if not isinstance(actions, list) or len(actions) != len(expected):
        raise ValueError("Missing synthetic decision")
    events = [dict(game=1, id=i, origin="synthetic", kind="plan", at=None, until=None,
                   accept=[key], observed={build: [] if actual is None else [[None, actual]]})
              for i, (key, actual) in enumerate(zip(expected, actions), 1)]
    return dict(schema=1, builds=[build], events=events)


def unique_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("Duplicate JSON field")
    return fields


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--records", help="local anonymous JSON or '-' for stdin")
    source.add_argument("--rounds", action="store_true", help="score the JS synthetic fixtures")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.rounds:
        doc = rounds()
    else:
        if args.records != "-" and args.out and Path(args.records).resolve() == args.out.resolve():
            parser.error("Keep the original input")
        data = sys.stdin.buffer.read() if args.records == "-" else Path(args.records).read_bytes()
        doc = json.loads(data.decode("utf-8-sig"), object_pairs_hook=unique_fields)
    result = json.dumps(score(doc), indent=2)
    if args.out:
        args.out.parent.mkdir(exist_ok=True, parents=True)
        args.out.write_text(result + "\n", encoding="utf-8")
    else:
        print(result)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error)) from error
