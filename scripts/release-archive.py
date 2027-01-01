#!/usr/bin/env python3
"""Pack one release of the site and its single HTML file, or check that a release holds both.

    release-archive.py build INPUT VERSION OUTDIR   # INPUT: the Pages artifact.tar, or a site folder
    release-archive.py prepared PAGE INPUT VERSION OUTDIR   # PAGE: the file of cargo xtask single-file
    release-archive.py check VERSION                # the GitHub release holds all files

A library release (a new library under the live app version) takes `--library CORPUS_TAG` in each of
the three. The files are then `cast-iron-site-vVERSION-library-CORPUS_TAG.tar` and
`prepared-cast-iron-VERSION-library-CORPUS_TAG.zip`, in the GitHub release `library-CORPUS_TAG`.
`build` then also takes `--app-archive`, the archive of vVERSION, and fails when a file outside
`content/` differs from it.

`build` checks every library file against `content/manifest.json`, adds a README and the license and
notice files, and writes `cast-iron-site-vVERSION.tar` and its `.sha256`. The same site gives the same
bytes. The tar is not compressed, so the bytes do not depend on a zlib version, and the library is
already compressed. Nothing of INPUT is unpacked to disk.

`prepared` checks that PAGE holds the library, the notes and the notices of the site INPUT, byte for
byte, and writes `prepared-cast-iron-VERSION.zip` with that one file, and its `.sha256`. The zip is
compressed, because PAGE is base64: the same Python and zlib give the same bytes. See docs/releasing.md.
"""

import argparse
import hashlib
import importlib.util
import io
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import zipfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
REPOSITORY = "phynics/cast-iron"
LICENSE_PATHS = ["LICENSE", "LICENSES"]
# The first release with the single HTML file.
FIRST_PREPARED = (1, 5, 0)

reader_spec = importlib.util.spec_from_file_location("library_reader", Path(__file__).with_name("library-reader.py"))
library_reader = importlib.util.module_from_spec(reader_spec)
reader_spec.loader.exec_module(library_reader)


class ArchiveError(Exception):
    pass


def safe_name(name):
    """The relative path of a member, or ArchiveError when it could leave the site."""
    parts = PurePosixPath(name).parts
    if name.startswith("/") or ".." in parts or "\\" in name or "\0" in name:
        raise ArchiveError(f"Unsafe path: {name!r}")
    return "/".join(parts)


def read_site(source):
    """Every file of the site, by relative path. Links and special files are refused."""
    source = Path(source)
    files = {}

    def add(name, data):
        if name in files:
            raise ArchiveError(f"Path is there twice: {name}")
        files[name] = data

    if source.is_dir():
        for path in source.rglob("*"):
            name = path.relative_to(source).as_posix()
            if path.is_symlink() or not (path.is_file() or path.is_dir()):
                raise ArchiveError(f"Not a plain file or folder: {name}")
            if path.is_file():
                add(safe_name(name), path.read_bytes())
    else:
        with tarfile.open(source, "r:") as tar:
            for member in tar:
                name = safe_name(member.name)
                if member.isdir():
                    continue
                if not member.isreg() or not name:
                    raise ArchiveError(f"Not a plain file or folder: {member.name!r}")
                add(name, tar.extractfile(member).read())
    return files


def check_row(data, size, digest, label):
    if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
        raise ArchiveError(f"Manifest mismatch: {label}")


def verify_library(files):
    """Every file under content/ is listed in the manifest and has the listed bytes."""
    if "content/manifest.json" not in files:
        raise ArchiveError("The site has no content/manifest.json")
    manifest = json.loads(files["content/manifest.json"])
    listed = {"content/manifest.json"}
    for row in manifest["files"]:
        name = "content/" + row["path"]
        if name not in files:
            raise ArchiveError(f"Manifest file is missing: {row['path']}")
        listed.add(name)
        check_row(files[name], row["bytes"], row["sha256"], row["path"])
        if "gzip" in row:
            want = row["gzip"]
            member = zlib.decompressobj(wbits=31)
            try:
                decoded = member.decompress(files[name], want["bytes"] + 1)
            except zlib.error as error:
                raise ArchiveError(f"Manifest mismatch: {row['path']} ({error})") from error
            if not member.eof or member.unused_data:
                raise ArchiveError(f"Manifest mismatch (decoded): {row['path']}")
            check_row(decoded, want["bytes"], want["sha256"], f"{row['path']} (decoded)")
    unlisted = sorted(n for n in files if n.startswith("content/") and n not in listed)
    if unlisted:
        raise ArchiveError("Not listed in the manifest: " + ", ".join(unlisted))
    return manifest


def base_path(files):
    """The path that the build needs, from `<base href>` of index.html: "/" or "/name/", or None
    when the addresses are relative and the site works in any folder (from 1.3.0)."""
    if "index.html" not in files:
        raise ArchiveError("The site has no index.html")
    if b'<base href="./"' in files["index.html"]:
        return None
    found = re.search(rb'<base href="(/(?:[A-Za-z0-9_-]+/)*)"', files["index.html"])
    if not found:
        raise ArchiveError("index.html has no usable <base href>")
    return found.group(1).decode()


def notices(files, manifest):
    """The notices of the library as plain text, from its own legal.json."""
    name = f"content/{manifest['content_version']}/legal.json"
    if name + ".gz" in files:
        legal = json.loads(zlib.decompress(files[name + ".gz"], wbits=31))
    elif name in files:
        legal = json.loads(files[name])
    else:
        raise ArchiveError("The library has no legal.json")
    blocks = ["Notices of the rules library", legal["community_use_notice"], legal["product_identity"]]
    blocks += [f"{item['title']}\n\n{item['text']}" for item in legal["licenses"]]
    blocks += [f"{item['title']}\n{item['notice']}" for item in legal["section_15"]]
    return ("\n\n".join(blocks) + "\n").encode()


def label(version, library=None):
    """What names a release in its files: the app version, and for a library release the corpus tag."""
    return version if library is None else f"{version}-library-{library}"


def release_tag(version, library=None):
    return f"v{version}" if library is None else f"library-{library}"


def readme(version, manifest, base):
    # A relative build keeps the folder of the earlier archives, so the same command gives the
    # same address, and with it the library that a browser already holds there.
    site = "cast-iron" if base is None else base.strip("/") or "site"
    start = "" if base != "/" else " --directory site"
    if base is None:
        where = f"""The site works in any folder of a web server, and only on http://localhost or over HTTPS,
because a browser gives offline storage to no other address. Any static file server will do. It
must send the .gz files as they are, without a Content-Encoding header, and must send an address
of the folder without its last "/" on to the address with it. Do not put two copies on one
host name and port: they would share one library in the browser."""
    else:
        where = f"""The site works only at the path {base} and only on http://localhost or over HTTPS, because a
browser gives offline storage to no other address. Any static file server will do. It must send
the .gz files as they are, without a Content-Encoding header."""
    address = base or "/cast-iron/"
    return f"""Cast Iron {version}: the site as it was published

Cast Iron is an offline reference for the Pathfinder First Edition rules. It is an unofficial
project. Paizo does not publish, endorse or approve it.

This archive holds the app and its rules library (corpus {manifest.get('corpus_tag', 'unknown')}).

  {site}/        the site, unchanged
  LICENSE      the license of the code (MIT)
  LICENSES/    the license texts and what each one covers
  NOTICE.txt   the notices of the rules library

Serve it

{where}

For example, in this folder:

  python3 -m http.server 8000 --bind 127.0.0.1{start}

Then open http://localhost:8000{address} and install the library. After that the server is not needed.
Keep the same address: a browser keeps the library for one address and port.
""".encode()


def git_licenses(ref):
    """LICENSE and LICENSES/ as they are at `ref`, so later edits do not change an old archive."""
    def git(*args):
        result = subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True)
        if result.returncode:
            raise ArchiveError(result.stderr.decode().strip())
        return result.stdout

    names = git("ls-tree", "-r", "--name-only", ref, "--", *LICENSE_PATHS).decode().split("\n")
    names = [name for name in names if name]
    if "LICENSE" not in names or not any(name.startswith("LICENSES/") for name in names):
        raise ArchiveError(f"{ref} has no LICENSE and LICENSES/")
    return {name: git("show", f"{ref}:{name}") for name in names}


def write_archive(path, members):
    """A tar with sorted names and a fixed owner, mode and time."""
    folders = {str(parent) for name in members for parent in PurePosixPath(name).parents}
    folders.discard(".")
    with tarfile.open(path, "w:", format=tarfile.PAX_FORMAT) as tar:
        for name in sorted(folders | members.keys()):
            info = tarfile.TarInfo(name)
            info.mtime = info.uid = info.gid = 0
            if name in members:
                info.mode, info.size = 0o644, len(members[name])
                tar.addfile(info, io.BytesIO(members[name]))
            else:
                info.type, info.mode = tarfile.DIRTYPE, 0o755
                tar.addfile(info)


def archive_name(version, library=None):
    return f"cast-iron-site-v{label(version, library)}.tar"


def prepared_name(version, library=None):
    return f"prepared-cast-iron-{label(version, library)}.zip"


def write_digest(path):
    with path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    Path(f"{path}.sha256").write_text(f"{digest}  {path.name}\n")
    return digest


def released_site(source, version, library=None):
    """The files and the manifest of the site, which must be the site of `version`. A library
    release must hold the library of the corpus `library`."""
    files = read_site(source)
    manifest = verify_library(files)
    if library is not None and manifest.get("corpus_tag") != library:
        raise ArchiveError(f"The site holds the library of {manifest.get('corpus_tag')}, not {library}")
    # v1.0.0 has no list of its releases.
    if "changelog.json" in files:
        built = json.loads(files["changelog.json"])[0]["version"]
        if built != version:
            raise ArchiveError(f"The site is version {built}, not {version}")
    return files, manifest


def same_app(files, app_archive, version, folder):
    """A library release publishes the app of `version` again: every file outside content/."""
    prefix = f"cast-iron-{version}/{folder}/"
    app = {name[len(prefix):]: data for name, data in read_site(app_archive).items() if name.startswith(prefix)}
    if not app:
        raise ArchiveError(f"{app_archive} is not the site archive of version {version}")
    wanted, held = ({name: data for name, data in side.items() if not name.startswith("content/")}
                    for side in (app, files))
    differ = sorted(name for name in wanted.keys() | held.keys() if wanted.get(name) != held.get(name))
    if differ:
        raise ArchiveError(f"The app differs from that of v{version} in: " + ", ".join(differ[:5]))


def build_prepared(page, source, version, output, library=None):
    site, _ = released_site(source, version, library)
    held = library_reader.page_files(page)
    app = held.pop("app.wasm", b"")
    if not app.startswith(b"\0asm"):
        raise ArchiveError("The page holds no app")
    beside = {"changelog.json", "crate-licenses.txt"}
    wanted = {name: data for name, data in site.items() if name.startswith("content/") or name in beside}
    if not beside <= wanted.keys():
        raise ArchiveError("The site has no notes or notices to compare with")
    differ = sorted(name for name in wanted.keys() | held.keys() if wanted.get(name) != held.get(name))
    if differ:
        raise ArchiveError("The page and the site differ in: " + ", ".join(differ[:5]))

    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    path = output / prepared_name(version, library)
    info = zipfile.ZipInfo(path.with_suffix(".html").name, (1980, 1, 1, 0, 0, 0))
    info.create_system, info.external_attr = 3, 0o100644 << 16
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr(info, Path(page).read_bytes(), zipfile.ZIP_DEFLATED, 9)
    return path, write_digest(path)


def build(source, version, output, licenses, library=None, app_archive=None):
    files, manifest = released_site(source, version, library)
    base = base_path(files)
    top = f"cast-iron-{label(version, library)}"
    site = "cast-iron" if base is None else base.strip("/") or "site"
    if library is not None:
        if app_archive is None:
            raise ArchiveError("A library release needs the site archive of its app version")
        same_app(files, app_archive, version, site)
    members = {f"{top}/{site}/{name}": data for name, data in files.items()}
    extra = {"README.txt": readme(version, manifest, base), "NOTICE.txt": notices(files, manifest), **licenses}
    for name, data in extra.items():
        if f"{top}/{name}" in members:
            raise ArchiveError(f"The site already has {name}")
        members[f"{top}/{name}"] = data

    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    path = output / archive_name(version, library)
    write_archive(path, members)
    return path, write_digest(path)


def missing_assets(version, names, library=None):
    files = [archive_name(version, library)]
    if tuple(map(int, version.split("."))) >= FIRST_PREPARED:
        files.append(prepared_name(version, library))
    return [name for file in files for name in (file, file + ".sha256") if name not in names]


def check(version, library=None):
    tag = release_tag(version, library)
    result = subprocess.run(
        ["gh", "release", "view", tag, "--repo", REPOSITORY, "--json", "assets"],
        capture_output=True, text=True,
    )
    if result.returncode:
        raise ArchiveError(f"Cannot read the release {tag}: {result.stderr.strip()}")
    names = {asset["name"] for asset in json.loads(result.stdout)["assets"]}
    missing = missing_assets(version, names, library)
    if missing:
        raise ArchiveError(f"The release {tag} does not hold: {', '.join(missing)}")
    print(f"The release {tag} holds its archives and their hash files.")


def version_number(text):
    found = re.fullmatch(r"v?(\d+\.\d+\.\d+)", text)
    if not found:
        raise argparse.ArgumentTypeError(f"not a version such as 1.4.2: {text}")
    return found.group(1)


def corpus_tag(text):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", text):
        raise argparse.ArgumentTypeError(f"not a corpus tag such as v1.2.10: {text}")
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    build_parser = commands.add_parser("build", help="write the archive and its hash file")
    build_parser.add_argument("input", help="the Pages artifact.tar or the folder of a built site")
    build_parser.add_argument("version", type=version_number)
    build_parser.add_argument("output", help="the folder for the two files")
    build_parser.add_argument("--ref", help="where LICENSE and LICENSES/ come from (default: the release's tag)")
    build_parser.add_argument("--app-archive", help="with --library: the site archive of the app version")
    prepared_parser = commands.add_parser("prepared", help="write the zip of the single HTML file and its hash file")
    prepared_parser.add_argument("page", help="the file that cargo xtask single-file wrote")
    prepared_parser.add_argument("input", help="the site of the same release: the Pages artifact.tar or a folder")
    prepared_parser.add_argument("version", type=version_number)
    prepared_parser.add_argument("output", help="the folder for the two files")
    check_parser = commands.add_parser("check", help="fail when the GitHub release lacks the files")
    check_parser.add_argument("version", type=version_number)
    for command in (build_parser, prepared_parser, check_parser):
        command.add_argument("--library", type=corpus_tag, help="the corpus tag of a library release")
    args = parser.parse_args()
    if args.command == "build" and (args.library is None) != (args.app_archive is None):
        parser.error("--library and --app-archive go together")
    try:
        if args.command == "check":
            check(args.version, args.library)
        elif args.command == "prepared":
            path, digest = build_prepared(args.page, args.input, args.version, args.output, args.library)
            print(f"{digest}  {path}")
        else:
            licenses = git_licenses(args.ref or release_tag(args.version, args.library))
            path, digest = build(args.input, args.version, args.output, licenses, args.library, args.app_archive)
            print(f"{digest}  {path}")
    except (ArchiveError, OSError, tarfile.TarError, ValueError, KeyError, zlib.error) as error:
        print(f"release-archive: {error!r}" if isinstance(error, KeyError) else f"release-archive: {error}", file=sys.stderr)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
