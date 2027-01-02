"""Offline regression for application model candidates and frozen legacy archives.

Run with python -B tools/vision/test_package.py -v. No ML environment, model
downloads, user directory, training corpus or changes to index.json needed.
"""
import ast
import io
import json
import os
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
        self.pin(register.BUILTIN_SHOP, register.BUILTIN_SHOP)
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
        self.assertEqual(len(register.V2), 44)
        self.assertIn("source/tools/vision/season-rules.json", register.V2)
        for script in ("identity_views.py", "identity_coverage.py", "eval_identity.py", "identity_supplement.py",
                       "train_shop_names.py", "shop_weights.py"):
            self.assertIn("source/tools/vision/" + script, register.V2)
        self.assertTrue({"identity.json", "augments.onnx", "source/identity.safetensors", "source/names.safetensors",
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

    def test_frozen_v2_and_builtin_reject_each_others_identity_files(self):
        # Give the frozen archive its original source list and a different but
        # internally consistent classifier. Both archive manifests are rebuilt.
        scripts = register.SOURCE_V1 | {"train_identity.py", "train_augments.py",
                                        "official_catalog.py", "register.py", "classifiers.py"}
        files = register.BASE | register.EXTRAS | {"source/tools/vision/" + k for k in scripts}
        old = {k: self.files[k] for k in files}
        old["README.md"] = self.files["README.md"].replace(
            self.version.encode(), b"1.3.1").replace("内置识别模型".encode(), "视觉增强包".encode())
        old["identity.onnx"] = b"original CNN"
        old["identity.json"] = encode(dict(json.loads(old["identity.json"]),
                                           sha256=register.sha(old["identity.onnx"])))
        old["source/identity.safetensors"] = b"original editable weights"
        old["names.onnx"] = b"original shop graph"
        frozen = {k: register.sha(old[k]) for k in register.EXTRAS}
        index = self.folder / "index.json"
        with patch.dict(classifiers.FROZEN, frozen), patch.object(register, "INDEX", index), \
                patch.dict(register.PINNED, {"names.onnx": register.sha(old["names.onnx"])}):
            def pinned_entry(contents):
                raw = fixture_archive(contents)
                index.write_bytes(encode({"packs": [{"sha256": register.sha(raw), "size": len(raw)}]}))
                return register.entry(self.write("1.3.1", raw), 2)

            self.assertEqual(pinned_entry(old)["format"], 2)
            package.archive_bytes(self.files, self.version)
            with self.assertRaisesRegex(ValueError, "Unexpected runtime"):
                pinned_entry({**old, "names.onnx": self.files["names.onnx"]})
            with self.assertRaisesRegex(ValueError, "Unexpected runtime"):
                package.archive_bytes({**self.files, "names.onnx": old["names.onnx"]}, self.version)
            with self.assertRaisesRegex(ValueError, "Invalid Vision file list"):
                pinned_entry({**old, "source/names.safetensors": self.files["source/names.safetensors"]})
            identities = {"identity.json", "identity.onnx", "source/identity.safetensors"}
            for changed in [*({k} for k in sorted(identities)), identities]:
                with self.subTest(replaced=changed):
                    with self.assertRaisesRegex(ValueError, "Unreviewed classifier input"):
                        pinned_entry({**old, **{k: self.files[k] for k in changed}})
                    with self.assertRaisesRegex(ValueError, "Unreviewed classifier input"):
                        package.archive_bytes({**self.files, **{k: old[k] for k in changed}}, self.version)

    def test_shop_training_metadata_never_replaces_the_canonical_roster(self):
        trial = self.folder / "trial"
        trial.mkdir()
        builtin = self.folder / "models/builtin"
        builtin.mkdir(parents=True)
        graph, weights = self.files["names.onnx"], self.files["source/names.safetensors"]
        roster = self.files["names.json"]
        (builtin / "names.json").write_bytes(roster)
        (trial / "names.onnx").write_bytes(graph)
        (trial / "names.safetensors").write_bytes(weights)
        spec = {**self.names, "sha256": register.sha(graph)}
        (trial / "names.json").write_bytes(encode(spec))
        pins = {**register.BUILTIN_SHOP, "names.json": register.sha(roster),
                "trial/names.json": register.sha(encode(spec))}
        with patch.object(package, "ROOT", self.folder), patch.dict(package.REVIEWED, pins), \
                patch.object(package, "verify_shop_bytes", return_value=weights) as check:
            result = package.shop_files(trial)
            self.assertEqual(result, {"names.json": roster, "names.onnx": graph,
                                      "source/names.safetensors": weights})
            check.assert_called_once_with(graph, weights, len(self.names["labels"]))
            check.reset_mock()
            for file in [trial / f for f in ("names.onnx", "names.safetensors", "names.json")] + [builtin / "names.json"]:
                raw = file.read_bytes()
                file.write_bytes(raw + b" ")
                with self.subTest(changed=file.name), self.assertRaisesRegex(ValueError, "Unreviewed input"):
                    package.shop_files(trial)
                file.write_bytes(raw)
            # Even a freshly pinned training file must match the original names, order and export.
            for change in ({"labels": self.names["labels"][::-1]}, {"set": 20}, {"set": 19.0},
                           {"sha256": "0" * 64}, {"note": "private"}):
                altered = encode({**spec, **change})
                (trial / "names.json").write_bytes(altered)
                with patch.dict(package.REVIEWED, {"trial/names.json": register.sha(altered)}), \
                        self.subTest(metadata=change), self.assertRaisesRegex(ValueError, "Shop training"):
                    package.shop_files(trial)
            check.assert_not_called()

    def test_shop_model_must_remain_in_private_work_directory(self):
        with self.assertRaisesRegex(ValueError, "inside .work"):
            package.build(self.folder, check_only=True, names=package.ROOT / "models/builtin")

    def test_training_checkpoint_is_not_a_builtin_checkpoint(self):
        key = "identity.pt"
        old, current = b"primary", b"agreement"
        with patch.dict(classifiers.FROZEN, {key: classifiers.sha(old)}), \
                patch.dict(classifiers.REVIEWED, {key: classifiers.sha(current)}):
            self.assertEqual(classifiers.checked(key, old), old)
            self.assertEqual(classifiers.checked(key, current, builtin=True), current)
            with self.assertRaises(ValueError):
                classifiers.checked(key, current)
            with self.assertRaises(ValueError):
                classifiers.checked(key, old, builtin=True)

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
        self.assertEqual(files["README.md"], self.files["source/tools/vision/PACK.md"])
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
        for name in register.EXTRAS | set(register.BUILTIN_SHOP) | {
            "source/tools/vision/train_identity.py", "source/tools/vision/train_shop_names.py",
            "source/tools/vision/shop_weights.py", "MIT.txt"
        }:
            with self.subTest(missing=name), self.assertRaises(ValueError):
                register.validate_archive(io.BytesIO(fixture_archive(
                    {k: v for k, v in self.files.items() if k != name})), 19, self.version)
        for name in ("source/identity.pt", "augments.png", "source/records.json", "../outside",
                     "source/tools/vision/register.py", "source/tools/vision/classifiers.py",
                     "source/tools/vision/train_shop_names.py", "source/tools/vision/shop_weights.py"):
            altered = {**self.files, name: b"unreviewed"}
            with self.subTest(extra=name), self.assertRaises(ValueError):
                package.archive_bytes(altered, self.version)
            with self.subTest(extra=name), self.assertRaises(ValueError):
                register.validate_archive(io.BytesIO(fixture_archive(altered)), 19, self.version)

    def test_reject_new_checksums_on_changed_weights_or_unreviewed_checkpoint(self):
        for name in register.EXTRAS | set(register.BUILTIN_SHOP) | {
            "onnxruntime.dll", "rec.onnx", "source/board.safetensors"
        }:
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


class BuiltinReleaseTests(unittest.TestCase):
    """Use the real review pins, outside VisionTests' synthetic archive fixtures."""

    def test_builtin_classifiers_match_reviewed_files(self):
        root = package.ROOT / "models/builtin"
        manifest = classifiers.decode((root / "manifest.json").read_bytes())
        runtime = {}
        for name in sorted(k for k in classifiers.EXTRAS if not k.startswith("source/")):
            runtime[name] = (root / name).read_bytes()
            with self.subTest(file=name):
                self.assertEqual(classifiers.sha(runtime[name]), classifiers.REVIEWED[name])
                self.assertEqual(manifest[name], classifiers.REVIEWED[name])
        names = (root / "names.json").read_bytes()
        self.assertEqual(classifiers.sha(names), register.PINNED["names.json"])
        self.assertEqual(manifest["names.json"], register.PINNED["names.json"])
        self.assertEqual(classifiers.sha((root / "names.onnx").read_bytes()), register.BUILTIN_SHOP["names.onnx"])
        self.assertEqual(manifest["names.onnx"], register.BUILTIN_SHOP["names.onnx"])
        self.assertNotEqual(register.PINNED["names.onnx"], register.BUILTIN_SHOP["names.onnx"])
        classifiers.check_specs(runtime, classifiers.decode(names))

    def test_builtin_editable_weights_and_restoration_sources(self):
        root = package.ROOT / "models/builtin"
        manifest = classifiers.decode((root / "manifest.json").read_bytes())
        raw = (root / "source.zip").read_bytes()
        self.assertEqual(classifiers.sha(raw), manifest["source.zip"])
        with ZipFile(io.BytesIO(raw)) as archive:
            self.assertEqual(len(archive.namelist()), len(set(archive.namelist())))
            for name in sorted(k for k in classifiers.EXTRAS if k.startswith("source/")):
                with self.subTest(file=name):
                    self.assertEqual(classifiers.sha(archive.read(name)), classifiers.REVIEWED[name])
            shop = "source/names.safetensors"
            self.assertEqual(classifiers.sha(archive.read(shop)), register.BUILTIN_SHOP[shop])
            # Released source is a snapshot. Later edits to the checkout need
            # not change it until a new model is reviewed and packaged.
            required = {"classifiers.py", "train_identity.py", "train_augments.py",
                        "train_names.py", "train_shop_names.py", "shop_weights.py",
                        "identity_supplement.py", "identity_stability.py", "eval_identity.py",
                        "register.py", "install_local.py", "season-rules.json", "requirements.txt"}
            self.assertEqual((root / "README.md").read_bytes(), archive.read("source/tools/vision/PACK.md"))
            supplied = {item.filename for item in archive.infolist() if item.file_size > 0}
            self.assertSetEqual({"source/tools/vision/" + name for name in required} - supplied, set())

    @unittest.skipUnless(os.environ.get("BUDDY_TEST_SHOP_WEIGHTS") == "1", "requires the vision CPU environment")
    def test_builtin_shop_weights_restore_the_runtime_graph(self):
        # Use our reviewed local implementation. Never import or execute code from a ZIP.
        root = package.ROOT / "models/builtin"
        with ZipFile(root / "source.zip") as archive:
            weights = archive.read("source/names.safetensors")
        graph = (root / "names.onnx").read_bytes()
        classes = len(classifiers.decode((root / "names.json").read_bytes())["labels"])
        self.assertEqual(package.verify_shop_bytes(graph, weights, classes), weights)
        with self.assertRaisesRegex(ValueError, "Invalid shop tensors"):
            package.verify_shop_bytes(graph, weights, classes + 1)
        with self.assertRaisesRegex(ValueError, "Shop ONNX differs"):
            package.verify_shop_bytes(graph + b"changed", weights, classes)


if __name__ == "__main__":
    unittest.main()
