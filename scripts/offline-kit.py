#!/usr/bin/env python3
"""Pack a release's sources for a private offline rebuild. See docs/continuity.md."""

import argparse
import gzip
import hashlib
import importlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

release = importlib.import_module("release-archive")
ROOT = Path(__file__).resolve().parents[1]


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def snapshot(repo, ref, path):
    """Resolve once. Neither the working tree nor the local name of the corpus tag matters."""
    git = ["git", "--no-replace-objects", "-C", repo]
    commit = subprocess.check_output([*git, "rev-parse", "--verify", ref + "^{commit}"], text=True).strip()
    subprocess.run([*git, "archive", "--format=tar", f"--output={path}", commit], check=True)
    # Local Git attributes can omit or rewrite files even at a pinned commit.
    tree = subprocess.check_output([*git, "ls-tree", "-rz", commit])
    with tarfile.open(path, "r:") as tar:
        check_export(tar, tree, "sha256" if len(commit) == 64 else "sha1")
    return commit


def check_export(tar, tree, algorithm):
    expected = {}
    for entry in tree.split(b"\0")[:-1]:
        header, name = entry.split(b"\t", 1)
        mode, kind, oid = header.decode().split()
        if kind != "blob":
            raise ValueError(f"unsupported Git object: {os.fsdecode(name)}")
        expected[os.fsdecode(name)] = mode, oid
    for member in tar:
        if member.isdir():
            continue
        if member.issym():
            mode, data = "120000", os.fsencode(member.linkname)
        elif member.isreg():
            mode = "100755" if member.mode & 0o111 else "100644"
            data = tar.extractfile(member).read()
        else:
            raise ValueError(f"unexpected Git archive member: {member.name}")
        blob = hashlib.new(algorithm, f"blob {len(data)}\0".encode())
        blob.update(data)
        if expected.pop(member.name, None) != (mode, blob.hexdigest()):
            raise ValueError(f"archive differs from Git tree: {member.name}")
    if expected:
        raise ValueError(f"archive omitted tracked file: {next(iter(expected))}")


def check_corpus(path, pin):
    """Hash the exported files in the order of xtask corpus-tree-hash, without a second copy."""
    with tarfile.open(path, "r:") as tar:
        listing = hashlib.sha256()
        for member in sorted(tar, key=lambda m: m.name):
            if member.isdir():
                continue
            if not member.isreg():
                raise ValueError(f"unexpected corpus member: {member.name}")
            digest = hashlib.file_digest(tar.extractfile(member), "sha256").hexdigest()
            listing.update(f"{digest}  {member.name}\n".encode())
    if listing.hexdigest() != pin["tree_sha256"]:
        raise ValueError("corpus tree hash differs from sources/corpus.toml")


def freeze_reference(site, digest, version, pin, kit):
    """Use the released library as the independent reference. Leave all binaries behind."""
    if sha256(site) != digest:
        raise ValueError("site archive SHA-256 mismatch")
    archive = release.read_site(site)
    top = f"cast-iron-{version}/"
    prefix = top + "cast-iron/"
    files = {name[len(prefix):]: data for name, data in archive.items() if name.startswith(prefix)}
    manifest = release.verify_library(files)
    if json.loads(files["changelog.json"])[0]["version"] != version or manifest["corpus_tag"] != pin["tag"]:
        raise ValueError("site version or corpus tag differs from the app")
    if archive[top + "NOTICE.txt"] != release.notices(files, manifest):
        raise ValueError("site notices differ from the library")
    (kit / "NOTICE.txt").write_bytes(archive[top + "NOTICE.txt"])
    (kit / "crate-licenses.txt").write_bytes(files["crate-licenses.txt"])
    (kit / "manifest.json").write_bytes(files["content/manifest.json"])
    # Rust embeds source locations in the WASM. Recover only a conventional CI registry
    # prefix. Otherwise use a short, stable label independent of the unpacking directory.
    prefixes = {
        prefix.decode()
        for name, data in files.items() if name.endswith("_bg.wasm")
        for prefix in re.findall(rb"/home/runner/\.cargo/registry/src/index\.crates\.io-[0-9a-f]{16}(?=/)", data)
    }
    return {"content_version": manifest["content_version"],
            "wasm_source_prefix": prefixes.pop() if len(prefixes) == 1 else "vendor"}


def vendor(app, kit, packages):
    # Cargo emits relative paths from the command's working directory. Its config in
    # the parent applies to app/ without changing the release's .cargo/config.toml.
    config = subprocess.check_output([
        "cargo", "vendor", "--frozen", "--versioned-dirs", "--manifest-path",
        app / "Cargo.toml", "vendor",
    ], cwd=kit)
    (kit / ".cargo").mkdir()
    (kit / ".cargo/config.toml").write_bytes(config)
    return crate_inventory(kit, packages)


def locked_files(kit, name, checksum):
    """Cargo may trust a cached archive and generate fresh checksums from its contents."""
    home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    cache = kit / home / "registry/cache"  # cargo vendor runs in kit
    for path in cache.glob(f"*/{name}.crate"):
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == checksum:
            break
    else:
        raise ValueError(f"missing or altered cached archive for {name} in {cache}")

    files = {}
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for member in tar:
            if member.isdir():
                continue
            root, _, relative = member.name.partition("/")
            if root != name or not relative or not member.isreg() or relative in files:
                raise ValueError(f"unexpected crate member: {member.name}")
            files[relative] = hashlib.file_digest(tar.extractfile(member), "sha256").hexdigest()
    return files


def carry_texts(kit, root, rows):
    """Copy the license texts that table rows name, each once, and check their bytes."""
    for row in rows:
        for text in row:
            source = root / "sources/license-texts" / f"{text['sha256']}.txt"
            if sha256(source) != text["sha256"]:
                raise ValueError(f"license text differs from its SHA-256: {source.name}")
            (kit / "license-texts").mkdir(exist_ok=True)
            shutil.copyfile(source, kit / "license-texts" / source.name)


def crate_notices(kit, inventory, root=ROOT):
    """A crate has its own license file, or a row of sources/crate-notices.toml."""
    table = {f"{row['name']}-{row['version']}": row for row in
             tomllib.loads((root / "sources/crate-notices.toml").read_text())["crate"]}
    missing, unresolved, used = [], [], []
    for name, crate in sorted(inventory.items()):
        # A license file is at the crate root or named by the manifest; src/license.rs is code.
        if any(path == crate["license_file"] or "/" not in path and not path.endswith(".rs")
               and path.lower().startswith(("license", "licence", "copying", "unlicense"))
               for path in crate["notice_candidates"]):
            continue
        row = table.get(name)
        if not row:
            missing.append(name)
            continue
        if row["declared"] != crate["license"]:
            raise ValueError(f"{name} declares {crate['license']}, its notice row {row['declared']}")
        if row["status"] not in ("complete", "incomplete") or (row["status"] == "complete" and not row["texts"]):
            raise ValueError(f"bad notice row: {name}")
        crate["table_notice"] = row
        used.append(row["texts"])
        if row["status"] == "incomplete":
            unresolved.append(name)
    if missing:
        raise ValueError("no license file and no row in sources/crate-notices.toml: " + ", ".join(missing))
    carry_texts(kit, root, used)
    return unresolved


def crate_inventory(kit, packages):
    """Check every locked package, including crates outside the WASM dependency tree."""
    inventory = {}
    for package in packages:
        if "source" not in package:
            continue
        name = f"{package['name']}-{package['version']}"
        folder = kit / "vendor" / name
        checks = json.loads((folder / ".cargo-checksum.json").read_bytes())
        if checks["package"] != package["checksum"]:
            raise ValueError(f"{name} checksum differs from Cargo.lock")
        expected = locked_files(kit, name, package["checksum"])
        actual = {str(f.relative_to(folder)): sha256(f) for f in folder.rglob("*")
                  if f.is_file() and f != folder / ".cargo-checksum.json"}
        # cargo vendor leaves out Git's ignore and attribute files.
        for missing in expected.keys() - actual.keys():
            if Path(missing).name in (".gitignore", ".gitattributes"):
                del expected[missing]
        if actual != expected or checks["files"] != actual:
            raise ValueError(f"vendor files differ from locked crate or checksum list: {name}")
        crate = tomllib.loads((folder / "Cargo.toml").read_text())["package"]
        inventory[name] = {
            "license": crate.get("license"),
            "license_file": crate.get("license-file"),
            "notice_candidates": sorted(
                path for path in actual
                if Path(path).name.lower().startswith(("license", "licence", "notice", "copying", "copyright", "authors"))
            ),
        }
    if set(inventory) != {path.name for path in (kit / "vendor").iterdir()}:
        raise ValueError("vendor directory differs from Cargo.lock")
    unresolved = crate_notices(kit, inventory)
    write_json(kit / "crates.json", inventory)
    return {"vendored_crates": len(inventory), "unresolved_notices": unresolved}


def app_pins(app, packages):
    """The tool versions that the tagged app names."""
    channel = tomllib.loads((app / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    setup = (app / ".github/actions/setup-build/action.yml").read_text()
    trunk = re.search(r'^\s*TRUNK_VERSION: "([\d.]+)"', setup, re.MULTILINE)
    trunk_sha256 = re.search(r'^\s*TRUNK_SHA256: ([0-9a-f]{64})$', setup, re.MULTILINE)
    bindgen = {p["version"] for p in packages if p["name"] == "wasm-bindgen"}
    if not trunk or len(bindgen) != 1:
        raise ValueError("cannot determine Trunk and wasm-bindgen pins")
    return {"rustc": channel, "cargo": channel, "trunk": trunk[1], "wasm-bindgen": bindgen.pop()}, \
        trunk_sha256 and trunk_sha256[1]


def carry_tools(kit, folder, app, packages, root=ROOT):
    """Copy the downloaded official archives of sources/offline-tools.toml into the kit.

    Binaryen's version is the default of the pinned Trunk, so the table pins it for that
    Trunk version; the app names no Binaryen version itself.
    """
    table = root / "sources/offline-tools.toml"
    tools = tomllib.loads(table.read_text())["tool"]
    pins, trunk_sha256 = app_pins(app, packages)
    pins["rust-std"] = pins["rust-std-wasm32"] = pins["rustc"]
    versions = {tool["name"]: tool["version"] for tool in tools}
    for name, version in pins.items():
        if versions.get(name) != version:
            raise ValueError(f"sources/offline-tools.toml needs {name} {version}, has {versions.get(name)}")
    if any(tool["name"] == "trunk" and tool["sha256"] != trunk_sha256 for tool in tools):
        raise ValueError("Trunk archive SHA-256 differs from the app's TRUNK_SHA256")
    (kit / "tools").mkdir()
    for tool in tools:
        name = tool["url"].rsplit("/", 1)[1]
        shutil.copyfile(folder / name, kit / "tools" / name)
        if sha256(kit / "tools" / name) != tool["sha256"]:
            raise ValueError(f"tool archive SHA-256 mismatch: {name}")
    carry_texts(kit, root, [tool.get("license_texts", []) for tool in tools])
    shutil.copyfile(table, kit / "offline-tools.toml")
    shutil.copyfile(root / "scripts/install-tools.sh", kit / "install-tools.sh")


def tool_versions(app, packages):
    """Record the external tools on PATH. Only the versions pinned by the app are constraints."""
    host = "x86_64-unknown-linux-gnu"
    if f"host: {host}" not in subprocess.check_output(["rustc", "-vV"], text=True).splitlines():
        raise ValueError(f"the rebuild instructions require {host}")
    toolchain = tomllib.loads((app / "rust-toolchain.toml").read_text())["toolchain"]
    expected, _ = app_pins(app, packages)
    observed = {}
    for tool in [*expected, "wasm-opt", "cc", "ld", "ar", "perl", "git", "bash", "tar",
                 "gzip", "sha256sum", "cmp", "python3"]:
        text = subprocess.check_output([tool, "--version"], text=True).strip()
        observed[tool] = text.splitlines()[0]
        if tool in expected and text.split()[1] != expected[tool]:
            raise ValueError(f"{tool} must be {expected[tool]}, found {observed[tool]}")
    for target in toolchain["targets"]:
        folder = subprocess.check_output(["rustc", "--print", "target-libdir", "--target", target], text=True)
        if not list(Path(folder.strip()).glob("libstd-*.rlib")):
            raise ValueError(f"missing Rust target: {target}")
    return {"host": host, "rust_toolchain": toolchain, "packing_host_versions": observed}


def write_kit(kit, path):
    """Include only regular files. Normalize the outer tar and gzip headers."""
    files = []
    for file in sorted(kit.rglob("*")):
        if file.is_symlink() or not (file.is_dir() or file.is_file()):
            raise ValueError(f"unexpected kit member: {file}")
        if file.is_file():
            files.append(file)
    sums = kit / "SHA256SUMS"
    sums.write_text("".join(f"{sha256(f)}  {f.relative_to(kit)}\n" for f in files))
    with path.open("wb") as stream, gzip.GzipFile(filename="", fileobj=stream, mode="wb", mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w|") as tar:
            for file in [*files, sums]:
                member = tarfile.TarInfo(f"{kit.name}/{file.relative_to(kit)}")
                member.mode = 0o755 if file.stat().st_mode & 0o111 else 0o644
                member.size = file.stat().st_size
                with file.open("rb") as source:
                    tar.addfile(member, source)


def build(version, corpus, site, digest, output, tools=None):
    tag = "v" + version
    name = "cast-iron-sources-" + tag
    output.mkdir(parents=True, exist_ok=True)
    result = output / f"{name}.tar.gz"
    if result.exists() or Path(f"{result}.sha256").exists():
        raise ValueError(f"choose a fresh output directory for {result.name}")
    with tempfile.TemporaryDirectory(dir=output) as temp:
        work = Path(temp).resolve()
        kit = work / name
        kit.mkdir()
        commit = snapshot(ROOT, "refs/tags/" + tag, kit / "app.tar")
        app = work / "app"
        with tarfile.open(kit / "app.tar") as source:
            source.extractall(app, filter="data")
        package = tomllib.loads((app / "Cargo.toml").read_text())["workspace"]["package"]
        if package["version"] != version:
            raise ValueError(f"{tag} does not match the workspace version")
        pin = tomllib.loads((app / "sources/corpus.toml").read_text())
        if not re.fullmatch("[0-9a-f]{40}", pin["commit"]):
            raise ValueError("expected a full corpus commit")
        snapshot(corpus, pin["commit"], kit / "corpus.tar")
        check_corpus(kit / "corpus.tar", pin)
        reference = freeze_reference(site, digest, version, pin, kit)
        packages = tomllib.loads((app / "Cargo.lock").read_text())["package"]
        if tools:
            carry_tools(kit, tools, app, packages)
        write_json(kit / "kit.json", {
            "app": {"repository": package["repository"], "tag": tag, "commit": commit},
            "corpus": pin, **reference, "site_tar_sha256": digest,
            "cargo_lock_sha256": sha256(app / "Cargo.lock"),
            **vendor(app, kit, packages),
            "tools_included": bool(tools), "redistribution_reviewed": False,
            **tool_versions(app, packages),
        })
        shutil.copyfile(ROOT / "docs/offline-kit.md", kit / "README.md")
        shutil.copyfile(ROOT / "scripts/rebuild-offline.sh", kit / "rebuild.sh")
        write_kit(kit, work / result.name)
        checksum = release.write_digest(work / result.name)
        (work / result.name).rename(result)
        (work / (result.name + ".sha256")).rename(f"{result}.sha256")
    return result, checksum


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", type=release.version_number)
    parser.add_argument("corpus", type=Path, help="local cast-iron-data Git repository")
    parser.add_argument("site", type=Path, help="released cast-iron-site-vX.Y.Z.tar")
    parser.add_argument("sha256", help="trusted SHA-256 of the released site tar")
    parser.add_argument("output", type=Path)
    parser.add_argument("--tools", type=Path,
                        help="folder with the downloaded archives of sources/offline-tools.toml")
    args = parser.parse_args()
    try:
        path, digest = build(args.version, args.corpus, args.site, args.sha256, args.output, args.tools)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.CalledProcessError,
            release.ArchiveError) as error:
        sys.exit(f"offline-kit: {error}")
    print(f"{digest}  {path}")


if __name__ == "__main__":
    main()
