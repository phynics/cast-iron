#!/usr/bin/env python3
"""Test the release archive with a synthetic site."""
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("release_archive", Path(__file__).with_name("release-archive.py"))
release_archive = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release_archive)

LICENSES = {"LICENSE": b"MIT", "LICENSES/README.md": b"which covers what"}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def site():
    legal = json.dumps({
        "community_use_notice": "used under the policy", "product_identity": "names",
        "licenses": [{"title": "OGL", "text": "15. COPYRIGHT NOTICE"}],
        "section_15": [{"title": "A book", "notice": "Copyright"}],
    }).encode()
    stored = gzip.compress(legal, mtime=0)
    row = {"path": "v1/legal.json.gz", "bytes": len(stored), "sha256": sha(stored),
           "gzip": {"bytes": len(legal), "sha256": sha(legal)}}
    return {
        "index.html": b'<base href="/cast-iron/" />',
        "content/manifest.json": json.dumps({"content_version": "v1", "files": [row]}).encode(),
        "content/v1/legal.json.gz": stored,
    }


class ArchiveTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.dir = Path(self.temp.name)

    def folder(self, files, name="site"):
        root = self.dir / name
        for path, data in files.items():
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            (root / path).write_bytes(data)
        return root

    def tar(self, files, extra=None):
        path = self.dir / "artifact.tar"
        with tarfile.open(path, "w") as tar:
            for name, data in files.items():
                info = tarfile.TarInfo("./" + name)
                info.size, info.mtime, info.uid = len(data), 12345, 1001
                tar.addfile(info, io.BytesIO(data))
            if extra:
                tar.addfile(extra)
        return path

    def build(self, source, out="out"):
        return release_archive.build(source, "1.2.3", self.dir / out, LICENSES)

    def test_tar_and_folder_give_the_same_bytes(self):
        first, digest = self.build(self.folder(site()))
        second, _ = self.build(self.tar(site()), "again")
        self.assertEqual(first.read_bytes(), second.read_bytes())
        self.assertEqual(Path(f"{first}.sha256").read_text(), f"{digest}  cast-iron-site-v1.2.3.tar\n")
        self.assertEqual(sha(first.read_bytes()), digest)
        with tarfile.open(first) as tar:
            names = tar.getnames()
            self.assertEqual(names, sorted(names))
            self.assertTrue(all((m.mtime, m.uid, m.gid) == (0, 0, 0) for m in tar))
            for name in ["README.txt", "NOTICE.txt", "LICENSE", "LICENSES/README.md", "cast-iron/index.html"]:
                self.assertIn(f"cast-iron-1.2.3/{name}", names)
            readme = tar.extractfile("cast-iron-1.2.3/README.txt").read()
            self.assertIn(b"http://localhost:8000/cast-iron/", readme)
            self.assertIn(b"unofficial", readme)
            self.assertIn(b"A book", tar.extractfile("cast-iron-1.2.3/NOTICE.txt").read())

    def test_relative_site_keeps_the_folder_and_says_any_folder(self):
        path, _ = self.build(self.tar(site() | {"index.html": b'<base href="./"/>'}))
        with tarfile.open(path) as tar:
            self.assertIn("cast-iron-1.2.3/cast-iron/index.html", tar.getnames())
            readme = tar.extractfile("cast-iron-1.2.3/README.txt").read()
        self.assertIn(b"works in any folder", readme)
        self.assertIn(b"http://localhost:8000/cast-iron/", readme)

    def assert_refused(self, source, words):
        with self.assertRaisesRegex(release_archive.ArchiveError, words):
            self.build(source)

    def test_bad_library_file(self):
        files = site()
        files["content/v1/legal.json.gz"] += b"x"
        self.assert_refused(self.tar(files), "mismatch")

    def test_bad_decoded_hash(self):
        files = site()
        manifest = json.loads(files["content/manifest.json"])
        manifest["files"][0]["gzip"]["sha256"] = "0" * 64
        files["content/manifest.json"] = json.dumps(manifest).encode()
        self.assert_refused(self.tar(files), "decoded")

    def test_missing_library_file(self):
        files = site()
        del files["content/v1/legal.json.gz"]
        self.assert_refused(self.tar(files), "missing")

    def test_unlisted_library_file(self):
        self.assert_refused(self.tar(site() | {"content/v1/extra": b"x"}), "Not listed")

    def test_site_of_another_version(self):
        self.assert_refused(self.tar(site() | {"changelog.json": b'[{"version": "9.0.0"}]'}), "not 1.2.3")

    def test_unsafe_members(self):
        link = tarfile.TarInfo("link")
        link.type, link.linkname = tarfile.SYMTYPE, "/etc/passwd"
        hard = tarfile.TarInfo("hard")
        hard.type, hard.linkname = tarfile.LNKTYPE, "index.html"
        for extra in [link, hard, tarfile.TarInfo("/etc/x"), tarfile.TarInfo("a/../../x")]:
            with self.subTest(extra.name):
                self.assert_refused(self.tar(site(), extra), "Unsafe|Not a plain")

    def test_link_in_a_folder(self):
        root = self.folder(site())
        (root / "link").symlink_to("index.html")
        self.assert_refused(root, "Not a plain")


class CheckTests(unittest.TestCase):
    def test_missing_assets(self):
        name = "cast-iron-site-v1.2.3.tar"
        self.assertEqual(release_archive.missing_assets("1.2.3", {name, name + ".sha256"}), [])
        self.assertEqual(release_archive.missing_assets("1.2.3", {name}), [name + ".sha256"])


if __name__ == "__main__":
    unittest.main()
