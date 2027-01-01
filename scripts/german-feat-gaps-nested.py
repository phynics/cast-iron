#!/usr/bin/env python3
"""Summarize the local German feat study. See docs/research/german-feat-gaps.md."""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import tarfile

INVENTORY = runpy.run_path(str(Path(__file__).with_name("foundry-german-nested.py")))
SAMPLE = (
    "ref/feat/arcane-shield",
    "ref/feat/additional-traits",
    "ref/feat/accursed-hex",
    "ref/feat/second-chance",
    "ref/feat/snap-shot",
    "ref/carried/mythic-adventures/feats/power-attack/mythic",
)


def subtypes(path, records):
    result = {}
    with tarfile.open(path, "r|*") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            if len(parts) != 4 or not member.isfile() or not parts[-1].endswith(".yaml"):
                continue
            record_id = parts[-1].rsplit(".", 2)[-2]
            record = f"pf1.{parts[2]}.{record_id}"
            if record in records:
                raw = archive.extractfile(member).read().decode()
                match = re.search(r"^  subType: (.+)$", raw, re.M)
                result[record] = match[1] if match else None
    if result.keys() != records:
        raise ValueError("cross-pack record missing from the base archive")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("inventory", "corpus", "base", "german", "output"):
        parser.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()

    def load(name):
        return json.loads((args.inventory / f"{name}.json").read_text())

    metadata = load("inventory")
    for label, archive in (("corpus", args.corpus), ("foundry", args.base), ("german", args.german)):
        with archive.open("rb") as source:
            digest = hashlib.file_digest(source, "sha256").hexdigest()
        if metadata[label]["archive_sha256"] != digest:
            raise ValueError(f"{label} archive differs from the inventory")
        print(label, digest)
    if metadata["overrides_sha256"] is not None:
        raise ValueError("the baseline inventory must be generated without overrides")

    rows = {row["english_id"]: row for row in load("english") if row["kind"] == "feat"}
    gaps = {key: row for key, row in rows.items() if row["baseline"] == "remaining"}
    study = {row["english_id"]: row for row in load("dprd-study") if row["kind"] == "feat"}
    if gaps != {key: {k: v for k, v in row.items() if k != "review_foundry_first"}
                for key, row in study.items()}:
        raise ValueError("DPRD queue differs from the English baseline")
    records = load("foundry-records")
    cross_ids = {record for row in gaps.values() for record in row["elsewhere"]}
    if sum(len(row["elsewhere"]) for row in gaps.values()) != len(cross_ids):
        raise ValueError("expected one distinct record per cross-pack lead")
    subtype = subtypes(args.base, cross_ids)
    _, german = INVENTORY["read_german"](args.german, metadata["german"]["revision"])

    books = defaultdict(Counter)
    leads = []
    for key, row in sorted(rows.items()):
        for book in row["books"] or ["(unknown)"]:
            books[book]["total"] += 1
            books[book][row["baseline"]] += 1
            if key in gaps:
                bucket = "cross_pack" if row["elsewhere"] else "no_cross_pack"
                books[book][bucket] += 1
        for record in row["elsewhere"] if key in gaps else []:
            base = records[record]
            pack = base["pack"]
            payload = german.get(pack, {}).get(row["title"])
            if pack not in german:
                local_fields = "no pack"
            elif payload is None:
                local_fields = "no exact key"
            elif isinstance(payload, dict) and all(
                INVENTORY["meaningful"](payload.get(field)) for field in ("name", "description")
            ):
                local_fields = "name and description"
            else:
                local_fields = "incomplete or other shape"
            leads.append({
                "english_id": key, "record": record, "pack": pack, "type": base["type"],
                "subtype": subtype[record], "local_fields": local_fields,
            })

    baseline = Counter(row["baseline"] for row in rows.values())
    collisions = Counter(row["title"] for row in rows.values() if row["baseline"] == "ambiguous_exact")
    dedicated = {row["key"] for row in load("german") if row["pack"] == "pf1.feats"
                 and row["status"] != "excluded_out_of_scope"}
    print("Baseline", dict(sorted(baseline.items())))
    print("Exact collision group sizes", dict(sorted(Counter(collisions.values()).items())))
    for suffix in ("/teitr", "/mythic"):
        variants = Counter(row["baseline"] for key, row in rows.items() if key.endswith(suffix))
        print("ID suffix", suffix, dict(sorted(variants.items())))
    print("Dedicated keys with no exact English ID", len(dedicated - {row["title"] for row in rows.values()}))
    print("Reorder candidate methods", dict(Counter(
        method for row in rows.values() if row["baseline"] == "same_sorted_words"
        for method in row["candidates"].values()
    )))
    print("Foundry-first flags", sum(row["review_foundry_first"] for row in study.values()))
    for group, count in sorted(Counter((lead["pack"], lead["type"], lead["subtype"] or "",
                                        lead["local_fields"]) for lead in leads).items()):
        print(count, *group, sep="\t")
    print("Book associations", len(books), dict(sum(books.values(), Counter())))
    print("Book\tTotal\tStudy\tCross-pack\tNo cross-pack")
    ranked = sorted(books.items(), key=lambda item: (-item[1]["no_cross_pack"], item[0]))
    for book, count in ranked:
        print(book, count["total"], count["remaining"], count["cross_pack"], count["no_cross_pack"], sep="\t")
    sample = [rows[key] for key in SAMPLE]
    if any(row["baseline"] != "remaining" for row in sample):
        raise ValueError("sample no longer belongs to the study queue")
    args.output.write_text(json.dumps({"cross_pack": leads, "sample": sample}, indent=2) + "\n")


if __name__ == "__main__":
    main()
