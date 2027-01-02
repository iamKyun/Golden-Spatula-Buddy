"""Build the optional S19 release asset from reviewed inputs, never the running app."""
import argparse
import io
import json
import shutil
import urllib.request
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from classifiers import sha, verified_model
from register import MAX_ZIP, PINNED, ROOT as ZIP_ROOT, SOURCE_V2, UPSTREAM, V2, package_guide, source_path, validate_archive

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
VERSION = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf8"))["version"]
URL = ("https://files.pythonhosted.org/packages/b1/ca/806615b34a8a190306c627d82e56"
       "75c859bd42296735dd31d1e885c53d9e/" + UPSTREAM)
# Update explicitly after validating a new season, upstream release or training run.
REVIEWED = {
    "board.onnx": "e32bf493e6f23a27ddb14f064ee1cff8f24f0e50173373b6f5e675395639f4bb",
    "best.pt": "b1c93681c021f3053a6f1e2d352e80e6d1150fd8d376c794156d5e1caee84a88",
    "names.onnx": PINNED["names.onnx"],
    "names.json": PINNED["names.json"],
    "onnxruntime.dll": PINNED["onnxruntime.dll"],
    "ch_PP-OCRv4_rec_infer.onnx": PINNED["rec.onnx"],
    "ThirdPartyNotices.txt": PINNED["ORT-ThirdPartyNotices.txt"],
    "LICENSE": PINNED["ORT-LICENSE.txt"],
    "Privacy.md": PINNED["ORT-Privacy.md"],
    "ultralytics/LICENSE": PINNED["Ultralytics-AGPL-3.0.txt"],
    UPSTREAM: PINNED["source/" + UPSTREAM],
}


def reviewed(path, key=None):
    data = path.read_bytes()
    if sha(data) != REVIEWED[key or path.name]:
        raise ValueError(f"Unreviewed input: {path.name}")
    return data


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


def build(work, output, identity=None, augments=None, check_only=False):
    identity = identity or work / "identity"
    augments = augments or work / "augments"
    for path in (work, identity, augments):
        if not path.resolve().is_relative_to((ROOT / ".work").resolve()):
            raise ValueError("Vision packaging inputs must be inside .work")
    pkgs = work / "packages"
    ort = pkgs / "onnxruntime"
    files = {
        "board.onnx": clean_board(work / "board.onnx"),
        "names.onnx": reviewed(work / "names.onnx"),
        "names.json": reviewed(work / "names.json"),
        "rec.onnx": reviewed(pkgs / "rapidocr_onnxruntime/models/ch_PP-OCRv4_rec_infer.onnx"),
        "onnxruntime.dll": reviewed(ort / "capi/onnxruntime.dll"),
        "ORT-LICENSE.txt": reviewed(ort / "LICENSE"),
        "ORT-ThirdPartyNotices.txt": reviewed(ort / "ThirdPartyNotices.txt"),
        "ORT-Privacy.md": reviewed(ort / "Privacy.md"),
        "Ultralytics-AGPL-3.0.txt": reviewed(
            pkgs / "ultralytics-8.4.260.dist-info/licenses/LICENSE", "ultralytics/LICENSE"
        ),
        "Apache-2.0.txt": (ROOT / "models/LICENSE-Apache-2.0.txt").read_bytes().replace(b"\r\n", b"\n"),
        "MIT.txt": (ROOT / "LICENSE").read_bytes().replace(b"\r\n", b"\n"),
        "README.md": package_guide(VERSION),
        **verified_model("identity", identity),
        **verified_model("augments", augments),
        **training_source(work, check_only),
    }
    raw, fields = archive_bytes(files, VERSION)
    season = fields["set"]
    target = output / f"GoldenSpatulaBuddy-Vision-v{VERSION}-S{season}.zip"
    digest = sha(raw)
    line = f"{digest}  {target.name}\n"
    print("Validated Vision", fields, len(files) + 1, "files", len(raw), "bytes")
    if check_only:
        print("Check only:", line.strip())
        return
    output.mkdir(parents=True, exist_ok=True)
    temp = target.with_suffix(".zip.new")
    temp.write_bytes(raw)
    if sha(temp.read_bytes()) != digest:
        raise ValueError("Release archive mismatch")
    temp.replace(target)
    target.with_suffix(".zip.sha256").write_bytes(line.encode("ascii"))
    print(line.strip(), len(files) + 1, "files")


def archive_bytes(files, version):
    """Build and re-read the archive before any payload reaches dist."""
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
        raise ValueError("Vision archive exceeds the download limit")
    return raw, validate_archive(buf, season, version)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path, default=ROOT / ".work/ml")
    parser.add_argument("--identity", type=Path, help="Reviewed identity .pt, .json and .onnx directory")
    parser.add_argument("--augments", type=Path, help="Reviewed augments .pt, .json and .onnx directory")
    parser.add_argument("--check-only", action="store_true", help="Verify cached inputs and archive in memory")
    args = parser.parse_args()
    build(args.work.resolve(), ROOT / "dist", args.identity, args.augments, args.check_only)
