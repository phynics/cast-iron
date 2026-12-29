#!/usr/bin/env python3
"""Pack a release's sources for a private offline rebuild. See docs/continuity.md."""

import argparse
import gzip
import hashlib
import importlib
import json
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
    return commit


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
        for relative, digest in checks["files"].items():
            if sha256(folder / relative) != digest:
                raise ValueError(f"modified vendor file: {name}/{relative}")
        crate = tomllib.loads((folder / "Cargo.toml").read_text())["package"]
        inventory[name] = {
            "license": crate.get("license"),
            "license_file": crate.get("license-file"),
            "notice_candidates": sorted(
                path for path in checks["files"]
                if Path(path).name.lower().startswith(("license", "licence", "notice", "copying", "copyright"))
            ),
        }
    if set(inventory) != {path.name for path in (kit / "vendor").iterdir()}:
        raise ValueError("vendor directory differs from Cargo.lock")
    write_json(kit / "crates.json", inventory)
    return len(inventory)


def tool_versions(app, packages):
    """Record the external tools on PATH. Only the versions pinned by the app are constraints."""
    host = "x86_64-unknown-linux-gnu"
    if f"host: {host}" not in subprocess.check_output(["rustc", "-vV"], text=True).splitlines():
        raise ValueError(f"the rebuild instructions require {host}")
    toolchain = tomllib.loads((app / "rust-toolchain.toml").read_text())["toolchain"]
    setup = (app / ".github/actions/setup-build/action.yml").read_text()
    trunk = re.search(r'^\s*TRUNK_VERSION: "([\d.]+)"', setup, re.MULTILINE)
    bindgen = {p["version"] for p in packages if p["name"] == "wasm-bindgen"}
    if not trunk or len(bindgen) != 1:
        raise ValueError("cannot determine Trunk and wasm-bindgen pins")
    expected = {"rustc": toolchain["channel"], "cargo": toolchain["channel"],
                "trunk": trunk[1], "wasm-bindgen": bindgen.pop()}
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


def build(version, corpus, site, digest, output):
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
        write_json(kit / "kit.json", {
            "app": {"repository": package["repository"], "tag": tag, "commit": commit},
            "corpus": pin, **reference, "site_tar_sha256": digest,
            "cargo_lock_sha256": sha256(app / "Cargo.lock"),
            "vendored_crates": vendor(app, kit, packages),
            "tools_included": False, "redistribution_reviewed": False,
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
    args = parser.parse_args()
    try:
        path, digest = build(args.version, args.corpus, args.site, args.sha256, args.output)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.CalledProcessError,
            release.ArchiveError) as error:
        sys.exit(f"offline-kit: {error}")
    print(f"{digest}  {path}")


if __name__ == "__main__":
    main()
