#!/usr/bin/env python3
"""Compile and verify the original German reader acceptance packs locally."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile


FIXTURES = Path(__file__).resolve().parent / "fixtures" / "german-reader"


def native(action, english, *args):
    return subprocess.run(
        ["cargo", "xtask", "language-pack", action, english, *args],
        capture_output=True,
        text=True,
    )


def checked(action, english, *args):
    result = native(action, english, *args)
    if result.returncode:
        raise SystemExit(result.stderr)
    return result.stdout


def expect_lookup(pack, title, target, actual):
    expected = [target] if target else None
    if actual != expected:
        raise SystemExit(f"{pack.name}: {title!r} returned {actual}, expected {expected}")
    print(f"{pack.name}: {title!r} → {actual}", flush=True)


def expect_rejection(english, pack, reason):
    result = native("check-pilot", english, pack)
    if not result.returncode or reason not in result.stderr:
        raise SystemExit(f"{pack.name}: expected {reason!r}\n{result.stdout}{result.stderr}")
    print(f"{pack.name}: rejected ({reason})", flush=True)


def build(english, output):
    initial = output / "initial"
    replacement = output / "replacement"
    checked("compile-pilot", english, FIXTURES / "initial", initial)

    with tempfile.TemporaryDirectory(dir=output) as work:
        source = Path(work) / "replacement"
        shutil.copytree(FIXTURES / "initial", source)
        for relative in ["pack.toml", "records/light.translation"]:
            shutil.copyfile(FIXTURES / "replacement" / relative, source / relative)
        checked("compile-pilot", english, source, replacement)

    corrupt = output / "corrupt"
    shutil.copytree(replacement, corrupt)
    chunk = corrupt / "entries-000000.json.gz"
    payload = chunk.read_bytes()
    chunk.write_bytes(payload[:-1] + bytes([payload[-1] ^ 1]))

    incompatible = output / "incompatible"
    shutil.copytree(replacement, incompatible)
    manifest_path = incompatible / "manifest.json"
    manifest = json.loads(manifest_path.read_bytes())
    digest = manifest["base"]["manifest_sha256"]
    first = "1" if digest[0] == "0" else "0"
    manifest["base"]["manifest_sha256"] = first + digest[1:]
    manifest_path.write_text(
        json.dumps(manifest, ensure_ascii=False, separators=(",", ":")), encoding="utf-8"
    )

    for pack in [initial, replacement]:
        result = native("check-pilot", english, pack)
        if result.returncode:
            raise SystemExit(result.stderr)
        print(f"{pack.name}: {result.stderr.strip()}", flush=True)
        coverage = json.loads((pack / "manifest.json").read_bytes())["coverage"]
        expected = {"translated_entries": 6, "titles": 4, "bodies": 2, "sections": 2, "draft": 1, "stale": 0}
        if any(coverage[key] != count for key, count in expected.items()):
            raise SystemExit(f"{pack.name}: unexpected coverage {coverage}")
    for title in ["  BURNING   Hands ", "Flammenfächer"]:
        actual = json.loads(checked("lookup-pilot", english, initial, title))
        expect_lookup(initial, title, "ref/spell/burning-hands", actual)

    # The verifier has already reconstructed and checked these sidecars.
    initial_lookup = json.loads((initial / "lookup.json").read_bytes())
    replacement_lookup = json.loads((replacement / "lookup.json").read_bytes())
    expect_lookup(initial, "Lichtschein", "ref/spell/light", initial_lookup.get("lichtschein"))
    for title in ["Entwurf: Magiegespür", "Saving Throws"]:
        expect_lookup(initial, title, None, initial_lookup.get(title.lower()))
    expect_lookup(
        replacement, "Lichtfunke", "ref/spell/light", replacement_lookup.get("lichtfunke")
    )
    expect_lookup(replacement, "Lichtschein", None, replacement_lookup.get("lichtschein"))
    expect_rejection(english, corrupt, "stored size or hash mismatch")
    expect_rejection(english, incompatible, "requires a different English manifest")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("english", nargs="?", type=Path, default=Path("generated/content"))
    args = parser.parse_args()
    cache = Path(".cache/language-packs")
    cache.mkdir(parents=True, exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix="german-reader-", dir=cache)).resolve()
    print(f"German reader sample folders: {output}", flush=True)
    build(args.english.resolve(), output)


if __name__ == "__main__":
    main()
