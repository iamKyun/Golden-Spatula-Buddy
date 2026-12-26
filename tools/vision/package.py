"""Build the optional S19 release asset from reviewed inputs, never the running app."""
import argparse
import hashlib
import json
import re
import shutil
import urllib.request
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

import onnx

from install_local import ORT_SHA, REC_SHA

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
VERSION = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf8"))["version"]
SOURCE = "ultralytics-8.4.260.tar.gz"
URL = ("https://files.pythonhosted.org/packages/b1/ca/806615b34a8a190306c627d82e56"
       "75c859bd42296735dd31d1e885c53d9e/" + SOURCE)
# Update explicitly after validating a new season, upstream release or training run.
REVIEWED = {
    "board.onnx": "e32bf493e6f23a27ddb14f064ee1cff8f24f0e50173373b6f5e675395639f4bb",
    "names.onnx": "f0983febad1131b450694b5bce5cb3b4230e13450f4aeb3c467e753ea893180f",
    "names.json": "41c0612b899da284dd4d5a27888eeed9a95537658abc7374cedd09f4381a5dd0",
    "best.pt": "b1c93681c021f3053a6f1e2d352e80e6d1150fd8d376c794156d5e1caee84a88",
    "onnxruntime.dll": ORT_SHA,
    "ch_PP-OCRv4_rec_infer.onnx": REC_SHA,
    "ThirdPartyNotices.txt": "e00f828e0a33de591a355ae6606d2625f5758da7d2c844db7821c9dd3e3647b6",
    "LICENSE": "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
    "Privacy.md": "bfb7712b075f3f07e3ebee5dc2a296d1de32dbf71ad28663f73d1538cb6c3b08",
    "ultralytics/LICENSE": "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0",
    SOURCE: "22cbcfc8f85eb2da92710e51b51ee98c470e16f2fe41c83b8ce404b55cdd6225",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def reviewed(path, key=None):
    data = path.read_bytes()
    if sha(data) != REVIEWED[key or path.name]:
        raise ValueError(f"Unreviewed input: {path.name}")
    return data


def clean_board(path):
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


def training_source(work):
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
    upstream = work / SOURCE
    if not upstream.is_file():
        with urllib.request.urlopen(URL, timeout=60) as src, upstream.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    files = {"source/board.safetensors": editable, "source/" + SOURCE: reviewed(upstream)}
    for name in ("train_board.py", "train_names.py", "eval_board.py", "install_local.py",
                 "package.py", "restore_board.py", "train.ps1", "requirements.txt", "PACK.md"):
        files["source/tools/vision/" + name] = (HERE / name).read_bytes().replace(b"\r\n", b"\n")
    return files


def build(work, output):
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
        "Apache-2.0.txt": (ROOT / "models/LICENSE-Apache-2.0.txt").read_bytes(),
        "MIT.txt": (ROOT / "LICENSE").read_bytes(),
        "README.md": (HERE / "PACK.md").read_bytes().replace(b"\r\n", b"\n"),
        **training_source(work),
    }
    season = json.loads(files["names.json"])["set"]
    readme = files["README.md"].decode()
    if not isinstance(season, int) or f" {VERSION} Windows x64" not in readme or f" · S{season}\n" not in readme:
        raise ValueError("Update PACK.md for the target version and season")
    for name, data in files.items():
        if not data or re.search(rb"(?i)[a-z]:[\\/](users|workspace|documents and settings)[\\/]|"
                                 rb"[\\/]\.work[\\/]ml[\\/]|sk-[a-zA-Z0-9]{24,}|github_pat_[a-zA-Z0-9_]{20,}", data):
            raise ValueError(f"Empty or private content in {name}")
    hashes = {key: sha(data) for key, data in files.items()}
    files["manifest.json"] = json.dumps(hashes, sort_keys=True, indent=2).encode()
    output.mkdir(parents=True, exist_ok=True)
    target = output / f"GoldenSpatulaBuddy-Vision-v{VERSION}-S{season}.zip"
    temp = target.with_suffix(".zip.new")
    with ZipFile(temp, "w") as z:
        for name, data in sorted(files.items()):
            item = ZipInfo("models/vision/" + name)
            item.create_system = 0
            z.writestr(item, data, compress_type=ZIP_DEFLATED, compresslevel=6)
    with ZipFile(temp) as z:
        if len(z.namelist()) != len(files) or any(
            z.read("models/vision/" + name) != data for name, data in files.items()
        ):
            raise ValueError("Release archive mismatch")
    temp.replace(target)
    line = f"{sha(target.read_bytes())}  {target.name}\n"
    target.with_suffix(".zip.sha256").write_bytes(line.encode("ascii"))
    print(line.strip(), len(files), "files")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path, default=ROOT / ".work/ml")
    args = parser.parse_args()
    build(args.work.resolve(), ROOT / "dist")
