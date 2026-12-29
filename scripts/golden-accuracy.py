#!/usr/bin/env python3
"""Reconcile a built library and optionally draw the pre-registered #1346 sample."""

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import runpy

Library = runpy.run_path(str(Path(__file__).with_name("library-reader.py")))["Library"]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sample(ids, seed):
    """Rank the entire population without replacement, independent of shard order."""
    if not seed or len(ids) < 300:
        raise ValueError("A nonempty seed and at least 300 distinct entries are required")
    prefix = seed.encode("utf-8") + b"\0"
    return sorted(ids, key=lambda key: (digest(prefix + key.encode("utf-8")), key))[:300]


def audit(library, seed=None):
    coverage = library.read_json("coverage.json")
    catalog = library.read("catalog.bin")
    header = json.loads(catalog.split(b"\n", 1)[0])
    ids, kinds, books = set(), Counter(), Counter()
    for shard in library.entry_shards():
        for entry in library.read_json(shard):
            key = entry["id"]
            if key in ids:
                raise ValueError(f"Duplicate entry {key} in {shard}")
            ids.add(key)
            kinds[entry["kind"]] += 1
            books.update(entry["source_ids"])

    if not len(ids) == library.manifest["entry_count"] == header["count"]:
        raise ValueError("Entry counts disagree across shards, manifest and catalog")
    if dict(kinds) != coverage["by_kind"]:
        raise ValueError("Entry counts disagree with coverage by category")
    sources = {s["id"] for s in header["sources"]}
    if len(sources) != len(header["sources"]) or not books.keys() <= sources:
        raise ValueError("Catalog sources are duplicated or missing")
    rows = coverage["by_publication"]
    included = {row["source_id"]: row["included_entries"] for row in rows}
    # The import ledger also lists publications that contributed no current entries.
    if len(included) != len(rows) or Counter(included) != books:
        raise ValueError("Publication memberships disagree with coverage")

    log = coverage["excluded"]
    shown = [row for row in log if not row["reason"].startswith(("PSRD carry-over", "legacy alias"))]
    report = {
        "content_version": library.version,
        "manifest_sha256": digest(library.stored("manifest.json")),
        "catalog_sha256": digest(catalog),
        "entries": len(ids),
        "catalog_sources": len(sources),
        "publication_memberships": books.total(),
        "publication_rows_including_history": len(rows),
        "exclusion_log_rows": len(log),
        "reader_exclusions": len(shown),
        "distinct_source_paths": len({row["path"] for row in shown}),
        "reported_records": sum(row["records"] for row in shown),
        "rejection_rows": len(coverage["rejected"]),
        "resolved_rows": len(coverage["resolved"]),
    }
    if seed is not None:
        report.update(seed=seed, sample=sample(ids, seed))
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path, help="content directory or Prepared HTML")
    parser.add_argument("--seed", help="only after selecting the candidate and recording this seed")
    args = parser.parse_args()
    print(json.dumps(audit(Library(args.library), args.seed), indent=2))
