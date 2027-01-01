#!/usr/bin/env python3
"""Test the release archive with a synthetic site."""
import base64
import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
import zipfile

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


class SiteCase(unittest.TestCase):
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


class ArchiveTests(SiteCase):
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


class PreparedTests(SiteCase):
    """The zip of the single HTML file."""

    NOTES = {"changelog.json": b'[{"version": "1.2.3"}]', "crate-licenses.txt": b"MIT"}

    def page(self, files):
        blocks = "".join(
            f'<script type="application/octet-stream" id="{name}" data-embedded>{base64.b64encode(data).decode()}</script>\n'
            for name, data in files.items() if name != "index.html"
        )
        path = self.dir / "any-name.html"
        path.write_text(f"<!doctype html>{blocks}")
        return path

    def prepared(self, held, files=None, out="out"):
        site_tar = self.tar(files or site() | self.NOTES)
        return release_archive.build_prepared(self.page(held), site_tar, "1.2.3", self.dir / out)

    def test_the_zip_holds_the_page_and_is_the_same_each_time(self):
        held = site() | self.NOTES | {"app.wasm": b"\0asm1"}
        first, digest = self.prepared(held)
        second, _ = self.prepared(held, out="again")
        self.assertEqual(first.name, "prepared-cast-iron-1.2.3.zip")
        self.assertEqual(first.read_bytes(), second.read_bytes())
        self.assertEqual(sha(first.read_bytes()), digest)
        self.assertEqual(Path(f"{first}.sha256").read_text(), f"{digest}  {first.name}\n")
        with zipfile.ZipFile(first) as archive:
            self.assertEqual(archive.namelist(), ["prepared-cast-iron-1.2.3.html"])
            self.assertEqual(archive.read(archive.namelist()[0]), (self.dir / "any-name.html").read_bytes())

    def test_a_page_that_is_not_of_this_site(self):
        whole = site() | self.NOTES | {"app.wasm": b"\0asm1"}
        other = {name: data for name, data in whole.items() if name != "content/v1/legal.json.gz"}
        for held in [
            other,
            whole | {"content/v1/legal.json.gz": b"x"},
            whole | {"content/v1/extra": b"x"},
            whole | {"changelog.json": b'[{"version": "1.2.2"}]'},
        ]:
            with self.subTest(sorted(held)), self.assertRaisesRegex(release_archive.ArchiveError, "differ in"):
                self.prepared(held)
        with self.assertRaisesRegex(release_archive.ArchiveError, "no app"):
            self.prepared(site() | self.NOTES)


class LibraryReleaseTests(SiteCase):
    """The files of a new library under the app of 1.2.3."""

    APP = {"index.html": b'<base href="./"/>', "sw.js": b"worker", "changelog.json": b'[{"version": "1.2.3"}]',
           "crate-licenses.txt": b"MIT"}

    def library_site(self, **change):
        files = site() | self.APP
        manifest = json.loads(files["content/manifest.json"]) | {"corpus_tag": "v1.2.10"}
        return files | {"content/manifest.json": json.dumps(manifest).encode()} | change

    def app_archive(self, **change):
        files = site() | self.APP | change
        return release_archive.build(self.folder(files, "app"), "1.2.3", self.dir / "app-out", LICENSES)[0]

    def build(self, files, app, library="v1.2.10", out="out"):
        return release_archive.build(self.tar(files), "1.2.3", self.dir / out, LICENSES, library, app)

    def test_the_names_hold_both_versions(self):
        path, digest = self.build(self.library_site(), self.app_archive())
        self.assertEqual(path.name, "cast-iron-site-v1.2.3-library-v1.2.10.tar")
        self.assertEqual(Path(f"{path}.sha256").read_text(), f"{digest}  {path.name}\n")
        with tarfile.open(path) as tar:
            self.assertIn("cast-iron-1.2.3-library-v1.2.10/cast-iron/index.html", tar.getnames())
            self.assertIn(b"corpus v1.2.10", tar.extractfile("cast-iron-1.2.3-library-v1.2.10/README.txt").read())

        page = self.dir / "page.html"
        held = {name: data for name, data in self.library_site().items() if name != "index.html"}
        held = {name: data for name, data in held.items() if name != "sw.js"} | {"app.wasm": b"\0asm1"}
        page.write_text("".join(
            f'<script type="application/octet-stream" id="{name}" data-embedded>{base64.b64encode(data).decode()}</script>\n'
            for name, data in held.items()))
        zipped, _ = release_archive.build_prepared(page, self.tar(self.library_site()), "1.2.3",
                                                   self.dir / "out", "v1.2.10")
        self.assertEqual(zipped.name, "prepared-cast-iron-1.2.3-library-v1.2.10.zip")
        with zipfile.ZipFile(zipped) as archive:
            self.assertEqual(archive.namelist(), ["prepared-cast-iron-1.2.3-library-v1.2.10.html"])
        with self.assertRaisesRegex(release_archive.ArchiveError, "not v1.2.11"):
            release_archive.build_prepared(page, self.tar(self.library_site()), "1.2.3", self.dir / "out", "v1.2.11")

    def refused(self, words, files, app, **options):
        with self.assertRaisesRegex(release_archive.ArchiveError, words):
            self.build(files, app, **options)

    def test_another_library(self):
        app = self.app_archive()
        self.refused("library of v1.2.10, not v1.2.11", self.library_site(), app, library="v1.2.11")
        self.refused("library of None, not v1.2.10", site() | self.APP, app)

    def test_an_app_that_differs_from_the_released_one(self):
        app = self.app_archive()
        for change in ({"sw.js": b"another worker"}, {"extra.js": b""},
                       {"changelog.json": b'[{"version": "1.2.3", "notes": []}]'}):
            with self.subTest(sorted(change)):
                self.refused("differs from that of v1.2.3 in: " + next(iter(change)),
                             self.library_site(**change), app)
        files = self.library_site()
        del files["sw.js"]
        self.refused("in: sw.js", files, app)

    def test_the_app_archive_is_needed_and_of_this_version(self):
        self.refused("needs the site archive", self.library_site(), None)
        app = self.dir / "other.tar"
        release_archive.write_archive(app, {"cast-iron-1.2.2/cast-iron/index.html": b""})
        self.refused("not the site archive of version 1.2.3", self.library_site(), app)

    def test_the_release_holds_the_files_under_both_versions(self):
        names = [f"{name}{end}" for name in ("cast-iron-site-v1.8.8-library-v1.2.10.tar",
                                              "prepared-cast-iron-1.8.8-library-v1.2.10.zip")
                 for end in ("", ".sha256")]
        self.assertEqual(release_archive.missing_assets("1.8.8", set(names), "v1.2.10"), [])
        self.assertEqual(release_archive.missing_assets("1.8.8", set(), "v1.2.10"), names)
        self.assertEqual(release_archive.release_tag("1.8.8", "v1.2.10"), "library-v1.2.10")
        self.assertEqual(release_archive.release_tag("1.8.8"), "v1.8.8")


class CheckTests(unittest.TestCase):
    def test_missing_assets(self):
        name = "cast-iron-site-v1.2.3.tar"
        self.assertEqual(release_archive.missing_assets("1.2.3", {name, name + ".sha256"}), [])
        self.assertEqual(release_archive.missing_assets("1.2.3", {name}), [name + ".sha256"])

    def test_a_release_from_1_5_0_needs_the_single_file_too(self):
        held = {"cast-iron-site-v1.10.0.tar", "cast-iron-site-v1.10.0.tar.sha256"}
        zipped = "prepared-cast-iron-1.10.0.zip"
        self.assertEqual(release_archive.missing_assets("1.10.0", held), [zipped, zipped + ".sha256"])


if __name__ == "__main__":
    unittest.main()
