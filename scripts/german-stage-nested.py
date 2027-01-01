#!/usr/bin/env python3
"""Stage a pinned German Foundry archive for offline research."""
import argparse
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import re
import stat
import tempfile
import zipfile

REVISION = "11.5.2"
ARCHIVE_SHA256 = "9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3"
MAX_BYTES = 32 * 1024 * 1024
SCHEMA_VERSION = 1

ACTION = {
    **dict.fromkeys(("attackName", "description", "duration", "name", "range",
                     "save", "spellArea", "spellEffect", "target"), str),
    "conditionals": [{"name": str}],
    "effectNotes": [str],
    "footNotes": [str],
}
RECORD = {
    **dict.fromkeys(("alignment", "description", "instruction", "instructions",
                     "materials", "materialsFocus", "name", "unidentifiedDescription",
                     "unidentifiedName"), str),
    "actions": [ACTION],
    "contextNotes": [{"text": str}],
    "pages": {"*": {"name": str, "text": str}},
    "results": {"*": str},
}
METADATA = {"label": str, "folders": {"*": str}, "mapping": {"*": (str, {
    "path": str, "converter": str,
})}}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"),
                      allow_nan=False).encode("utf-8")


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON object key")
        result[key] = value
    return result


def decode(raw):
    value = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object)
    canonical(value)  # Reject non-finite numbers and unpaired Unicode surrogates.
    if not isinstance(value, dict):
        raise ValueError("expected a JSON object")
    return value


def checked_members(archive):
    members = {}
    total = 0
    for item in archive.infolist():
        name = item.filename.rstrip("/")
        parts = name.split("/")
        mode = stat.S_IFMT(item.external_attr >> 16)
        expected_mode = stat.S_IFDIR if item.is_dir() else stat.S_IFREG
        if (item.orig_filename != item.filename or name in members
                or any(not re.fullmatch(r"[A-Za-z0-9_.-]+", part)
                       or part in (".", "..") for part in parts)
                or mode not in (0, expected_mode) or item.flag_bits & 1):
            raise ValueError("unsafe or duplicate ZIP member")
        total += item.file_size
        if total > MAX_BYTES or len(members) >= 1024:
            raise ValueError("ZIP exceeds staging limits")
        members[name] = item
    for name in members:
        parts = name.split("/")
        for end in range(1, len(parts)):
            parent = members.get("/".join(parts[:end]))
            if parent is not None and not parent.is_dir():
                raise ValueError("ZIP member has a file as its parent")
    return members


def pointer(path, key):
    return path + "/" + key.replace("~", "~0").replace("/", "~1")


def inspect(value, schema, path, shape, counts, issues, required=()):
    kind = type(value).__name__
    counts[shape, kind] += 1
    if isinstance(schema, tuple):
        schema = next((option for option in schema
                       if type(value) is (dict if isinstance(option, dict) else option)), None)
    expected = type(schema) if isinstance(schema, (dict, list)) else schema
    if type(value) is not expected:
        issues.append({"path": path, "status": "unsupported", "type": kind})
    if isinstance(value, str) and not value.strip():
        issues.append({"path": path, "status": "blank"})
    if isinstance(value, (dict, list)) and not value:
        issues.append({"path": path, "status": "empty"})
    if isinstance(value, dict):
        fields = schema if isinstance(schema, dict) else {}
        for key in required:
            if key not in value:
                issues.append({"path": pointer(path, key), "status": "missing"})
        for key, child in sorted(value.items()):
            child_schema = fields.get(key, fields.get("*"))
            group = key if key in fields else "*"
            child_required = ("name", "text") if shape == "/pages" else ()
            inspect(child, child_schema, pointer(path, key), pointer(shape, group),
                    counts, issues, child_required)
    if isinstance(value, list):
        child_schema = schema[0] if isinstance(schema, list) else None
        child_required = ("name",) if child_schema is ACTION else ()
        for index, child in enumerate(value):
            inspect(child, child_schema, pointer(path, str(index)), pointer(shape, "*"),
                    counts, issues, child_required)


def stage(raw, revision, expected_sha, expected_files, expected_keys):
    archive_sha = sha(raw)
    if archive_sha != expected_sha:
        raise ValueError("archive SHA-256 differs from the pin")
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        members = checked_members(archive)
        module = decode(archive.read(members["module.json"]))
        if module.get("version") != revision:
            raise ValueError("module revision differs from the pin")
        files = []
        records = []
        coverage = []
        for name, item in sorted(members.items()):
            if item.is_dir() or not name.startswith("translations/"):
                continue
            if not re.fullmatch(r"translations/[A-Za-z0-9_.-]+\.json", name):
                raise ValueError("unexpected translation ZIP member")
            source = archive.read(item)
            document = decode(source)
            entries = document.pop("entries", None)
            if not isinstance(entries, dict):
                raise ValueError(f"{name} has no entries object")
            pack = Path(name).stem
            counts = Counter()
            issue_counts = Counter()
            metadata_issues = []
            inspect(document, METADATA, "", "/metadata", counts, metadata_issues)
            issue_counts.update(issue["status"] for issue in metadata_issues)
            files.append({"source_path": name, "pack": pack, "sha256": sha(source),
                          "entry_count": len(entries), "metadata": document,
                          "metadata_issues": metadata_issues})
            for key, value in sorted(entries.items()):
                issues = []
                required = ("name", "pages") if pack == "pf1.rules" else ("name", "description")
                schema = str if pack.endswith("._packs-folders") else RECORD
                inspect(value, schema, "", "", counts, issues, required if schema is RECORD else ())
                issue_counts.update(issue["status"] for issue in issues)
                # Match the record digests from the existing Foundry inventory.
                digest = sha(json.dumps(value, ensure_ascii=False, sort_keys=True).encode("utf-8"))
                records.append({"source_path": name, "pack": pack, "key": key,
                                "translation_sha256": digest,
                                "value": value, "issues": issues})
            coverage.append({"source_path": name, "entry_count": len(entries),
                             "issues": dict(issue_counts),
                             "nodes": [{"shape": shape, "type": kind, "count": count}
                                       for (shape, kind), count in sorted(counts.items())]})
        if (len(files), len(records)) != (expected_files, expected_keys):
            raise ValueError("translation file or entry count differs from the pin")
    manifest = {"schema_version": SCHEMA_VERSION, "revision": revision,
                "archive_sha256": archive_sha, "files": files}
    summary = {"schema_version": SCHEMA_VERSION, "revision": revision,
               "archive_sha256": archive_sha, "file_count": len(files),
               "entry_count": len(records), "files": coverage}
    return manifest, records, summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    try:
        with args.archive.open("rb") as archive:
            raw = archive.read(MAX_BYTES + 1)
        if len(raw) > MAX_BYTES:
            raise ValueError("archive exceeds staging limit")
        manifest, records, summary = stage(raw, REVISION, ARCHIVE_SHA256, 26, 10436)
        with tempfile.TemporaryDirectory(prefix="cast-iron-german-stage-", dir="/tmp",
                                         delete=False) as directory:
            output = Path(directory)
            (output / "manifest.json").write_bytes(canonical(manifest) + b"\n")
            (output / "coverage.json").write_bytes(canonical(summary) + b"\n")
            with (output / "records.jsonl").open("wb") as stream:
                for record in records:
                    stream.write(canonical(record) + b"\n")
    except (OSError, KeyError, ValueError, RecursionError, zipfile.BadZipFile) as error:
        parser.exit(1, f"staging failed: {error}\n")
    print(output)


if __name__ == "__main__":
    main()
