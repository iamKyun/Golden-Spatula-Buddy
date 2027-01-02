"""Offline regression for application model candidates and frozen legacy archives.

Run with python -B tools/vision/test_package.py -v. No ML environment, model
downloads, user directory, training corpus or changes to index.json needed.
"""
import ast
import io
import json
from contextlib import redirect_stdout
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZIP_DEFLATED, ZipFile

import classifiers
import package
import register


def encode(value):
    return json.dumps(value, ensure_ascii=False).encode()


def fixture_archive(files):
    """Deliberately bypass the publisher to build negative test fixtures."""
    out = io.BytesIO()
    hashes = {k: register.sha(v) for k, v in files.items()}
    with ZipFile(out, "w", compression=ZIP_DEFLATED) as z:
        for name, value in files.items():
            z.writestr(register.ROOT + name, value)
        z.writestr(register.ROOT + "manifest.json", json.dumps(hashes, sort_keys=True, indent=2))
    return out.getvalue()


class VisionTests(unittest.TestCase):
    def setUp(self):
        work = package.ROOT / ".work/temp"
        work.mkdir(parents=True, exist_ok=True)
        tmp = tempfile.TemporaryDirectory(dir=work)
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        labels = [[str(i), f"弈子{i}"] for i in range(1000, 1040)]
        self.names = dict(set=19, labels=labels)
        self.files = {name: name.encode() for name in register.V2}
        for script in register.SOURCE_V2:
            path = register.source_path(script)
            self.files["source/tools/vision/" + script] = path.read_bytes().replace(b"\r\n", b"\n")
        self.version = package.VERSION
        self.files["README.md"] = register.package_guide(self.version)
        self.files["names.json"] = encode(self.names)
        self.files["identity.json"] = encode(dict(
            format=1, set=19, roster=labels, ids=["1000", "1020"], threshold=.95,
            sha256=register.sha(self.files["identity.onnx"])))
        self.files["augments.json"] = encode(dict(
            format=1, set=19, groups=[[["10", "甲"], ["3", "丙"]], [["2", "乙"]]], threshold=.99,
            sha256=register.sha(self.files["augments.onnx"])))
        self.pin(register.PINNED, register.PINNED)
        self.pin(classifiers.REVIEWED, register.EXTRAS)

    def pin(self, target, keys):
        mocked = patch.dict(target, {name: register.sha(self.files[name]) for name in keys})
        mocked.start()
        self.addCleanup(mocked.stop)

    def write(self, version, raw):
        path = self.folder / f"GoldenSpatulaBuddy-Vision-v{version}-S19.zip"
        path.write_bytes(raw)
        path.with_suffix(".zip.sha256").write_text(register.sha(raw) + "  " + path.name + "\n", encoding="ascii")
        return path

    def test_exact_v2_file_list_fingerprints_and_deterministic_zip(self):
        raw, fields = package.archive_bytes(self.files, self.version)
        again, _ = package.archive_bytes(dict(reversed(self.files.items())), self.version)
        self.assertEqual(raw, again)
        row = register.entry(self.write(self.version, raw), 2)
        self.assertEqual(row["format"], 2)
        self.assertEqual(row["manifest"], fields["manifest"])
        self.assertEqual(row["augments"], register.sha('[["10","甲"],["2","乙"],["3","丙"]]'.encode()))
        self.assertEqual(row["roster"], classifiers.fingerprint(self.names["labels"]))
        self.assertEqual(len(register.V2), 41)
        self.assertIn("source/tools/vision/season-rules.json", register.V2)
        for script in ("identity_views.py", "identity_coverage.py", "eval_identity.py", "identity_supplement.py"):
            self.assertIn("source/tools/vision/" + script, register.V2)
        self.assertTrue({"identity.json", "augments.onnx", "source/identity.safetensors",
                         "source/augments.safetensors", "source/tools/vision/train_augments.py"} <= register.V2)
        self.assertFalse(any(name.endswith((".pt", ".png", ".jpg", ".npz")) for name in register.V2))

    def test_packaged_python_tools_include_local_imports(self):
        # Check lazy imports as well. Loading a model alone never exercises
        # dependencies used only by coverage reports or training options.
        here = Path(__file__).parent
        local = {p.stem for p in here.glob("*.py")}
        for source in sorted(register.SOURCE_V2):
            if not source.endswith(".py"):
                continue
            tree = ast.parse((here / source).read_text(encoding="utf-8"))
            modules = {n.module for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)}
            modules.update(a.name for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names)
            for name in sorted(local & modules):
                with self.subTest(script=source, dependency=name):
                    self.assertIn(name + ".py", register.SOURCE_V2)

    def test_guide_version_follows_build_and_content_is_still_checked(self):
        for version in ("1.4.1", "2.0.0"):
            guide = register.package_guide(version)
            self.assertIn(f"{version} Windows x64".encode(), guide)
            package.archive_bytes({**self.files, "README.md": guide}, version)
            with self.assertRaises(ValueError):
                package.archive_bytes({**self.files, "README.md": guide + b"changed"}, version)
        with self.assertRaises(ValueError):
            register.package_guide("dev")

    def test_old_read_only_archive_and_index_compatibility(self):
        v1 = {k: self.files[k] for k in register.V1}
        v1["README.md"] = v1["source/tools/vision/PACK.md"] = self.files["README.md"].replace(
            self.version.encode(), b"1.1.0").replace("内置识别模型".encode(), "视觉增强包".encode())
        old = register.entry(self.write("1.1.0", fixture_archive(v1)), 1)
        self.assertEqual(old["format"], 1)
        self.assertNotIn("augments", old)
        index = {"packs": [old]}
        register.register(index, old)
        with self.assertRaises(ValueError):
            register.register({"packs": []}, old)
        with self.assertRaises(ValueError):
            package.archive_bytes(v1, self.version)
        raw, _ = package.archive_bytes(self.files, self.version)
        new = register.entry(self.write(self.version, raw), 2)
        with self.assertRaises(ValueError):
            register.register(index, new)
        self.assertEqual(index, {"packs": [old]})

    def test_registration_is_read_only_in_both_modes(self):
        index = self.folder / "index.json"
        raw, _ = package.archive_bytes(self.files, self.version)
        path = self.write(self.version, raw)
        argv = [str(path), "--revision", "2"]
        initial = b'{"packs":[]}\\n'
        index.write_bytes(initial)
        with patch.object(register, "INDEX", index), redirect_stdout(io.StringIO()):
            for args in (argv, argv + ["--check-only"]):
                with self.assertRaises(ValueError):
                    register.main(args)
                self.assertEqual(index.read_bytes(), initial)
                self.assertFalse(index.with_suffix(".json.new").exists())

    def test_classifier_license_is_independent_of_application_license(self):
        source = package.ROOT / "models/builtin/MIT.txt"
        self.assertTrue(package.reviewed(source).startswith(b"MIT License\n"))
        with self.assertRaisesRegex(ValueError, "Unreviewed input"):
            package.reviewed(package.ROOT / "LICENSE", "MIT.txt")

    def test_flat_builtin_candidate_and_source_allowlist(self):
        files = package.builtin_files(self.files, self.version)
        self.assertEqual(len(files), 18)
        self.assertEqual(files, package.builtin_files(dict(reversed(self.files.items())), self.version))
        self.assertTrue({"ORT-Notices.txt", "AGPL-3.0.txt"} <= set(files))
        self.assertEqual(json.loads(files["manifest.json"]), {
            k: register.sha(v) for k, v in files.items() if k != "manifest.json"})
        with ZipFile(io.BytesIO(files["source.zip"])) as sources:
            self.assertEqual(sources.namelist(), sorted(k for k in self.files if k.startswith("source/")))
            for name in sources.namelist():
                self.assertEqual(sources.read(name), self.files[name])
        (self.folder / "tools").mkdir()
        (self.folder / "tools/fixtures.ps1").write_bytes((package.ROOT / "tools/fixtures.ps1").read_bytes())
        with patch.object(package, "ROOT", self.folder):
            first = package.write_candidate(files)
            second = package.write_candidate(files)
            self.assertNotEqual(first, second)
            self.assertTrue(first.is_relative_to(self.folder / ".work/vision-candidates"))
            self.assertEqual(first.parts[-2:], ("models", "builtin"))
            self.assertEqual(files, {p.name: p.read_bytes() for p in first.iterdir()})
            with self.assertRaisesRegex(ValueError, "manifest mismatch"):
                package.write_candidate({**files, "board.onnx": b"damaged"})
            for extra in ("../unexpected", "personal.json", "source/records.png"):
                with self.assertRaises(ValueError):
                    package.write_candidate({**files, extra: b"n/a"})
            self.assertFalse((self.folder / "dist").exists())
            self.assertFalse((self.folder / "models").exists())

    def test_reject_incomplete_models_extra_payload_and_changed_release_source(self):
        for name in register.EXTRAS | {"source/tools/vision/train_identity.py", "MIT.txt"}:
            with self.subTest(missing=name), self.assertRaises(ValueError):
                register.validate_archive(io.BytesIO(fixture_archive(
                    {k: v for k, v in self.files.items() if k != name})), 19, self.version)
        for name in ("source/identity.pt", "augments.png", "source/records.json", "../outside",
                     "source/tools/vision/register.py", "source/tools/vision/classifiers.py"):
            altered = {**self.files, name: b"unreviewed"}
            with self.subTest(extra=name), self.assertRaises(ValueError):
                package.archive_bytes(altered, self.version)
            with self.subTest(extra=name), self.assertRaises(ValueError):
                register.validate_archive(io.BytesIO(fixture_archive(altered)), 19, self.version)

    def test_reject_new_checksums_on_changed_weights_or_unreviewed_checkpoint(self):
        for name in register.EXTRAS | {"onnxruntime.dll", "rec.onnx", "source/board.safetensors"}:
            with self.subTest(name=name), self.assertRaises(ValueError):
                package.archive_bytes({**self.files, name: b"replaced"}, self.version)
        for name in ("identity.pt", "augments.pt"):
            with self.assertRaises(ValueError):
                classifiers.checked(name, b"not a reviewed checkpoint")

    def test_reject_wrong_tag_season_sidecar_or_visible_damage(self):
        raw, _ = package.archive_bytes(self.files, self.version)
        for version in ("1.0.0", "1.03.1", "release"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                register.entry(self.write(version, raw), 2)
        with self.assertRaises(ValueError):
            register.validate_archive(io.BytesIO(raw), 20, self.version)
        path = self.write(self.version, raw)
        for revision in (0, -1, 2**32, True):
            with self.assertRaises(ValueError):
                register.entry(path, revision)
        path.write_bytes(raw[:-9])
        with self.assertRaises(ValueError):
            register.entry(path, 2)
        path.write_bytes(raw)
        path.with_suffix(".zip.sha256").write_text(register.sha(raw) + " other.zip", encoding="ascii")
        with self.assertRaises(ValueError):
            register.entry(path, 2)

    def test_reject_wrong_labels_order_hash_threshold_or_unexpected_metadata(self):
        cases = [
            ("identity", {"ids": ["1020", "1000"]}), ("identity", {"ids": ["1000", "9999"]}),
            ("identity", {"roster": []}), ("identity", {"threshold": .94}),
            ("identity", {"ids": [None, []]}), ("identity", {"threshold": None}),
            ("identity", {"set": 20}), ("identity", {"format": 2}),
            ("augments", {"groups": [[["2", "乙"]], [["1", "甲"]]]}),
            ("augments", {"groups": [[["1", "甲"]], [["1", "乙"]]]}),
            ("augments", {"threshold": .98}), ("augments", {"sha256": "0"*64}),
            ("augments", {"source": "not on the allowlist"}),
        ]
        for kind, change in cases:
            key = kind + ".json"
            files = {**self.files, key: encode({**json.loads(self.files[key]), **change})}
            with self.subTest(change=change), self.assertRaises(ValueError):
                classifiers.check_specs(files, self.names)
        with self.assertRaises(ValueError):
            classifiers.decode(b'{"id":"a","id":"b"}')


if __name__ == "__main__":
    unittest.main()
