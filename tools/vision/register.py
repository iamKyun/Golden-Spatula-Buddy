"""Register a verified GitHub Release asset in the auto-update catalog."""
import argparse
import hashlib
import json
import re
from pathlib import Path
from zipfile import ZipFile

from install_local import ORT_SHA

INDEX = Path(__file__).with_name("index.json")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def entry(path, revision):
    match = re.fullmatch(r"GoldenSpatulaBuddy-Vision-(v\d+\.\d+\.\d+)-S(\d+)\.zip", path.name)
    if not match or not 0 < path.stat().st_size <= 80 * 1024**2 or not 0 < revision < 2**32:
        raise ValueError("Invalid release filename, size or revision")
    tag, season = match.groups()
    digest = sha(path.read_bytes())
    checksum = path.with_suffix(".zip.sha256").read_text(encoding="ascii").split()
    if checksum != [digest, path.name]:
        raise ValueError("Check the downloaded ZIP and its SHA-256")
    with ZipFile(path) as z:
        root = "models/vision/"
        raw = z.read(root + "manifest.json")
        files = json.loads(raw)
        if files["onnxruntime.dll"] != ORT_SHA or len(files) + 1 != len(z.namelist()):
            raise ValueError("Unsupported runtime or file list")
        for name, checksum in files.items():
            if sha(z.read(root + name)) != checksum:
                raise ValueError(f"Mismatch in {name}")
        names = json.loads(z.read(root + "names.json"))
        labels = names["labels"]
        if (names["set"] != int(season) or labels != sorted(labels) or len(labels) <= 30
                or len({key for key, _ in labels}) != len(labels)
                or any(not re.fullmatch("[0-9]{1,12}", key) or not name.strip() for key, name in labels)):
            raise ValueError("Invalid season or roster")
        roster = sha(json.dumps(labels, ensure_ascii=False, separators=(",", ":")).encode())
    return dict(format=1, set=int(season), roster=roster, revision=revision, tag=tag,
                size=path.stat().st_size, sha256=digest, manifest=sha(raw))


def register(index, item):
    packs = index["packs"]
    for old in packs:
        if old == item:
            return
        if old["tag"] == item["tag"] and old["set"] == item["set"]:
            raise ValueError("Published asset already registered")
        if (all(old[k] == item[k] for k in ("format", "set", "roster"))
                and old["revision"] >= item["revision"]):
            raise ValueError("Use a higher revision for this roster")
    packs.append(item)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path)
    parser.add_argument("--revision", type=int, required=True)
    args = parser.parse_args()
    item = entry(args.archive, args.revision)
    catalog = json.loads(INDEX.read_text(encoding="utf8"))
    register(catalog, item)
    INDEX.write_text(json.dumps(catalog, indent=2) + "\n", encoding="utf8", newline="\n")
    print(item["tag"], "S" + str(item["set"]), "revision", item["revision"], item["sha256"])
