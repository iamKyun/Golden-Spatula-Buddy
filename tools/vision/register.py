"""Register a verified GitHub Release asset in the auto-update catalog."""
import argparse
import io
import json
import re
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from classifiers import EXTRAS, check_specs, checked, decode, fingerprint, sha
from install_local import ORT_SHA, REC_SHA

INDEX = Path(__file__).with_name("index.json")
HERE = Path(__file__).resolve().parent
ROOT = "models/vision/"
UPSTREAM = "ultralytics-8.4.260.tar.gz"
SOURCE_V1 = frozenset(("train_board.py", "train_names.py", "eval_board.py", "install_local.py",
                       "package.py", "restore_board.py", "train.ps1", "requirements.txt", "PACK.md"))
SOURCE_V2 = SOURCE_V1 | {"train_identity.py", "train_augments.py", "official_catalog.py",
                         "register.py", "classifiers.py", "eval_identity.py", "identity_coverage.py",
                         "identity_views.py", "identity_supplement.py", "identity_stability.py",
                         "identity_links.py", "season-rules.json"}
BASE = {
    "board.onnx", "names.onnx", "names.json", "rec.onnx", "onnxruntime.dll",
    "ORT-LICENSE.txt", "ORT-ThirdPartyNotices.txt", "ORT-Privacy.md",
    "Ultralytics-AGPL-3.0.txt", "Apache-2.0.txt", "MIT.txt", "README.md",
    "source/board.safetensors", "source/" + UPSTREAM,
}
V1 = BASE | {"source/tools/vision/" + name for name in SOURCE_V1}
V2 = BASE | EXTRAS | {"source/tools/vision/" + name for name in SOURCE_V2}
MAX_ZIP = 80 * 1024**2
PINNED = {
    "onnxruntime.dll": ORT_SHA,
    "rec.onnx": REC_SHA,
    "names.json": "41c0612b899da284dd4d5a27888eeed9a95537658abc7374cedd09f4381a5dd0",
    "names.onnx": "f0983febad1131b450694b5bce5cb3b4230e13450f4aeb3c467e753ea893180f",
    "board.onnx": "42a3ab2b7b91b813303f9285fbd87bfea4cd1d0f0aea2b4730d640af331f63b4",
    "source/board.safetensors": "3849796d20af052366879be9ae14adb70306b67cd8f19ebf23577309e4564bf0",
    "source/" + UPSTREAM: "22cbcfc8f85eb2da92710e51b51ee98c470e16f2fe41c83b8ce404b55cdd6225",
    "Apache-2.0.txt": "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    "MIT.txt": "e860ca38539572ee9cd8fd2fb1d58ff67ae0ca84d2f2a6937d30d38c6e6588f5",
    "ORT-LICENSE.txt": "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
    "ORT-Privacy.md": "bfb7712b075f3f07e3ebee5dc2a296d1de32dbf71ad28663f73d1538cb6c3b08",
    "ORT-ThirdPartyNotices.txt": "e00f828e0a33de591a355ae6606d2625f5758da7d2c844db7821c9dd3e3647b6",
    "Ultralytics-AGPL-3.0.txt": "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0",
}
PRIVATE = re.compile(rb"(?i)[a-z]:[\\/](users|workspace|documents and settings)[\\/]|"
                     rb"[\\/]\.work[\\/]ml[\\/]|sk-[a-zA-Z0-9]{24,}|github_pat_[a-zA-Z0-9_]{20,}")


def source_path(name):
    if name not in SOURCE_V2:
        raise ValueError("Unknown vision source")
    if name == "season-rules.json":
        canonical = HERE.parents[1] / "src-tauri" / name
        if canonical.is_file():
            return canonical
    return HERE / name


def package_guide(version):
    """Stamp the application version on the visible guide. Keep the original in source/."""
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Invalid application version")
    raw = (HERE / "PACK.md").read_bytes().replace(b"\r\n", b"\n")
    marker = "适用于金铲铲搭子 Windows x64".encode()
    if raw.count(marker) != 1:
        raise ValueError("Missing or repeated package header")
    return raw.replace(marker, f"适用于金铲铲搭子 {version} Windows x64".encode())


def validate_archive(archive, season, version):
    """Audit the exact release tree without extracting or importing archive code."""
    with ZipFile(archive) as z:
        names = z.namelist()
        if (len(names) != len(set(names)) or z.comment or any(not name.startswith(ROOT) for name in names)
                or sum(f.file_size for f in z.infolist()) > 128 * 1024**2):
            raise ValueError("Invalid archive entries")
        for f in z.infolist():
            if (not 0 < f.file_size <= 32 * 1024**2 or f.is_dir() or f.comment or f.extra
                    or f.orig_filename != f.filename
                    or (f.external_attr >> 16) & 0o170000 == 0o120000
                    or f.flag_bits & 1 or f.compress_type != ZIP_DEFLATED):
                raise ValueError("Unexpected ZIP entry metadata")
        tree = {name[len(ROOT):] for name in names}
        if tree not in (V1 | {"manifest.json"}, V2 | {"manifest.json"}):
            raise ValueError("Invalid Vision file list")
        fmt = 1 if tree == V1 | {"manifest.json"} else 2
        if z.getinfo(ROOT + "manifest.json").file_size > 128 * 1024:
            raise ValueError("Manifest too large")
        raw = z.read(ROOT + "manifest.json")
        hashes = decode(raw)
        if (set(hashes) != tree - {"manifest.json"} or
                json.dumps(hashes, sort_keys=True, indent=2).encode() != raw or
                any(hashes[name] != expected for name, expected in PINNED.items())):
            raise ValueError("Unexpected runtime, OCR or manifest")
        files = {}
        for name, checksum in hashes.items():
            data = z.read(ROOT + name)
            if sha(data) != checksum or PRIVATE.search(data):
                raise ValueError(f"Unverified or private file: {name}")
            if name in EXTRAS:
                checked(name, data)
                files[name] = data
            if name == "names.json":
                labels = decode(data)
            if name == "README.md":
                header = f"# 金铲铲搭子视觉增强包 · S{season}\n\n适用于金铲铲搭子 {version} Windows x64"
                if not data.startswith(header.encode()):
                    raise ValueError("Vision version or season mismatch")
            if fmt == 2 and name.startswith("source/tools/vision/"):
                expected = source_path(name.rsplit("/", 1)[1]).read_bytes().replace(b"\r\n", b"\n")
                if data != expected:
                    raise ValueError(f"Source differs from the release checkout: {name}")
        guide_hash = sha(package_guide(version)) if fmt == 2 else hashes["source/tools/vision/PACK.md"]
        if hashes["README.md"] != guide_hash:
            raise ValueError("Inconsistent package documentation")
        if (set(labels) != {"set", "labels"} or type(labels["set"]) is not int
                or labels["set"] != season or not isinstance(labels["labels"], list)
                or len(labels["labels"]) <= 30):
            raise ValueError("Invalid season or roster")
        fields = dict(format=fmt, set=season, roster=fingerprint(labels["labels"]), manifest=sha(raw))
        if fmt == 2:
            fields["augments"] = check_specs(files, labels)
        return fields


def entry(path, revision):
    part = r"(?:0|[1-9][0-9]{0,5})"
    match = re.fullmatch(rf"GoldenSpatulaBuddy-Vision-(v{part}\.{part}\.{part})-S([1-9][0-9]{{0,5}})\.zip", path.name)
    if (not match or not 0 < path.stat().st_size <= MAX_ZIP
            or type(revision) is not int or not 0 < revision < 2**32):
        raise ValueError("Invalid release filename, size or revision")
    tag, season = match.groups()
    data = path.read_bytes()
    digest = sha(data)
    sidecar = path.with_suffix(".zip.sha256")
    if sidecar.stat().st_size > 1024:
        raise ValueError("Unexpected checksum file size")
    checksum = sidecar.read_text(encoding="ascii").split()
    if checksum != [digest, path.name]:
        raise ValueError("Check the downloaded ZIP and its SHA-256")
    fields = validate_archive(io.BytesIO(data), int(season), tag[1:])
    return dict(**fields, revision=revision, tag=tag, size=len(data), sha256=digest)


def register(index, item):
    packs = index["packs"]
    for old in packs:
        if old == item:
            return
        if old["tag"] == item["tag"] and old["set"] == item["set"]:
            raise ValueError("Published asset already registered")
        if (all(old[k] == item[k] for k in ("set", "roster"))
                and old["revision"] >= item["revision"]):
            raise ValueError("Use a higher revision for this roster")
    if item["format"] != 2 or not re.fullmatch("[0-9a-f]{64}", item.get("augments", "")):
        raise ValueError("Only previously registered format 1 archives are supported")
    packs.append(item)


def main(argv=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path)
    parser.add_argument("--revision", type=int, required=True)
    parser.add_argument("--check-only", action="store_true", help="Validate without changing index.json")
    args = parser.parse_args(argv)
    item = entry(args.archive, args.revision)
    catalog = decode(INDEX.read_bytes())
    old_count = len(catalog["packs"])
    register(catalog, item)
    if not args.check_only and len(catalog["packs"]) != old_count:
        tmp = INDEX.with_suffix(".json.new")
        payload = (json.dumps(catalog, indent=2) + "\n").encode()
        if len(payload) > 128 * 1024:
            raise ValueError("Vision index exceeds the download limit")
        tmp.write_bytes(payload)
        tmp.replace(INDEX)
    print(json.dumps(item, indent=2))


if __name__ == "__main__":
    main()
