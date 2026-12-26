"""Install only into the local model directory. No package or user-data changes."""
import argparse
import hashlib
import json
import shutil
from pathlib import Path

ORT_SHA = "c7151fd9844ad7c7d18525f1177e9ef62d91e4a6ac3583d0be700554a2b2b1d6"
REC_SHA = "48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b"


def install(work, target):
    pkgs = work / "packages"
    files = {
        "onnxruntime.dll": pkgs / "onnxruntime/capi/onnxruntime.dll",
        "rec.onnx": pkgs / "rapidocr_onnxruntime/models/ch_PP-OCRv4_rec_infer.onnx",
        "board.onnx": work / "board.onnx",
        "names.json": work / "names.json",
        "names.onnx": work / "names.onnx",
        "ORT-LICENSE.txt": pkgs / "onnxruntime/LICENSE",
        "Ultralytics-AGPL-3.0.txt": pkgs / "ultralytics-8.4.260.dist-info/licenses/LICENSE",
        "Apache-2.0.txt": Path(__file__).resolve().parents[2] / "models/LICENSE-Apache-2.0.txt",
    }
    hashes = {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in files.items()}
    if hashes["onnxruntime.dll"] != ORT_SHA or hashes["rec.onnx"] != REC_SHA:
        raise ValueError("Unexpected runtime or OCR model. Check pinned wheels.")
    target.mkdir(parents=True, exist_ok=True)
    for name, path in files.items():
        tmp = target / (name + ".tmp")
        shutil.copyfile(path, tmp)
        if hashlib.sha256(tmp.read_bytes()).hexdigest() != hashes[name]:
            raise OSError(name)
        tmp.replace(target / name)
    tmp = target / "manifest.tmp"
    tmp.write_text(json.dumps(hashes, indent=2))
    tmp.replace(target / "manifest.json")
    print(target.resolve())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", type=Path, default=".work/ml")
    parser.add_argument("--target", type=Path, default="GoldenSpatulaBuddy/models/vision")
    args = parser.parse_args()
    install(args.work, args.target)
