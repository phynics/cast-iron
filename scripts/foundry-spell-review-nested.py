#!/usr/bin/env python3
"""Build local German spell review batches and validate explicit mapping decisions."""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import tarfile
import tomllib
import zipfile

INVENTORY = runpy.run_path(str(Path(__file__).with_name("foundry-german-nested.py")))
PACK = "pf1.spells"
VERSION = 1
MAPPING_FIELDS = {
    "english_id", "pack", "key", "record", "english_sha256", "translation_sha256", "evidence",
}


def read_json(path):
    return json.loads(path.read_bytes(), object_pairs_hook=INVENTORY["unique_object"])


def archive_digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def corpus_evidence(path, spells):
    """Read spell evidence from the corpus archive already verified by the inventory."""
    by_digest = {row["english_sha256"] for row in spells}
    publications, metadata = {}, {}
    variants = defaultdict(set)
    with tarfile.open(path, "r|*") as archive:
        for member in archive:
            relative = PurePosixPath(*PurePosixPath(member.name).parts[1:]).as_posix()
            if not member.isfile():
                continue
            if relative == "publications.toml":
                data = tomllib.loads(archive.extractfile(member).read().decode())
                publications = {row["id"]: row for row in data["publication"]}
            elif relative.startswith("entries/") and relative.endswith(".md"):
                data = archive.extractfile(member).read()
                if INVENTORY["sha"](data) in by_digest:
                    row = tomllib.loads(re.split(r"^\+\+\+\r?$", data.decode(), maxsplit=2, flags=re.M)[1])
                    metadata[row["id"]] = (relative, row.get("sources", []))
                    for relation in row.get("relations", []):
                        if relation["kind"] == "variant":
                            variants[row["id"]].add(relation["target"])
                            variants[relation["target"]].add(row["id"])
    evidence = {}
    for row in spells:
        identity = row["english_id"]
        source_file, citations = metadata[identity]
        evidence[identity] = {
            "corpus_file": source_file,
            "variant_ids": sorted(variants[identity]),
            "books": [
                {
                    "book": book,
                    "title": publications.get(book, {}).get("title"),
                    "printing": publications.get(book, {}).get("printing"),
                    "citations": [cite for cite in citations if cite["publication"] == book],
                }
                for book in row["books"]
            ],
        }
    return evidence


def is_spell_record(row):
    return row.get("pack") == PACK and row.get("type") == "spell" and row.get("category") == "items"


def load_decisions(path, snapshots, english, german, records):
    if path is None:
        return {"mappings": [], "exclusions": []}
    document = read_json(path)
    if not isinstance(document, dict) or set(document) != {"format_version", "snapshots", "mappings", "exclusions"}:
        raise ValueError("expected a decision file based on decisions-template.json")
    if document["format_version"] != VERSION or document["snapshots"] != snapshots:
        raise ValueError("stale decision file: worksheet version or snapshot evidence changed")
    overrides = {name: document[name] for name in ("mappings", "exclusions")}
    for name, rows in overrides.items():
        if not isinstance(rows, list):
            raise ValueError(f"{name} must be a list")
        for row in rows:
            if not isinstance(row, dict) or any(not isinstance(value, str) for value in row.values()):
                raise ValueError(f"{name} must contain objects with string fields")
            fields = set(row)
            if name == "mappings":
                if fields != MAPPING_FIELDS:
                    raise ValueError("mapping fields must match the inventory override contract")
                if not is_spell_record(records.get(row["record"], {})):
                    raise ValueError(f"mapping requires a dedicated spell item: {row['record']}")
            elif fields not in ({"english_id", "evidence"}, {"pack", "key", "evidence"}):
                raise ValueError("exclusion requires evidence and either an English ID or a pack and key")
            if "english_id" in row and english.get(row["english_id"], {}).get("kind") != "spell":
                raise ValueError(f"unknown English spell ID: {row['english_id']}")
            if "pack" in row and row["pack"] != PACK:
                raise ValueError("decisions must target the dedicated German spell pack")
    INVENTORY["validate_overrides"](overrides, english, german, records)
    overrides["mappings"].sort(key=lambda row: (row["english_id"], row["record"]))
    overrides["exclusions"].sort(key=lambda row: (row.get("english_id", ""), row.get("key", "")))
    return overrides


def candidate_status(leads):
    exact = [lead for lead in leads if lead["method"] == "exact"]
    strongest = exact or [lead for lead in leads if lead["same_sorted_words"]]
    if len(strongest) > 1:
        return "ambiguous"
    if not strongest:
        return "unresolved"
    lead = strongest[0]
    reverse = lead["exact_english_ids"] if exact else lead["same_sorted_words_english_ids"]
    if len(reverse) > 1 or len(lead["dedicated_records"]) > 1:
        return "ambiguous"
    if not lead["dedicated_records"]:
        return "unresolved"
    return "unique_exact" if exact else "reordered"


def build_rows(spells, translations, records, evidence):
    tokens = INVENTORY["match_keys"]
    exact_ids, word_ids, reviewed_ids = defaultdict(list), defaultdict(list), defaultdict(list)
    for row in spells:
        identity, title = row["english_id"], row["title"]
        exact_ids[title].append(identity)
        word_ids[tokens(title)["reordered"]].append(identity)
        for mapping in row["reviewed"]:
            reviewed_ids[mapping["record"]].append(identity)
    for row in spells:
        identity = row["english_id"]
        leads = []
        # Include explicit mappings even if the inventory found no title similarity.
        keys = set(row["candidates"]) | {mapping["key"] for mapping in row["reviewed"]}
        for key in sorted(keys):
            source = translations[key]
            word_key = tokens(key)["reordered"]
            leads.append({
                "pack": PACK,
                "key": key,
                "method": row["candidates"].get(key),
                "same_sorted_words": bool(word_key) and word_key == tokens(row["title"])["reordered"],
                "exact_english_ids": exact_ids.get(key, []),
                "same_sorted_words_english_ids": word_ids.get(word_key, []) if word_key else [],
                "translation_sha256": source["translation_sha256"],
                "dedicated_records": [records[r] for r in source["dedicated_base"]],
                "other_records": [records[r] for r in source["elsewhere"]],
                "other_english_leads": sorted(set(source["candidates"]) - {identity}),
                "exclusion": source["exclusion"],
            })
        yield {
            "english_id": identity,
            "title": row["title"],
            "english_sha256": row["english_sha256"],
            **evidence[identity],
            "inventory_baseline": row["baseline"],
            "candidate_status": candidate_status(leads),
            "decision_status": "reviewed" if row["reviewed"] else "excluded" if row["exclusion"] else "pending",
            "reviewed": [dict(mapping, english_ids_for_record=reviewed_ids[mapping["record"]])
                         for mapping in row["reviewed"]],
            "exclusion": row["exclusion"],
            "candidates": leads,
            "exact_title_records": [records[r] for r in row["dedicated_base"] + row["elsewhere"]],
        }


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, sort_keys=True, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("corpus", "base", "german", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--pin", type=Path, default=Path("sources/corpus.toml"))
    parser.add_argument("--base-revision", default="v11.11")
    parser.add_argument("--german-revision", default="11.5.2")
    parser.add_argument("--decisions", type=Path)
    parser.add_argument("--batch-size", type=int, default=100)
    args = parser.parse_args()
    if args.batch_size < 1:
        parser.error("--batch-size must be positive")
    try:
        pin = tomllib.loads(args.pin.read_text())
        snapshots = {
            "corpus": dict(pin, archive_sha256=archive_digest(args.corpus)),
            "foundry": {"revision": args.base_revision, "archive_sha256": archive_digest(args.base)},
            "german": {"revision": args.german_revision, "archive_sha256": archive_digest(args.german)},
        }
        english, _ = INVENTORY["read_corpus"](args.corpus, pin)
        records = INVENTORY["read_base"](args.base)
        _, german = INVENTORY["read_german"](args.german, args.german_revision)
        overrides = load_decisions(args.decisions, snapshots, english, german, records)
        reports = INVENTORY["audit"](english, records, german, overrides)
        spells = [row for row in reports["english"] if row["kind"] == "spell"]
        translations = {row["key"]: row for row in reports["german"] if row["pack"] == PACK}
        rows = list(build_rows(spells, translations, records, corpus_evidence(args.corpus, spells)))
        args.output.mkdir(parents=True)
        batches = []
        for start in range(0, len(rows), args.batch_size):
            batch = rows[start:start + args.batch_size]
            name = f"batch-{len(batches) + 1:04d}.json"
            write_json(args.output / name, batch)
            batches.append({"file": name, "rows": len(batch), "first_id": batch[0]["english_id"],
                            "last_id": batch[-1]["english_id"]})
        write_json(args.output / "summary.json", {
            "english_spell_ids": len(rows),
            "candidate_statuses": Counter(row["candidate_status"] for row in rows),
            "decision_statuses": Counter(row["decision_status"] for row in rows),
            "inventory_baseline": Counter(row["inventory_baseline"] for row in rows),
            "batches": batches,
        })
        write_json(args.output / "decisions-template.json", {
            "format_version": VERSION, "snapshots": snapshots, "mappings": [], "exclusions": [],
        })
        if args.decisions is not None:
            write_json(args.output / "validated-overrides.json", overrides)
    except (OSError, ValueError, KeyError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(1, f"spell review failed: {error}\n")


if __name__ == "__main__":
    main()
