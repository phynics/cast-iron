"""Screen and promote privately reviewed German PRD nonspell evidence."""

import argparse
from collections import Counter, defaultdict
from copy import deepcopy
import os
from pathlib import Path
import re
import runpy
import tomllib
from urllib.parse import unquote, urlsplit

prd = runpy.run_path(str(Path(__file__).with_name("german-prd-nested.py")))
decode, digest, dump, require = (prd[key] for key in ("decode", "digest", "dump", "require"))
pilot = prd["bulk"]["PILOT"]
KINDS = {"feat", "item", "trait", "creature"}
ROOT = Path(__file__).resolve().parents[1]
INCLUDE = re.compile(r"<!--include-->((?:(?!<!--/?include-->).)*)<!--/include-->", re.S)
HEADING = re.compile(
    r'\s*<a id="([^"]+)"[^>]*></a>\s*<h[2-6] id="h(\d+)-1"[^>]*>'
    r'[^<>]+<a class="self-link"[^>]*></a></h[2-6]>(.*)', re.S,
)


def load(path):
    return decode(path.read_bytes())


def write_private(path, value):
    require(not path.resolve().is_relative_to(ROOT), "output must be outside the repository")
    serialized = dump(value)
    with open(path, "x", encoding="utf-8",
              opener=lambda name, flags: os.open(name, flags, 0o600)) as stream:
        stream.write(serialized)


def chapter_passages(directory, chapters):
    passages = defaultdict(list)
    for filename, chapter in sorted(chapters.items()):
        require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", filename), "invalid chapter filename")
        path = directory / filename
        require(path.resolve().parent == directory.resolve(), "chapter leaves snapshot directory")
        raw = path.read_bytes()
        sha = prd["sha"](raw)
        for include in INCLUDE.findall(raw.decode("utf-8")):
            match = HEADING.fullmatch(include)
            if match:
                anchor, page, html = match.groups()
                passage = dict(file=filename, sha256=sha, anchor=prd["unescape"](anchor),
                               locator=chapter["locator"], printing=chapter["printing"])
                passages[chapter["book"], int(page)].append((passage, html))
    return passages


def chapter_links(chapters, reviews, inventory, rows, books):
    claims = defaultdict(set)
    for review in reviews:
        if review["decision"] != "confirmed":
            continue
        target, page = review["target"], review["page"]
        row = rows[inventory[target]["kind"], page]
        book = books.get(row["book"])
        locations = chapters[book, page]
        if len(locations) == 1:
            passage, _ = locations[0]
            path = urlsplit(passage["locator"]).path
            claims[unquote(path) + "#" + passage["anchor"]].add(target)
    return {href: {"target": next(iter(targets))} for href, targets in claims.items()
            if len(targets) == 1}


def check_body(directory, source, row, page, english, known_links, reviewed_chapter_links):
    require(all(map(prd["bulk"]["replaceable"], english)), "protected English blocks")
    passage, html = source
    canonical = set(pilot["links"](english))
    links = {}
    for href in prd["PassageTree"](html).links:
        destination = known_links.get(href, reviewed_chapter_links.get(unquote(href)))
        if destination and (destination["target"], destination.get("anchor")) not in canonical:
            destination = None
        links[href] = destination
    passage = passage | dict(links=links, mechanics="Pending comparison")
    body = prd["page_body"](directory, passage, row, page, english)
    prd["bulk"]["compare_span"](english, body)
    if row["kind"] == "feat":
        require(prd["feat_units"](english, True) == prd["feat_units"](body, False),
                "feat fields or field numbers differ")
    return passage, body


def claim_pages(inventory):
    owners = defaultdict(set)
    for target, entry in inventory.items():
        for page in entry["leads"]:
            owners[entry["kind"], page].add(target)
        if entry.get("status") == "confirmed":
            owners[entry["kind"], entry["page"]].add(target)
    return owners


def review_inputs(inventory, base, leads):
    existing = {row["target"]: row for row in base["reviews"]}
    checked = defaultdict(list)
    proposals = defaultdict(set)
    owners = claim_pages(inventory)
    for target, review in existing.items():
        if review["decision"] == "confirmed":
            owners[inventory[target]["kind"], review["page"]].add(target)
    for lead in leads:
        target, kind, page = (lead[key] for key in ("target", "kind", "page"))
        if kind not in KINDS or lead.get("limitation"):
            continue
        checked[target, page].append(lead)
        owners[kind, page].add(target)
        proposals[target].add(page)
    for target, result in inventory.items():
        if result["kind"] not in KINDS or "body" not in result["missing"]:
            continue
        prior = existing.get(target)
        if prior:
            if prior["decision"] == "confirmed" and not {"passage", "paragraphs"} & prior.keys():
                proposals[target] = {prior["page"]}
            else:
                proposals.pop(target, None)
        elif len(result["leads"]) == 1:
            proposals[target].update(result["leads"])
    return existing, checked, proposals, owners


def editable_records(directory, selected):
    records = {}
    for path in sorted((directory / "records").glob("*.translation")):
        prefix, raw, body = path.read_bytes().split(b"+++\n", 2)
        meta = tomllib.loads(raw.decode("utf-8"))
        target = meta["target"]
        if target in selected:
            require(not prefix and target not in records, "invalid editable record")
            records[target] = (meta, decode(body))
    return records


def matching_context(path, header, selected):
    with path.open("rb") as stream:
        require(decode(stream.readline()) == header, "inventory uses another English library")
        contexts = {}
        for row in map(decode, stream):
            target = row["entry"]["id"]
            if target in selected:
                require(target not in contexts, "duplicate English context")
                contexts[target] = row
    return contexts


def extend_identities(base, identities, inventory, rows):
    """Load an independently confirmed title-only extension to the inventory baseline."""
    original = base["reviews"]
    require((identities | {"reviews": original}) == base
            and identities["reviews"][:len(original)] == original,
            "identity extension must preserve the base evidence")
    seen = {review["target"] for review in original}
    used = {(inventory[review["target"]]["kind"], review["page"])
            for review in original if review["decision"] == "confirmed"}
    for review in identities["reviews"][len(original):]:
        target = review["target"]
        result = inventory[target]
        key = result["kind"], review["page"]
        row = rows[key]
        require(set(review) == {"target", "decision", "page", "row_sha256", "english_sha256", "evidence"}
                and result["kind"] in KINDS and review["decision"] == "confirmed"
                and target not in seen and key not in used and review["evidence"].strip()
                and review["english_sha256"] == result["english_sha256"]
                and review["row_sha256"] == row["digest"]
                and base["books"].get(row["book"]) in result["books"],
                f"invalid title-only identity extension for {target}")
        seen.add(target)
        used.add(key)
    return identities


def screen(args, inventory, base, rows):
    english_inventory = inventory["english"]
    existing, checked, proposals, owners = review_inputs(
        english_inventory, base, load(args.leads)["candidates"])
    contexts = matching_context(args.context, inventory["base"], proposals)
    records = editable_records(args.editable, proposals)
    chapters = chapter_passages(args.pages, load(args.chapters))
    known_links = load(args.links) if args.links else {}
    reviewed_chapter_links = chapter_links(chapters, base["reviews"], english_inventory, rows, base["books"])
    candidates = {}
    skipped = Counter()
    for target, pages in sorted(proposals.items()):
        inv = english_inventory[target]
        kind = inv["kind"]
        prior = existing.get(target)
        if len(pages) != 1 or (prior and prior["decision"] != "confirmed"):
            continue
        page, = pages
        if owners[kind, page] != {target}:
            continue
        row = rows[kind, page]
        book = base["books"].get(row["book"])
        context = contexts[target]
        entry = context["entry"]
        require(context["english_sha256"] == inv["english_sha256"]
                and entry["kind"] == kind and entry["source_ids"] == inv["books"],
                f"stale English context for {target}")
        if book not in inv["books"]:
            continue
        meta, content = records.get(target, ({}, {}))
        require(not meta or meta["english_sha256"] == inv["english_sha256"],
                f"stale editable record for {target}")
        leads = checked[target, page]
        for lead in leads:
            require(lead["row_sha256"] == row["digest"]
                    and lead["english_sha256"] == inv["english_sha256"]
                    and lead["book"] == book and lead["german_title"] == row["title"]
                    and lead["english_title"] == entry["title"], f"stale lead for {target}")
        add_title = (not prior and not content.get("title") and "title" in inv["missing"] and bool(leads)
                     and entry["title"] != row["title"])
        body_source = chapters[book, page]
        passage = None
        localized = None
        if (not content.get("body") and not content.get("sections") and "body" in inv["missing"]
                and len(body_source) == 1 and (add_title or prior or content.get("title"))):
            try:
                passage, localized = check_body(args.pages, body_source[0], row | {"kind": kind},
                                                page, entry["body"], known_links, reviewed_chapter_links)
            except ValueError:
                skipped[kind] += 1
        if not (add_title or passage):
            continue
        review = dict(target=target, decision="confirmed", page=page, row_sha256=row["digest"],
                      english_sha256=inv["english_sha256"])
        fields = (["title"] if add_title else []) + (["body"] if passage else [])
        candidate = dict(kind=kind, book=book, fields=fields, review=review, prior=prior,
                         english_title=entry["title"], german_title=row["title"], leads=leads)
        if passage:
            candidate.update(passage=passage, english_body=entry["body"], german_body=localized)
        candidates[target] = candidate | {"sha256": digest(candidate)}
    return candidates, skipped


def promote(base, candidates, approvals):
    reviews = {}
    existing = {row["target"]: row for row in base["reviews"]}
    counts = Counter()
    for target, approval in sorted(approvals.items()):
        require(target in candidates, f"approval has no eligible candidate for {target}")
        candidate = candidates[target]
        fields = approval["fields"]
        note = approval["evidence"].strip()
        require(approval["sha256"] == candidate["sha256"] and note
                and fields in (["title"], ["body"], ["title", "body"])
                and (fields == candidate["fields"] or
                     (fields == ["title"] and "title" in candidate["fields"])),
                f"stale approval or incompatible fields for {target}")
        prior = existing.get(target)
        review = deepcopy(prior or candidate["review"])
        if not prior:
            review["evidence"] = note
        if "body" in fields:
            review["passage"] = candidate["passage"] | {"mechanics": note}
        reviews[target] = review
        counts.update(f"{candidate['kind']}/{field}" for field in fields)
    output = [reviews.get(row["target"], row) for row in base["reviews"]]
    output.extend(review for target, review in reviews.items() if target not in existing)
    return base | {"reviews": output}, counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("inventory", "editable", "base", "leads", "indexes", "context",
                 "pages", "chapters", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--links", type=Path)
    parser.add_argument("--identities", type=Path, help="confirmed title-only extension of base evidence")
    parser.add_argument("--approve", type=Path, help="digest-bound private approval JSON")
    args = parser.parse_args()
    base = load(args.base)
    inventory = load(args.inventory)
    require(inventory["evidence_sha256"] == digest(base), "inventory and base reviews differ")
    rows = prd["indexes"](args.indexes)
    if args.identities:
        base = extend_identities(base, load(args.identities), inventory["english"], rows)
    candidates, skipped = screen(args, inventory, base, rows)
    if args.approve:
        output, counts = promote(base, candidates, load(args.approve))
    else:
        output = candidates
        counts = Counter(f"{row['kind']}/{field}" for row in candidates.values() for field in row["fields"])
    write_private(args.out, output)
    print(dump(dict(fields=counts, bodies_screened_out=skipped)), end="")


if __name__ == "__main__":
    main()
