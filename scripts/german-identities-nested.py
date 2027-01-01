"""Corroborate missing PRD titles against a pinned, local Decemvirate index."""
import argparse
from collections import Counter, defaultdict
from pathlib import Path
import re
import runpy
import sqlite3
from urllib.parse import unquote

prd = runpy.run_path(str(Path(__file__).with_name("german-prd-nested.py")))
require, decode = prd["require"], prd["decode"]
PIN = "24e722d2ff6767f54ee47584ec0bcf2af0587e08620dc6492b95e235aad99215"
BOOKS = {
    "GRW": "core-rulebook", "EXP": "advanced-players-guide", "ABR": "ultimate-magic",
    "ABR II": "ultimate-combat", "ABR III": "advanced-race-guide", "ABR IV": "ultimate-campaign",
    "ABR V": "mythic-adventures", "ABR VI": "advanced-class-guide",
    "ABR VII": "occult-adventures", "ABR VIII": "ultimate-intrigue",
}


def key(text):
    return " ".join(text.split()).casefold()


def pairs(path):
    require(prd["sha"](path.read_bytes()) == PIN, "unexpected Decemvirate database revision")
    db = sqlite3.connect(path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
    try:
        for kind in ("Feat", "Spell"):
            urls = defaultdict(list)
            for ident, url in db.execute(f"SELECT German{kind}ID, URL FROM German{kind}URLs"):
                urls[ident].append(url)
            for ident, english, german, book in db.execute(
                    f"SELECT rowid, EnglishName, GermanName, Book FROM German{kind}s ORDER BY rowid"):
                yield kind.lower(), ident, english, german, book, urls[ident]
    finally:
        db.close()


def reconcile(entries, rows, evidence, report, bilingual):
    by_name, by_page = defaultdict(list), defaultdict(list)
    reserved = {(r["kind"], page) for r in report.values() for page in r["leads"]}
    decisions = {x["target"] for x in evidence["reviews"]}
    for review in evidence["reviews"]:
        if review["decision"] == "confirmed":
            reserved.add((report[review["target"]]["kind"], review["page"]))
    for target, entry in entries.items():
        by_name[entry["kind"], key(entry["title"])].append(target)
    for (kind, page), row in rows.items():
        by_page[kind, evidence["books"].get(row["book"]), key(row["title"])].append(page)
    candidates, audit = [], []
    for kind, ident, english, german, book, urls in bilingual:
        item = dict(kind=kind, row=ident, status="no unique English identity")
        audit.append(item)
        publication = BOOKS.get(book)
        if not publication:
            item["status"] = "unmapped publication"
            continue
        aon = {unquote(url.split(".com/", 1)[1]).casefold() for url in urls
               if url.startswith("https://www.aonprd.com/")}
        targets = [t for t in by_name[kind, key(english)]
                   if publication in entries[t]["source_ids"] and entries[t].get("aon")
                   and unquote(entries[t]["aon"]).casefold() in aon]
        if len(targets) != 1:
            continue
        target, = targets
        item["target"] = target
        if target in decisions or "title" not in report[target]["missing"]:
            item["status"] = "existing decision or title"
            continue
        pages = by_page[kind, publication, key(german)]
        refs = {int(m[1]) for url in urls
                if (m := re.fullmatch(r"https?://prd\.5footstep\.de/Permalink\?page_id=(\d+)", url))}
        if len(pages) != 1 or (refs and refs != set(pages)):
            item["status"] = "missing, conflicting or ambiguous page"
            continue
        page, = pages
        item["page"] = page
        if (kind, page) in reserved:
            item["status"] = "page already claimed"
            continue
        candidates.append(item)
    targets = Counter(x["target"] for x in candidates)
    pages = Counter((x["kind"], x["page"]) for x in candidates)
    for item in candidates:
        target, page, kind = item["target"], item["page"], item["kind"]
        if targets[target] != 1 or pages[kind, page] != 1:
            item["status"] = "competing identities"
            continue
        item["status"] = "provisional title"
        evidence["reviews"].append(dict(
            target=target, page=page, english_sha256=report[target]["english_sha256"],
            row_sha256=rows[kind, page]["digest"], decision="confirmed",
            evidence=f"Decemvirate {PIN} {kind} row {item['row']}. Both titles, AoN path, "
                     "kind and publication match. Title only, no body or printing clearance."))
    return audit


def checked_report(inventory, evidence):
    require(inventory["evidence_sha256"] == prd["digest"](evidence), "different prior evidence")
    return inventory["english"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("database", "indexes", "evidence", "context", "inventory", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    evidence = decode(args.evidence.read_bytes())
    inventory = decode(args.inventory.read_bytes())
    report = checked_report(inventory, evidence)
    with args.context.open("rb") as stream:
        require(decode(next(stream)) == inventory["base"], "different English library")
        entries = {}
        for line in stream:
            record = decode(line)
            entry = record["entry"]
            target = entry["id"]
            require(target not in entries and report[target]["english_sha256"] == record["english_sha256"],
                    "duplicate or stale English ID")
            entries[target] = {k: entry.get(k) for k in ("kind", "title", "aon", "source_ids")}
    require(entries.keys() == report.keys(), "incomplete inventory")
    rows = prd["indexes"](args.indexes)
    require({(x["kind"], x["page"]): x["digest"] for x in inventory["pages"]}
            == {k: row["digest"] for k, row in rows.items()}, "different PRD indexes")
    audit = reconcile(entries, rows, evidence, report, pairs(args.database))
    require(not args.out.resolve().is_relative_to(Path(__file__).resolve().parents[1]),
            "keep bilingual evidence outside the checkout")
    args.out.mkdir(mode=0o700)
    for name, data in (("evidence", evidence), ("identities", audit)):
        (args.out / f"{name}.json").write_text(prd["dump"](data), encoding="utf-8")
    print(Counter((x["kind"], x["status"]) for x in audit))


if __name__ == "__main__":
    main()
