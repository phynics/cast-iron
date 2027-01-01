"""Inventory offline German PRD indexes and fill explicitly checked provisional fields."""

import argparse
from collections import Counter, defaultdict
from html import unescape
from pathlib import Path
import re
import runpy
import tempfile
import tomllib

bulk = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))
decode = bulk["STAGE"]["decode"]
sha, digest = bulk["sha"], bulk["value_sha"]
require = bulk["require"]
dump, toml = bulk["PILOT"]["dump"], bulk["PILOT"]["toml_lines"]
KINDS = ("feat", "item", "creature", "spell", "trait")


def indexes(directory):
    rows = {}
    for kind in KINDS:
        index = decode((directory / f"{kind}.json").read_bytes())
        require(len(index["data"]) == index["recordsTotal"] == index["recordsFiltered"] > 0,
                f"incomplete {kind} index")
        for row in index["data"]:
            page = row["ID"]
            require(type(page) is int and page > 0 and (kind, page) not in rows,
                    f"invalid or repeated {kind} page")
            match = re.fullmatch(fr'<a href="/Permalink\?page_id={page}" target="_blank">([^<>]+)</a>',
                                 row["Name"])
            require(match, f"unexpected permalink for {kind} {page}")
            title = unescape(match[1]).strip()
            require(title and not re.search(r"[<>\x00-\x1f]", title), "invalid title")
            rows[kind, page] = dict(title=title, book=row["Regelwerk"], digest=digest(row))
    return rows


def foundry(directory, contexts):
    header = tomllib.loads((directory / "pack.toml").read_text())
    require(header["format_version"] == 1 and header["locale"] == "de" and set(header["notices"]) == {"foundry"},
            "expected German Foundry pack")
    records = {}
    for path in sorted((directory / "records").glob("*.translation")):
        prefix, raw, body = path.read_bytes().split(b"+++\n", 2)
        meta = tomllib.loads(raw.decode())
        target = meta["target"]
        require(not prefix and target not in records and meta["review"] == "provisional"
                and meta["notice"] == "foundry" and meta["source_revision"] == header["revision"]
                and meta["english_sha256"] == contexts[target]["english_sha256"],
                f"duplicate, stale or ineligible Foundry record {target}")
        records[target] = meta, decode(body)
    require(records, "empty Foundry pack")
    return header, records


def inventory(contexts, records, rows, books):
    by_name = defaultdict(list)
    for (kind, page), row in rows.items():
        book = books.get(row["book"])
        if book:
            by_name[kind, book, row["title"].casefold()].append(page)
    result = {}
    for target, context in contexts.items():
        entry = context["entry"]
        content = records.get(target, (None, {}))[1]
        title = (content.get("title") or "").casefold()
        pages = sorted({page for book in entry["source_ids"]
                        for page in by_name.get((entry["kind"], book, title), [])})
        result[target] = dict(kind=entry["kind"], books=entry["source_ids"],
                              english_sha256=context["english_sha256"], leads=pages,
                              missing=[f for f in ("title", "body") if not content.get(f)],
                              status="ambiguous" if len(pages) > 1 else
                              "lead" if pages else "unexamined")
    return result


def apply_reviews(report, records, rows, books, contexts, reviews):
    seen, used = set(), set()
    for review in reviews:
        target = review["target"]
        result = report[target]
        require(target not in seen and review["english_sha256"] == result["english_sha256"]
                and review["evidence"].strip(), f"duplicate or stale review for {target}")
        seen.add(target)
        decision = review["decision"]
        require(decision in ("confirmed", "ambiguous", "absent"), "unknown identity decision")
        result["status"] = decision
        if decision != "confirmed":
            continue
        key = result["kind"], review["page"]
        row = rows[key]
        require(type(review["page"]) is int and key not in used and row["digest"] == review["row_sha256"]
                and books.get(row["book"]) in result["books"], f"conflicting or stale page for {target}")
        used.add(key)
        meta, content = records.get(target, ({}, {}))
        fields = {}
        if not content.get("title"):
            fields["title"] = row["title"]
        if "paragraphs" in review and not content.get("body"):
            paragraphs = review["paragraphs"]
            require(isinstance(paragraphs, list) and paragraphs and all(
                isinstance(p, str) and p.strip() and not re.search(r"[<>]|@\w+\[|\[\[", p)
                for p in paragraphs), "expected complete plain paragraphs")
            require(digest(paragraphs) == review["paragraphs_sha256"], "stale transcription")
            blocks = [{"type": "paragraph", "content": [{"type": "text", "text": p}]}
                      for p in paragraphs]
            try:
                require(not content.get("sections"), "would replace existing sections")
                bulk["compare_span"](contexts[target]["entry"]["body"], blocks)
                fields["body"] = blocks
            except ValueError as error:
                result["body_fallback"] = str(error)
        result.update(page=key[1], added=sorted(fields), row_sha256=row["digest"])
        if not fields:
            continue
        locator = f"PRD page {key[1]} ({','.join(sorted(fields))})"
        revision = row["digest"]
        if "body" in fields:
            revision += "/" + review["paragraphs_sha256"]
        mixed = bool(meta)
        if mixed:
            locator = meta["source_locator"] + " | " + locator
            revision = meta["source_revision"] + " | " + revision
        records[target] = (dict(target=target, source_locator=locator, source_revision=revision,
                                edition=(meta["edition"] + " | " if mixed else "") + "PF1 " + row["book"],
                                rights_basis="pending source review", notice="mixed" if mixed else "prd",
                                review="provisional", english_sha256=result["english_sha256"]),
                           content | fields)


def write_pack(directory, header, records):
    (directory / "records").mkdir(parents=True)
    notices = header["notices"].copy()
    notices["prd"] = "German PRD, local research, rights pending determination."
    notices["mixed"] = notices["foundry"] + " " + notices["prd"]
    revision = header["revision"] + "-prd-" + digest(records)[:16]
    (directory / "pack.toml").write_text(
        toml(dict(format_version=1, locale="de", revision=revision)) + "\n[notices]\n" + toml(notices))
    for target, (meta, content) in records.items():
        path = directory / "records" / (sha(target.encode()) + ".translation")
        path.write_text("+++\n" + toml(meta) + "+++\n" + dump(content))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("library", "context", "foundry", "indexes", "evidence", "xtask"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    with args.context.open("rb") as stream:
        header = decode(stream.readline())
    contexts = bulk["verified_context"](args, dict(library=header["base"], corpus=dict(tag=header["corpus_tag"])))
    pack, records = foundry(args.foundry, contexts)
    rows = indexes(args.indexes)
    evidence = decode(args.evidence.read_bytes())
    books = evidence["books"]
    report = inventory(contexts, records, rows, books)
    apply_reviews(report, records, rows, books, contexts, evidence["reviews"])
    totals = defaultdict(Counter)
    coverage = defaultdict(Counter)
    for result in report.values():
        for book in ["(all)", *set(result["books"])]:
            group = result["kind"] + "/" + book
            totals[group][result["status"]] += 1
            coverage[group].update("missing_" + field for field in result["missing"])
            coverage[group].update("added_" + field for field in result.get("added", []))
    output = Path(tempfile.mkdtemp(prefix="cast-iron-prd-"))
    (output / "inventory.json").write_text(dump(dict(
        base=header, evidence_sha256=digest(evidence), totals=totals, fields=coverage, english=report,
        pages=[dict(kind=k, page=p, **row) for (k, p), row in sorted(rows.items())])))
    write_pack(output / "editable", pack, records)
    print(output)


if __name__ == "__main__":
    main()
