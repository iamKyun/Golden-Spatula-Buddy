"""Prepare a local, review-only candidate for models/builtin from verified inputs."""
import argparse
import io
import json
import re
import shutil
import tempfile
import urllib.request
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from classifiers import decode, sha, verified_model
from register import (BUILTIN_SHOP, MAX_ZIP, PINNED, ROOT as ZIP_ROOT, SOURCE_V2, UPSTREAM, V2,
                      package_guide, source_path, validate_archive)
from shop_weights import verify_shop_bytes

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
VERSION = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf8"))["version"]
URL = ("https://files.pythonhosted.org/packages/b1/ca/806615b34a8a190306c627d82e56"
       "75c859bd42296735dd31d1e885c53d9e/" + UPSTREAM)
# Update explicitly after validating a new season, upstream release or training run.
REVIEWED = {
    "board.onnx": "e32bf493e6f23a27ddb14f064ee1cff8f24f0e50173373b6f5e675395639f4bb",
    "best.pt": "b1c93681c021f3053a6f1e2d352e80e6d1150fd8d376c794156d5e1caee84a88",
    **BUILTIN_SHOP,
    "trial/names.json": "c348ba2126190393aca1fbc4a72af41575c56bf46a89a717d9307d5ebb095a7a",
    "names.json": PINNED["names.json"],
    "onnxruntime.dll": PINNED["onnxruntime.dll"],
    "ch_PP-OCRv4_rec_infer.onnx": PINNED["rec.onnx"],
    "ThirdPartyNotices.txt": PINNED["ORT-ThirdPartyNotices.txt"],
    "LICENSE": PINNED["ORT-LICENSE.txt"],
    "MIT.txt": PINNED["MIT.txt"],
    "Privacy.md": PINNED["ORT-Privacy.md"],
    "ultralytics/LICENSE": PINNED["Ultralytics-AGPL-3.0.txt"],
    UPSTREAM: PINNED["source/" + UPSTREAM],
}


def reviewed(path, key=None):
    data = path.read_bytes()
    if sha(data) != REVIEWED[key or path.name]:
        raise ValueError(f"Unreviewed input: {path.name}")
    return data


def shop_files(folder):
    """Review the training export but keep the application's exact, minimal roster."""
    for name in ("names.json", "names.onnx", "names.safetensors"):
        path = folder / name
        limit = 64 * 1024 if name.endswith(".json") else 32 * 1024**2
        if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size < limit:
            raise ValueError(f"Missing or invalid shop model input: {name}")
    roster = reviewed(ROOT / "models/builtin/names.json")
    trial = decode(reviewed(folder / "names.json", "trial/names.json"))
    graph = reviewed(folder / "names.onnx")
    weights = reviewed(folder / "names.safetensors", "source/names.safetensors")
    if type(trial.get("set")) is not int or trial != {**decode(roster), "sha256": sha(graph)}:
        raise ValueError("Shop training labels or ONNX digest differ from the reviewed roster")
    return {"names.json": roster, "names.onnx": graph,
            "source/names.safetensors": verify_shop_bytes(graph, weights, len(trial["labels"]))}


def clean_board(path):
    import onnx

    board = onnx.load_model_from_string(reviewed(path))
    graph = board.graph.SerializeToString()
    for item in board.metadata_props:
        if item.key == "description":
            item.value = "Golden Spatula Buddy - YOLO11n, one class (unit), S13 fine-tune"
    onnx.checker.check_model(board)
    result = board.SerializeToString()
    if onnx.load_model_from_string(result).graph.SerializeToString() != graph:
        raise ValueError("Model graph changed")
    return result


def training_source(work, offline):
    import torch
    from safetensors.torch import save
    from ultralytics import YOLO
    from restore_board import restore_board

    weights = work / "board-run/weights/best.pt"
    reviewed(weights)
    model = YOLO(str(weights)).model
    # Ship the tensor state, without pickled Python objects, local paths or training history.
    tensors = {name: value.cpu().contiguous() for name, value in model.state_dict().items()}
    editable = save(tensors)
    restored = restore_board(editable).state_dict()
    if tensors.keys() != restored.keys() or any(not torch.equal(t, restored[k]) for k, t in tensors.items()):
        raise ValueError("Editable detector weights changed")
    upstream = work / UPSTREAM
    if not upstream.is_file():
        if offline:
            raise ValueError(f"Missing reviewed offline source: {UPSTREAM}")
        temporary = upstream.with_suffix(".gz.new")
        with urllib.request.urlopen(URL, timeout=60) as src, temporary.open("wb") as dst:
            shutil.copyfileobj(src, dst)
        reviewed(temporary, UPSTREAM)
        temporary.replace(upstream)
    files = {"source/board.safetensors": editable, "source/" + UPSTREAM: reviewed(upstream)}
    for name in SOURCE_V2:
        source = source_path(name)
        files["source/tools/vision/" + name] = source.read_bytes().replace(b"\r\n", b"\n")
    return files


def build(work, identity=None, augments=None, check_only=False, names=None):
    identity = identity or work / "identity"
    augments = augments or work / "augments"
    names = names or work / "name-trials/hud-lowres01"
    for path in (work, identity, augments, names):
        if not path.resolve().is_relative_to((ROOT / ".work").resolve()):
            raise ValueError("Vision packaging inputs must be inside .work")
    pkgs = work / "packages"
    ort = pkgs / "onnxruntime"
    files = {
        "board.onnx": clean_board(work / "board.onnx"),
        **shop_files(names),
        "rec.onnx": reviewed(pkgs / "rapidocr_onnxruntime/models/ch_PP-OCRv4_rec_infer.onnx"),
        "onnxruntime.dll": reviewed(ort / "capi/onnxruntime.dll"),
        "ORT-LICENSE.txt": reviewed(ort / "LICENSE"),
        "ORT-ThirdPartyNotices.txt": reviewed(ort / "ThirdPartyNotices.txt"),
        "ORT-Privacy.md": reviewed(ort / "Privacy.md"),
        "Ultralytics-AGPL-3.0.txt": reviewed(
            pkgs / "ultralytics-8.4.260.dist-info/licenses/LICENSE", "ultralytics/LICENSE"
        ),
        "Apache-2.0.txt": (ROOT / "models/LICENSE-Apache-2.0.txt").read_bytes().replace(b"\r\n", b"\n"),
        "MIT.txt": reviewed(ROOT / "models/builtin/MIT.txt"),
        "README.md": package_guide(VERSION),
        **verified_model("identity", identity),
        **verified_model("augments", augments),
        **training_source(work, check_only),
    }
    payload = builtin_files(files, VERSION)
    print("内置模型已核验", len(payload), "个文件", sha(payload["manifest.json"]))
    if not check_only:
        print("仅供审核，未替换应用或仓库中的模型", write_candidate(payload))


def builtin_files(files, version):
    # Reuse the full audit of inputs, source files, editable weights and labels.
    # The intermediate archive never leaves memory.
    archive_bytes(files, version)
    aliases = {"ORT-ThirdPartyNotices.txt": "ORT-Notices.txt",
               "Ultralytics-AGPL-3.0.txt": "AGPL-3.0.txt"}
    payload = {aliases.get(k, k): v for k, v in files.items() if not k.startswith("source/")}
    # The built-in directory is shared across application patch releases.
    # Keep the verified, season-specific guide without an outdated app version.
    payload["README.md"] = files["source/tools/vision/PACK.md"]
    sources = sorted(k for k in files if k.startswith("source/"))
    if sum(len(files[k]) for k in sources) > MAX_ZIP:
        raise ValueError("Built-in model sources exceed the reader limit")
    buf = io.BytesIO()
    with ZipFile(buf, "w") as z:
        for name in sources:
            z.writestr(ZipInfo(name), files[name], compress_type=ZIP_DEFLATED, compresslevel=9)
    with ZipFile(buf) as z:
        if z.namelist() != sources or any(z.read(k) != files[k] for k in sources):
            raise ValueError("Built-in model source archive mismatch")
    payload["source.zip"] = buf.getvalue()
    manifest = {k: sha(v) for k, v in payload.items()}
    payload["manifest.json"] = (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode()
    validate_builtin(payload)
    return payload


def validate_builtin(payload):
    # Match the installer exactly. Never take output paths from training metadata.
    fixtures = (ROOT / "tools/fixtures.ps1").read_text(encoding="utf8")
    block = re.search(r"^function Get-BuddyBuiltinNames\s*\{([^}]+)\}", fixtures, re.M)
    allowed = re.findall(r"'([a-zA-Z0-9._-]+)'", block[1]) if block else []
    if (sorted(payload) != sorted(allowed) or not allowed
            or any(name in (".", "..") or len(name) > 16 or not 0 < len(data) <= 32 * 1024**2
                   for name, data in payload.items())):
        raise ValueError("Files do not match the application model allowlist")
    expected = {k: sha(v) for k, v in payload.items() if k != "manifest.json"}
    if json.loads(payload["manifest.json"]) != expected:
        raise ValueError("Built-in model manifest mismatch")


def write_candidate(payload):
    validate_builtin(payload)
    root = ROOT / ".work/vision-candidates"
    if root.resolve() != root:
        raise ValueError("Expected a local candidate directory")
    root.mkdir(parents=True, exist_ok=True)
    target = Path(tempfile.mkdtemp(prefix="review-", dir=root)) / "models/builtin"
    target.mkdir(parents=True)
    # Write the manifest last. A failed build cannot appear to be a complete candidate.
    for name in sorted(payload, key=lambda k: k == "manifest.json"):
        file = target / name
        with file.open("xb") as out:
            out.write(payload[name])
        if file.read_bytes() != payload[name]:
            raise ValueError(f"Candidate write mismatch: {name}")
    return target


def archive_bytes(files, version):
    """Audit the unflattened payload in memory before preparing a candidate."""
    if set(files) != V2:
        raise ValueError("Missing or unexpected Vision v2 component")
    season = json.loads(files["names.json"])["set"]
    hashes = {key: sha(data) for key, data in files.items()}
    entries = {**files, "manifest.json": json.dumps(hashes, sort_keys=True, indent=2).encode()}
    buf = io.BytesIO()
    with ZipFile(buf, "w") as z:
        for name, data in sorted(entries.items()):
            item = ZipInfo(ZIP_ROOT + name)
            item.create_system = 0
            z.writestr(item, data, compress_type=ZIP_DEFLATED, compresslevel=6)
    raw = buf.getvalue()
    if len(raw) > MAX_ZIP:
        raise ValueError("Vision audit archive exceeds the size limit")
    return raw, validate_archive(buf, season, version)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path, default=ROOT / ".work/ml")
    parser.add_argument("--identity", type=Path, help="Reviewed identity .pt, .json and .onnx directory")
    parser.add_argument("--augments", type=Path, help="Reviewed augments .pt, .json and .onnx directory")
    parser.add_argument("--names", type=Path, help="Reviewed shop-name .safetensors, .json and .onnx directory")
    parser.add_argument("--check-only", action="store_true", help="Verify cached inputs and archive in memory")
    args = parser.parse_args()
    build(args.work.resolve(), args.identity, args.augments, args.check_only, names=args.names)
