#!/usr/bin/env python3
"""Exercise source kit checks with local Git repositories and a synthetic release."""

import hashlib
import importlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

kit = importlib.import_module("offline-kit")


def sha(data):
    return hashlib.sha256(data).hexdigest()


class KitTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.kit = self.root / "kit"
        self.kit.mkdir()

    def tagged_repo(self):
        def git(*args):
            return subprocess.check_output([
                "git", "-C", self.root, "-c", "user.name=Test", "-c", "user.email=test@example.org",
                "-c", "commit.gpgSign=false", "-c", "tag.gpgSign=false", *args,
            ], text=True).strip()

        git("init", "-q")
        source = self.root / "LICENSE"
        source.write_bytes(b"original")
        git("add", "LICENSE")
        git("commit", "-qm", "release")
        git("tag", "-am", "release", "v1.2.3")
        return git

    def test_archive_ignores_dirty_files_and_resolves_an_annotated_tag(self):
        git = self.tagged_repo()
        commit = git("rev-parse", "HEAD")
        source = self.root / "LICENSE"
        source.write_bytes(b"new")
        git("commit", "-qam", "later")
        source.write_bytes(b"dirty")
        (self.root / "secret").touch()
        for ref in ["refs/tags/v1.2.3", commit]:
            path = self.kit / "source.tar"
            self.assertEqual(kit.snapshot(self.root, ref, path), commit)
            with tarfile.open(path) as tar:
                self.assertEqual(tar.getnames(), ["LICENSE"])
                self.assertEqual(tar.extractfile("LICENSE").read(), b"original")

    def test_local_git_attributes_cannot_remove_or_rewrite_tracked_files(self):
        git = self.tagged_repo()
        (self.root / "LICENSE").write_bytes(b"$Format:%H$")
        (self.root / "README").write_bytes(b"retained")
        git("add", "README")
        git("commit", "-qam", "placeholder")
        for attribute, error in [("export-ignore", "omitted"), ("export-subst", "differs")]:
            with self.subTest(attribute=attribute):
                (self.root / ".git/info/attributes").write_text(f"LICENSE {attribute}\n")
                with self.assertRaisesRegex(ValueError, error + ".*LICENSE"):
                    kit.snapshot(self.root, "HEAD", self.kit / "source.tar")

    def test_git_export_checks_executable_bits_and_link_targets(self):
        git = self.tagged_repo()
        (self.root / "link").symlink_to("LICENSE")
        git("add", "link")
        git("update-index", "--chmod=+x", "LICENSE")
        git("commit", "-qm", "modes")
        path = self.kit / "source.tar"
        kit.snapshot(self.root, "HEAD", path)
        with tarfile.open(path) as tar:
            self.assertTrue(tar.getmember("LICENSE").mode & 0o111)
            self.assertEqual(tar.getmember("link").linkname, "LICENSE")
        for field, value, name in [("mode", 0o644, "LICENSE"), ("linkname", "other", "link")]:
            with self.subTest(field=field), tarfile.open(path) as tar:
                setattr(tar.getmember(name), field, value)
                tree = git("ls-tree", "-rz", "HEAD").encode()
                with self.assertRaisesRegex(ValueError, "differs.*" + name):
                    kit.check_export(tar, tree, git("rev-parse", "--show-object-format"))

    def test_corpus_hash_uses_the_exported_paths_and_bytes(self):
        path = self.root / "corpus.tar"
        kit.release.write_archive(path, {"z": b"last", "a/b": b"first"})
        listing = f"{sha(b'first')}  a/b\n{sha(b'last')}  z\n".encode()
        kit.check_corpus(path, {"tree_sha256": sha(listing)})
        with self.assertRaisesRegex(ValueError, "tree hash"):
            kit.check_corpus(path, {"tree_sha256": sha(b"other")})
        with tarfile.open(path, "w") as tar:
            link = tarfile.TarInfo("link")
            link.type, link.linkname = tarfile.SYMTYPE, "../outside"
            tar.addfile(link)
        with self.assertRaisesRegex(ValueError, "unexpected corpus member"):
            kit.check_corpus(path, {"tree_sha256": sha(b"")})

    def site(self):
        legal = json.dumps({"community_use_notice": "Unofficial", "product_identity": "names",
                            "licenses": [], "section_15": []}).encode()
        manifest = {"corpus_tag": "v2", "content_version": "vabc", "files": [
            {"path": "vabc/legal.json", "bytes": len(legal), "sha256": sha(legal)},
        ]}
        files = {
            "content/manifest.json": json.dumps(manifest).encode(), "content/vabc/legal.json": legal,
            "changelog.json": b'[{"version":"1.2.3"}]', "crate-licenses.txt": b"Rust notices",
            "app.wasm": b"leave behind",
        }
        prefix = "cast-iron-1.2.3/"
        archive = {prefix + "cast-iron/" + name: data for name, data in files.items()}
        archive[prefix + "NOTICE.txt"] = kit.release.notices(files, manifest)
        return archive

    def test_frozen_reference_keeps_the_manifest_and_notices_only(self):
        site = self.root / "site.tar"
        archive = self.site()
        kit.release.write_archive(site, archive)
        ref = kit.freeze_reference(site, kit.sha256(site), "1.2.3", {"tag": "v2"}, self.kit)
        self.assertEqual(ref, {"content_version": "vabc", "wasm_source_prefix": "vendor"})
        self.assertEqual(sorted(p.name for p in self.kit.iterdir()),
                         ["NOTICE.txt", "crate-licenses.txt", "manifest.json"])
        self.assertEqual((self.kit / "manifest.json").read_bytes(),
                         archive["cast-iron-1.2.3/cast-iron/content/manifest.json"])

    def test_source_mapping_uses_only_an_unambiguous_ci_registry_prefix(self):
        site = self.root / "site.tar"
        prefix = "/home/runner/.cargo/registry/src/index.crates.io-0123456789abcdef"
        path = f"{prefix}/crate-1/src/lib.rs".encode()
        for data, expected in [(path * 2, prefix), (path.replace(b"runner", b"other"), "vendor"),
                               (path + path.replace(b"0123", b"ffff"), "vendor")]:
            archive = self.site()
            archive["cast-iron-1.2.3/cast-iron/app_bg.wasm"] = data
            kit.release.write_archive(site, archive)
            ref = kit.freeze_reference(site, kit.sha256(site), "1.2.3", {"tag": "v2"}, self.kit)
            self.assertEqual(ref["wasm_source_prefix"], expected)

    def test_wrong_digest_version_tag_library_or_notice_is_rejected(self):
        path = self.root / "site.tar"
        for changed, error in [
            (None, "SHA-256 mismatch"), ("cast-iron/changelog.json", "site version"),
            ("cast-iron/content/vabc/legal.json", "Manifest mismatch"), ("NOTICE.txt", "notices"),
        ]:
            with self.subTest(changed=changed):
                archive = self.site()
                if changed:
                    archive["cast-iron-1.2.3/" + changed] = b'[{"version":"1.2.4"}]'
                kit.release.write_archive(path, archive)
                with self.assertRaisesRegex((ValueError, kit.release.ArchiveError), error):
                    kit.freeze_reference(path, kit.sha256(path) if changed else "wrong",
                                         "1.2.3", {"tag": "v2"}, self.kit)
        kit.release.write_archive(path, self.site())
        with self.assertRaisesRegex(ValueError, "corpus tag"):
            kit.freeze_reference(path, kit.sha256(path), "1.2.3", {"tag": "v3"}, self.kit)

    def example_crate(self):
        cache = self.root / "cargo"
        self.enterContext(patch.dict(os.environ, CARGO_HOME=str(cache)))
        archive = cache / "registry/cache/example/example-1.crate"
        archive.parent.mkdir(parents=True)
        folder = self.kit / "vendor/example-1"
        folder.mkdir(parents=True)
        (folder / "Cargo.toml").write_text('[package]\nlicense = "MIT"\n')
        (folder / "LICENSE").write_bytes(b"copyright")
        (folder / "AUTHORS").write_bytes(b"notice")
        files = {f"example-1/{f.name}": f.read_bytes() for f in folder.iterdir()}
        kit.release.write_archive(archive, {**files, "example-1/.gitignore": b"target"})
        package = {"name": "example", "version": "1", "source": "registry", "checksum": kit.sha256(archive)}
        checks = {"package": package["checksum"], "files": {f.name: kit.sha256(f) for f in folder.iterdir()}}
        kit.write_json(folder / ".cargo-checksum.json", checks)
        return package, folder, archive

    def test_each_locked_crate_and_its_contents_are_checked(self):
        package, folder, _ = self.example_crate()
        self.assertEqual(kit.crate_inventory(self.kit, [package, {"name": "local"}]),
                         {"vendored_crates": 1, "unresolved_notices": []})
        inventory = json.loads((self.kit / "crates.json").read_bytes())
        self.assertEqual(inventory["example-1"]["notice_candidates"], ["AUTHORS", "LICENSE"])
        with self.assertRaisesRegex(ValueError, "differs from Cargo.lock"):
            kit.crate_inventory(self.kit, [dict(package, checksum="wrong")])
        with self.assertRaisesRegex(ValueError, "vendor directory"):
            kit.crate_inventory(self.kit, [])
        (folder / "LICENSE").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "vendor files differ"):
            kit.crate_inventory(self.kit, [package])

    def test_cargo_cache_must_still_match_lock(self):
        package, _, archive = self.example_crate()
        kit.release.write_archive(archive, {"example-1/LICENSE": b"changed"})
        with self.assertRaisesRegex(ValueError, "altered cached archive"):
            kit.crate_inventory(self.kit, [package])
        archive.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            kit.crate_inventory(self.kit, [package])

    def test_vendor_files_must_match_archive_even_with_regenerated_checksums(self):
        package, folder, _ = self.example_crate()
        path = folder / ".cargo-checksum.json"
        original = json.loads(path.read_bytes())
        for name, data in [("LICENSE", b"changed"), ("LICENSE", None), ("extra", b"new")]:
            with self.subTest(name=name, data=data):
                checks = {**original, "files": original["files"].copy()}
                if data is None:
                    (folder / name).unlink()
                    del checks["files"][name]
                else:
                    (folder / name).write_bytes(data)
                    checks["files"][name] = sha(data)
                kit.write_json(path, checks)
                with self.assertRaisesRegex(ValueError, "vendor files differ"):
                    kit.crate_inventory(self.kit, [package])
                (folder / "LICENSE").write_bytes(b"copyright")

    def notice_root(self, status="complete", declared="MIT", texts=True):
        root = self.root / "tables"
        folder = root / "sources/license-texts"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"{sha(b'terms')}.txt").write_bytes(b"terms")
        text = f'{{ path = "LICENSE", sha256 = "{sha(b"terms")}" }}' if texts else ""
        (root / "sources/crate-notices.toml").write_text(
            f'[[crate]]\nname = "bare"\nversion = "1"\ndeclared = "{declared}"\n'
            f'status = "{status}"\ntexts = [{text}]\n')
        return root

    def inventory(self, *candidates, name="bare-1"):
        return {name: {"license": "MIT", "license_file": None, "notice_candidates": list(candidates)}}

    def test_a_crate_without_a_license_file_needs_a_table_row(self):
        root = self.notice_root()
        # AUTHORS alone is not a license file.
        with self.assertRaisesRegex(ValueError, "no row.*other-1"):
            kit.crate_notices(self.kit, self.inventory("AUTHORS", name="other-1"), root)
        for source in ("src/license.rs", "license.rs", "docs/LICENSE"):
            with self.subTest(source=source), self.assertRaisesRegex(ValueError, "no row.*other-1"):
                kit.crate_notices(self.kit, self.inventory(source, name="other-1"), root)
        own = self.inventory("LICENSE-MIT", name="other-1")
        self.assertEqual(kit.crate_notices(self.kit, own, root), [])
        self.assertFalse((self.kit / "license-texts").exists())
        inventory = self.inventory("AUTHORS")
        self.assertEqual(kit.crate_notices(self.kit, inventory, root), [])
        self.assertEqual(inventory["bare-1"]["table_notice"]["status"], "complete")
        self.assertEqual((self.kit / f"license-texts/{sha(b'terms')}.txt").read_bytes(), b"terms")

    def test_an_incomplete_row_stays_unresolved(self):
        root = self.notice_root("incomplete", texts=False)
        self.assertEqual(kit.crate_notices(self.kit, self.inventory(), root), ["bare-1"])

    def test_bad_rows_and_altered_texts_are_rejected(self):
        for options, error in [({"texts": False}, "bad notice row"), ({"status": "done"}, "bad notice row"),
                               ({"declared": "Apache-2.0"}, "declares MIT")]:
            with self.subTest(options=options), self.assertRaisesRegex(ValueError, error):
                kit.crate_notices(self.kit, self.inventory(), self.notice_root(**options))
        root = self.notice_root()
        (root / f"sources/license-texts/{sha(b'terms')}.txt").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "license text differs"):
            kit.crate_notices(self.kit, self.inventory(), root)

    def test_checked_in_tables_match_their_texts(self):
        crates = tomllib.loads((kit.ROOT / "sources/crate-notices.toml").read_text())["crate"]
        tools = tomllib.loads((kit.ROOT / "sources/offline-tools.toml").read_text())["tool"]
        texts = [t for row in crates for t in row["texts"]]
        texts += [t for row in tools for t in row.get("license_texts", [])]
        folder = kit.ROOT / "sources/license-texts"
        self.assertEqual({f"{t['sha256']}.txt" for t in texts}, {f.name for f in folder.iterdir()})
        kit.carry_texts(self.kit, kit.ROOT, [texts])
        self.assertEqual([f"{r['name']}-{r['version']}" for r in crates if r["status"] == "incomplete"],
                         ["convert_case_extras-0.2.0", "drain_filter_polyfill-0.1.3", "erased-0.1.2"])
        for row in tools:
            self.assertTrue(row["license_files"] or row["license_texts"], row["name"])

    def tool_fixture(self):
        app, root, folder = (self.root / name for name in ("app", "tool-root", "downloads"))
        setup = app / ".github/actions/setup-build/action.yml"
        for path in (setup.parent, root / "sources", root / "scripts", folder):
            path.mkdir(parents=True)
        setup.write_text(f'  TRUNK_VERSION: "2"\n  TRUNK_SHA256: {sha(b"trunk")}\n')
        (app / "rust-toolchain.toml").write_text('[toolchain]\nchannel = "1"\n')
        (root / "scripts/install-tools.sh").write_text("install")
        versions = {"rustc": "1", "cargo": "1", "rust-std": "1", "rust-std-wasm32": "1",
                    "trunk": "2", "wasm-bindgen": "3"}
        table = ""
        for name, version in versions.items():
            (folder / f"{name}.tar").write_bytes(name.encode())
            table += (f'[[tool]]\nname = "{name}"\nversion = "{version}"\n'
                      f'url = "https://example.org/{name}.tar"\nsha256 = "{sha(name.encode())}"\n')
        (root / "sources/offline-tools.toml").write_text(table)
        return app, root, folder, [{"name": "wasm-bindgen", "version": "3"}]

    def test_tools_are_copied_only_when_hashes_and_versions_match(self):
        app, root, folder, packages = self.tool_fixture()
        kit.carry_tools(self.kit, folder, app, packages, root)
        self.assertEqual((self.kit / "tools/trunk.tar").read_bytes(), b"trunk")
        self.assertEqual((self.kit / "install-tools.sh").read_text(), "install")
        with self.assertRaisesRegex(ValueError, "needs wasm-bindgen 4"):
            kit.carry_tools(self.kit, folder, app, [{"name": "wasm-bindgen", "version": "4"}], root)
        (self.kit / "tools").rename(self.kit / "first")
        (folder / "cargo.tar").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch: cargo.tar"):
            kit.carry_tools(self.kit, folder, app, packages, root)
        (folder / "cargo.tar").unlink()
        (self.kit / "tools").rename(self.kit / "second")
        with self.assertRaisesRegex(FileNotFoundError, "cargo.tar"):
            kit.carry_tools(self.kit, folder, app, packages, root)

    def test_trunk_archive_must_be_the_one_the_app_pins(self):
        app, root, folder, packages = self.tool_fixture()
        setup = app / ".github/actions/setup-build/action.yml"
        setup.write_text(setup.read_text().replace(sha(b"trunk"), sha(b"other")))
        with self.assertRaisesRegex(ValueError, "TRUNK_SHA256"):
            kit.carry_tools(self.kit, folder, app, packages, root)
        self.assertFalse((self.kit / "tools").exists())

    def test_install_takes_only_the_archives_that_the_checksums_name(self):
        tools = self.kit / "tools"
        tools.mkdir()
        script = (kit.ROOT / "scripts/install-tools.sh").read_bytes()
        (self.kit / "install-tools.sh").write_bytes(script)

        def archive(name, mode, files):
            with tarfile.open(tools / name, mode) as tar:
                for path, data in files.items():
                    member = tarfile.TarInfo(path)
                    member.size, member.mode = len(data), 0o755
                    tar.addfile(member, io.BytesIO(data))

        rust = b'#!/bin/sh\nfor a; do case $a in --prefix=*) touch "${a#*=}/bin/rustc";; esac; done\n'
        archive("rustc-1.tar.xz", "w:xz", {"rustc-1/install.sh": rust})
        archive("trunk-x.tar.gz", "w:gz", {"trunk": b"t"})
        archive("wasm-bindgen-1.tar.gz", "w:gz", {"wasm-bindgen-1/wasm-bindgen": b"w"})
        archive("binaryen-1.tar.gz", "w:gz", {"binaryen-1/bin/wasm-opt": b"o"})
        kit.write_kit(self.kit, self.root / "kit.tar.gz")

        def install(prefix):
            return subprocess.run(["bash", "install-tools.sh", self.root / prefix], cwd=self.kit,
                                  capture_output=True)

        run = install("prefix")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(sorted(p.name for p in (self.root / "prefix/bin").iterdir()),
                         ["rustc", "trunk", "wasm-bindgen", "wasm-opt"])
        for extra in ("rustc-2.tar.xz", ".hidden"):
            with self.subTest(extra=extra):
                (tools / extra).write_bytes(b"unverified")
                run = install("refused")
                self.assertNotEqual(run.returncode, 0)
                self.assertIn(f"tools/{extra} is not in SHA256SUMS".encode(), run.stderr)
                self.assertFalse((self.root / "refused").exists())
                (tools / extra).unlink()

    def test_wrong_cli_version_is_rejected(self):
        setup = self.root / ".github/actions/setup-build/action.yml"
        setup.parent.mkdir(parents=True)
        setup.write_text('  TRUNK_VERSION: "0.22.1"\n')
        (self.root / "rust-toolchain.toml").write_text('[toolchain]\nchannel = "1.99.1"\n')
        versions = ["host: x86_64-unknown-linux-gnu", "rustc 1.99.1", "cargo 1.99.1",
                    "trunk 0.22.1", "wasm-bindgen 0.2.1"]
        with patch.object(subprocess, "check_output", side_effect=versions):
            with self.assertRaisesRegex(ValueError, "wasm-bindgen must be 0.2.2"):
                kit.tool_versions(self.root, [{"name": "wasm-bindgen", "version": "0.2.2"}])

    def test_repeatable_archive_and_checksums_catch_corruption_before_unpacking(self):
        (self.kit / "app.tar").write_bytes(b"source")
        (self.kit / "rebuild.sh").write_bytes((kit.ROOT / "scripts/rebuild-offline.sh").read_bytes())
        first = self.root / "first.tar.gz"
        kit.write_kit(self.kit, first)
        (self.kit / "SHA256SUMS").unlink()
        second = self.root / "second.tar.gz"
        kit.write_kit(self.kit, second)
        self.assertEqual(first.read_bytes(), second.read_bytes())
        with tarfile.open(first) as tar:
            tar.extractall(self.root / "out", filter="data")
        out = self.root / "out/kit"
        subprocess.run(["sha256sum", "--check", "--quiet", "SHA256SUMS"], cwd=out, check=True)
        (out / "app.tar").write_bytes(b"bad")
        run = subprocess.run(["bash", "rebuild.sh"], cwd=out, capture_output=True)
        self.assertNotEqual(run.returncode, 0)
        self.assertIn(b"app.tar: FAILED", run.stdout)
        self.assertFalse((out / "app").exists())


if __name__ == "__main__":
    unittest.main()
