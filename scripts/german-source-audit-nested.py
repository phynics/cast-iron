"""Measure private PRD source coverage and Core field gaps without generating translations."""
import argparse
from collections import Counter, defaultdict
from contextlib import closing
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sqlite3

P = runpy.run_path(str(Path(__file__).with_name("german-progress-nested.py")))
R, require = P["R"], P["require"]
CORE = "core-rulebook"


def inventory(db, books):
    """Count content once by exact title and ordered events, retaining every route."""
    routes = Counter()
    copies = defaultdict(list)
    for path, status, title, structure in db.execute("SELECT path,status,title,structure FROM page ORDER BY path"):
        routes[status] += 1
        if status == "content":
            copies[title, sha256(structure.encode()).hexdigest()].append(path)
    catalogue = Counter()
    unmapped = Counter()
    for book, kind, n in db.execute("SELECT book,kind,count(*) FROM catalogue GROUP BY book,kind"):
        if book in books:
            catalogue[books[book], kind] += n
        else:
            unmapped[book or "(unspecified)"] += n
    frontier = Counter(path.split("/")[1] for path, in db.execute("SELECT destination FROM frontier"))
    return dict(routes=routes, distinct_documents=len(copies), duplicate_paths=[v for v in copies.values() if len(v) > 1],
                frontier=frontier, unmapped_books=unmapped), catalogue


def audit(db, rows, records, books):
    source, catalogue = inventory(db, books)
    identities = defaultdict(set)
    hashes = {}
    leads = set()
    for key, digest, status, book in db.execute("""
        SELECT target,english_sha256,status,book FROM identity_map JOIN catalogue USING(kind,prd_id)
        UNION ALL SELECT target,english_sha256,status,'Grundregelwerk' FROM chapter_map
    """):
        require(hashes.setdefault(key, digest) == digest, "conflicting English hashes")
        publication = books.get(book)
        if publication:
            leads.add((key, publication))
        if publication == CORE:
            identities[key].add(status)
    mapped = set(books.values())
    totals = defaultdict(Counter)
    fields = defaultdict(Counter)
    core, seen, publications = [], set(), set()
    for row in rows:
        entry = row["entry"]
        key, kind = entry["id"], entry["kind"]
        require(key not in seen and hashes.get(key, row["english_sha256"]) == row["english_sha256"],
                "duplicate or stale English ID")
        seen.add(key)
        present = P["current"](row, records)
        sources = set(entry["source_ids"])
        publications.update(sources)
        eligible = R["english_fields"](row)
        require(present.keys() <= eligible.keys(), "ineligible German field")
        for book in sources & mapped:
            group = totals[book, kind]
            group["english"] += 1
            group["body_slots"] += int(("body",) in eligible)
            group["titles"] += int(("title",) in present)
            group["bodies"] += int(("body",) in present)
            group["indexed_or_chapter_lead"] += int((key, book) in leads)
        if CORE not in sources:
            continue
        for field in eligible:
            name = field[0]
            if name in ("sections", "display"):
                name += "." + field[-1]
            fields[name]["eligible"] += 1
            fields[name]["present"] += int(field in present)
        core.append(dict(target=key, kind=kind, english_sha256=row["english_sha256"],
                         evidence=sorted(identities.get(key, ())), present=sorted(present),
                         missing=sorted(eligible.keys() - present.keys())))
    require(hashes.keys() <= seen and records.keys() <= seen, "unknown English ID")
    require(set(books.values()) <= publications, "unknown publication")
    groups = []
    for book, kind in sorted(totals.keys() | catalogue.keys()):
        counts = totals[book, kind]
        n = catalogue[book, kind]
        groups.append(dict(book=book, kind=kind, catalogue=n, **counts,
                           one_to_one_body_ceiling=min(n, counts["body_slots"] - counts["bodies"])))
    return dict(source=source, groups=groups, core_fields=fields, core=core)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("database", "context", "tree", "evidence", "out"):
        parser.add_argument("--"+name, required=True, type=Path)
    args = parser.parse_args()
    require(not args.out.resolve().is_relative_to(Path(__file__).resolve().parents[1]),
            "keep the audit outside the checkout")
    books = R["read_json"](args.evidence)["books"]
    with closing(sqlite3.connect(args.database.resolve().as_uri()+"?mode=ro", uri=True)) as db:
        report = audit(db, R["context_rows"](args.context), R["read_tree"](args.tree)[1], books)
    with args.out.open("x", encoding="utf-8") as output:
        json.dump(report, output, ensure_ascii=False, sort_keys=True, indent=2)
    print(len(report["core"]), report["core_fields"])
    print(report["source"]["routes"], report["source"]["distinct_documents"], report["source"]["frontier"])


if __name__ == "__main__":
    main()
