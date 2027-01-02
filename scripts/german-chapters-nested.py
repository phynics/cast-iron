"""Inventory saved German PRD chapter HTML and stage reviewed Core gaps privately.

The snapshot manifest is a JSON array of {path, file, sha256, observed} rows.
Paths are decoded site paths, files are local basenames and dates are ISO UTC.
The optional evidence is a JSON array of rows binding a canonical target and
English digest to a snapshot path, snapshot digest, and a heading ID (or null
for the page title). See docs/research/german-chapters.md for the review fields.
This command reads local files only and creates a new private output directory.
"""

import argparse
from bisect import bisect_right
from collections import Counter
from datetime import date
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import runpy
import shutil
import tempfile
import tomllib
from urllib.parse import quote, unquote, urlsplit

PRD = runpy.run_path(str(Path(__file__).with_name("german-prd-nested.py")))
COMPOSE = runpy.run_path(str(Path(__file__).with_name("german-compose-nested.py")))
BULK = PRD["bulk"]
PILOT = BULK["PILOT"]
require, decode, digest = PRD["require"], PRD["decode"], PRD["digest"]
sha, dump, toml = PRD["sha"], PRD["dump"], PRD["toml"]
ORIGIN = "https://prd.5footstep.de"
CORE = "/Grundregelwerk"
CORE_BOOK = "core-rulebook"
KINDS = {"class", "race", "skill", "rule"}
ARTICLE = re.compile(r'<article\b[^>]*\bid="page-show"[^>]*>(.*?)</article>', re.S)
CONTENT = re.compile(r'<section\b[^>]*\bid="section-content"[^>]*>(.*?)</section>', re.S)
HEADING = re.compile(r'<h([1-6])\b[^>]*>(.*?)</h\1>', re.S)
HEADING_ID = re.compile(r'\bid="(h([1-9][0-9]*)-[1-9][0-9]*)"')
PAGE_MARKER = re.compile(r'\bid="[hp]([1-9][0-9]*)-[1-9][0-9]*"')
ANCHOR = re.compile(r'<a id="([^"]+)" name="\1" href="#\1" class="anchor" title=""></a>')
BASENAME = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*")


class Markup(HTMLParser):
    def __init__(self, html):
        super().__init__()
        self.links = {}
        self.words = []
        self.link = None
        self.feed(html)
        self.close()

    def handle_starttag(self, tag, attributes):
        if tag == "a":
            self.link = dict(attributes).get("href")
            if self.link:
                self.links.setdefault(self.link, [])

    def handle_endtag(self, tag):
        if tag == "a":
            self.link = None

    def handle_data(self, text):
        self.words.append(text)
        if self.link:
            self.links[self.link].append(text)

    @property
    def label(self):
        return " ".join("".join(self.words).split())


def site_path(href):
    parts = urlsplit(href)
    if parts.scheme or parts.netloc or parts.query or parts.fragment:
        return None
    path = unquote(parts.path)
    if re.fullmatch(r"/[\w-]+(?:/[\w-]+)*", path):
        return path
    return None


def menu(home):
    match = re.search(r'<nav id="site-navigation"[^>]*>(.*?)</nav>', home, re.S)
    require(match, "missing site navigation")
    result = {}
    for href, words in Markup(match[1]).links.items():
        path = site_path(href)
        if path:
            require(path not in result, f"duplicate menu path {path}")
            result[path] = " ".join("".join(words).split())
    return result


def inspect_page(html):
    articles = ARTICLE.findall(html)
    require(len(articles) == 1, "expected one PRD article")
    article = articles[0]
    titles = [Markup(h[2]).label for h in HEADING.finditer(article) if h[1] == "1"]
    content = CONTENT.findall(article)
    require(len(content) == 1, "expected one PRD article content section")
    article = content[0]
    headings = list(HEADING.finditer(article))
    require(len(titles) == 1 and titles[0], "expected one PRD page title")
    anchors = list(ANCHOR.finditer(article))
    ends = [anchor.end() for anchor in anchors]
    sections = {}
    for index, heading in enumerate(headings):
        identifier = HEADING_ID.search(heading[0].split(">", 1)[0])
        if not identifier:
            continue
        start = heading.end()
        end = next((next_heading.start() for next_heading in headings[index + 1:]
                    if next_heading[1] <= heading[1]), len(article))
        preceding = bisect_right(ends, heading.start()) - 1
        anchor = None
        if preceding >= 0 and not article[ends[preceding]:heading.start()].strip():
            anchor = anchors[preceding][1]
        require(identifier[1] not in sections, f"duplicate section {identifier[1]}")
        sections[identifier[1]] = dict(
            title=Markup(heading[2]).label, level=int(heading[1]), anchor=anchor,
            page_id=int(identifier[2]), passage=article[start:end])
    links = sorted({path for href in Markup(article).links if (path := site_path(href))})
    return dict(title=titles[0], sections=sections, links=links,
                page_markers=sorted({int(marker) for marker in PAGE_MARKER.findall(article)}))


def inventory(home, pages, manifest):
    navigation = menu(home)
    inspected = {}
    for row in manifest:
        path = row["path"]
        require(site_path(path) == path and path not in inspected, f"invalid or duplicate URL {path}")
        require(date.fromisoformat(row["observed"]).isoformat() == row["observed"], "invalid observation date")
        require(BASENAME.fullmatch(row["file"]), "expected a local snapshot basename")
        html = PRD["read_page"](pages, row["file"], row["sha256"])
        inspected[path] = row | inspect_page(html)
    discovered = set(navigation) | set(inspected)
    for record in inspected.values():
        discovered.update(path for path in record["links"] if path.startswith(CORE + "/"))
    rows = []
    for path in sorted(discovered):
        item = dict(path=path, url=ORIGIN + quote(path), menu_title=navigation.get(path),
                    status="observed" if path in inspected else "link-only")
        if path in inspected:
            item.update(inspected[path])
            item["sections"] = {key: {k: v for k, v in value.items() if k != "passage"}
                                for key, value in item["sections"].items()}
        rows.append(item)
    return rows, inspected


def read_rows(path):
    stage = BULK["STAGE"]
    rows = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=stage["unique_object"])
    stage["canonical"](rows)
    require(isinstance(rows, list) and all(isinstance(row, dict) for row in rows),
            "expected an array of JSON objects")
    return rows


def read_context(path):
    with path.open("rb") as stream:
        header = decode(stream.readline())
        entries = {}
        for line in stream:
            row = decode(line)
            entry = row["entry"]
            if entry["kind"] in KINDS and CORE_BOOK in entry["source_ids"]:
                target = entry["id"]
                require(target.startswith("ref/") and target not in entries, f"invalid Core target {target}")
                entries[target] = row
    return header, entries


def read_existing(tree, entries):
    header = tomllib.loads((tree / "pack.toml").read_text(encoding="utf-8"))
    require(header["format_version"] == 1 and header["locale"] == "de", "expected a format 1 German pack")
    notices = header["notices"]
    require(all(not re.search(r"(?:^|[-_])machine(?:[-_]|$)", key)
                and COMPOSE["MACHINE_NOTICE"] not in value for key, value in notices.items()),
            "machine translation notice in existing pack")
    records = {}
    require((tree / "records").is_dir(), "missing German records")
    for path in sorted((tree / "records").glob("*.translation")):
        prefix, metadata, _ = path.read_bytes().split(b"+++\n", 2)
        meta = tomllib.loads(metadata.decode())
        target = meta["target"]
        require(not prefix and target not in records and meta["notice"] in header["notices"],
                f"invalid or duplicate record {target}")
        require(not COMPOSE["has_machine"](meta | {"notice_text": notices[meta["notice"]]}),
                f"machine translation provenance for {target}")
        if target in entries:
            require(meta["english_sha256"] == entries[target]["english_sha256"], f"stale existing record {target}")
        records[target] = path
    return header, records


def passage_blocks(fragment, dispositions, english):
    # The wiki inserts empty named anchors and include delimiters between blocks.
    fragment = ANCHOR.sub("", fragment)
    fragment = re.sub(r"<!--/?include-->", "", fragment)
    tree = PRD["PassageTree"](fragment)
    require(set(dispositions) == set(tree.links), "every passage link needs an explicit disposition")

    def resolve(form, address, label, at):
        destination = dispositions[tree.links[int(address)]]
        if destination is None:
            return {"type": "text", "text": label}
        return {"type": "link", "label": label, **destination}

    root = tree.stack[0]
    require(all(not node.strip() if isinstance(node, str)
                else node.tag in {"p", "br", "ul", "ol", "table"} for node in root.children),
            "unsupported material outside passage blocks")
    blocks = PRD["HTML"]["blocks"](root.children, resolve, root)
    BULK["compare_span"](english, blocks)
    require(list(PILOT["links"](english)) == list(PILOT["links"](blocks)),
            "canonical link destinations, counts or order differ")
    return blocks


def locate(row, pages):
    path = row["path"]
    require(path == CORE or path.startswith(CORE + "/"), "expected a Core chapter")
    page = pages[path]
    require(page["sha256"] == row["snapshot_sha256"], "stale chapter snapshot")
    anchor = row["heading"]
    section = page if anchor is None else page["sections"][anchor]
    require(section["title"] == row["title"], "reviewed German heading changed")
    return page, section


def stage(entries, existing, pages, evidence):
    ledger = {target: dict(kind=context["entry"]["kind"], english_sha256=context["english_sha256"],
                           status="existing-unmapped" if target in existing else "unmapped")
              for target, context in entries.items()}
    additions = {}
    seen = set()
    for row in evidence:
        target = row["target"]
        anchor = row.get("english_section")
        require((target, anchor) not in seen, f"duplicate mapping {target} {anchor}")
        seen.add((target, anchor))
        context = entries[target]
        require(row["english_sha256"] == context["english_sha256"], f"stale English evidence {target}")
        page, section = locate(row, pages)
        require(row["note"].strip(), "expected identity or review evidence")
        locator = ORIGIN + quote(row["path"]) + ("#" + row["heading"] if row["heading"] else "")
        mapping = dict(locator=locator, title=row["title"], observed=page["observed"],
                       snapshot_sha256=page["sha256"], note=row["note"])
        ledger[target].setdefault("mappings", []).append(mapping)
        if anchor is not None:
            require(anchor in dict(context["headings"]), f"unknown English section {target} {anchor}")
            mapping.update(english_section=anchor, status="section-lead")
            if ledger[target]["status"] in {"unmapped", "existing-unmapped"}:
                ledger[target]["status"] = "section-lead"
            continue
        action = row.get("action", "lead")
        require(action in {"lead", "hold", "title", "body", "title,body"}, f"invalid action {action}")
        if action in {"lead", "hold"}:
            mapping["status"] = action
        elif target in existing:
            mapping["status"] = "existing-preserved"
        else:
            fields = {}
            if "title" in action and row["title"] != context["entry"]["title"]:
                fields["title"] = row["title"]
            if "body" in action:
                require(row["heading"] and row.get("mechanics", "").strip(),
                        "body requires a bounded heading and explicit mechanics comparison")
                try:
                    english = context["entry"]["body"]
                    require(all(map(BULK["replaceable"], english)),
                            "whole-entry body contains protected English blocks")
                    fields["body"] = passage_blocks(section["passage"], row.get("links", {}), english)
                except ValueError as error:
                    mapping["body_hold"] = str(error)
                mapping["mechanics"] = row["mechanics"]
            page_ids = page["page_markers"]
            numeric_id = section.get("page_id", page_ids[0] if len(page_ids) == 1 else None)
            if fields and numeric_id:
                keys = ",".join(key for key in ("body", "title") if key in fields)
                # The existing composer recognizes these two coarse PRD fields.
                meta = dict(target=target, source_locator=f"PRD page {numeric_id} ({keys}) {locator}",
                            source_revision=page["sha256"], edition="PF1 Grundregelwerk",
                            rights_basis="pending source review", notice="prd", review="provisional",
                            english_sha256=context["english_sha256"])
                additions[target] = meta, fields
                mapping.update(status="provisional", added=list(fields))
            else:
                mapping["status"] = "no-addition"
        ledger[target]["status"] = mapping["status"]
    return ledger, additions


PARAGRAPH = re.compile(r'<p id="(p[1-9][0-9]*-[1-9][0-9]*)" class="auto">.*?</p>', re.S)
TABLE = re.compile(r'<div class="table_wrapper"><table class="usertable(?: sortable)?">(.*?)</table>'
                   r'(?:\s*<p id="p[0-9]+-[0-9]+" class="auto">)?</div>', re.S)


def reviewed_fragment(section, row):
    """Stop at the first child heading. Narrow only at reviewed block boundaries."""
    fragment = HEADING.split(section["passage"], 1)[0]
    if row.get("table_only"):
        require("paragraphs" not in row and fragment.count("<table") == 1,
                "expected a single reviewed table")
        match = TABLE.search(fragment)
        require(match, "unsupported PRD table wrapper")
        fragment = match[0]
    if "paragraphs" in row:
        ids = row["paragraphs"]
        matches = list(PARAGRAPH.finditer(fragment))
        selected = [match for match in matches if match[1] in ids]
        require(selected and [match[1] for match in selected] == ids
                and len(set(ids)) == len(ids), "missing, repeated or reordered paragraphs")
        fragment = fragment[selected[0].start():selected[-1].end()]
        require(PARAGRAPH.findall(fragment) == ids, "noncontiguous paragraphs")
    return TABLE.sub(r"<table>\1</table>", fragment)


def recover(entries, existing, pages, evidence):
    """Fill missing individual spans, retaining every existing source and value."""
    ledger, additions = stage(entries, existing, pages, [])
    seen = set()
    for row in evidence:
        target = row["target"]
        key = row.get("english_section")
        index = row.get("english_paragraph")
        identity = (target, key, index)
        require(identity not in seen, f"duplicate mapping {identity}")
        seen.add(identity)
        context = entries[target]
        require(row["english_sha256"] == context["english_sha256"], f"stale English evidence {target}")
        page, section = locate(row, pages)
        require(row["heading"] and row["note"].strip(), "expected bounded identity evidence")
        if index is not None:
            slots = dict(COMPOSE["WORKBENCH"]["paragraph_slots"](context["entry"]["body"]))
            require(key is None and row["action"] == "body" and index in slots
                    and len(row.get("paragraphs", [])) == 1, "invalid English paragraph mapping")
            english = slots[index]
        else:
            spans = PILOT["spans"](context)
            require(key in spans, f"unknown English section {target} {key}")
            english = spans[key][1]
        locator = ORIGIN + quote(row["path"]) + "#" + row["heading"]
        item = ledger[target]
        mapping = dict(row, locator=locator, observed=page["observed"], status="no-addition")
        item.setdefault("mappings", []).append(mapping)
        if target in additions:
            meta, content = additions[target]
        elif target in existing:
            _, metadata, raw = existing[target].read_bytes().split(b"+++\n", 2)
            meta, content = tomllib.loads(metadata.decode()), decode(raw)
            require(meta["review"] == "provisional", "cannot amend reviewed records")
        else:
            meta = dict(target=target, review="provisional", english_sha256=context["english_sha256"],
                        rights_basis="pending source review", notice="prd")
            content = {}
        current = content if key is None else content.get("sections", {}).get(key, {})
        if index is not None and index in content.get("paragraphs", {}):
            mapping["status"] = "existing-preserved"
            continue
        action = row["action"]
        require(action in {"title", "body", "title,body"}, "invalid recovery action")
        fields = {}
        if "title" in action and "title" not in current:
            if key is not None:
                heading = context["entry"]["body"][dict(context["headings"])[key]]
                require(not list(PILOT["links"](heading)), "linked English heading")
            if key is not None or row["title"] != context["entry"]["title"]:
                fields["title"] = row["title"]
        if "body" in action and (index is not None or "body" not in current):
            require(row.get("mechanics", "").strip(), "missing mechanics review")
            try:
                require(all(map(BULK["replaceable"], english)), "protected English block")
                blocks = passage_blocks(reviewed_fragment(section, row), row.get("links", {}), english)
                if index is not None:
                    require(len(blocks) == 1 and blocks[0]["type"] == "paragraph", "expected one paragraph")
                fields["body"] = blocks
            except ValueError as error:
                mapping["body_hold"] = str(error)
        if not fields:
            continue
        if index is not None:
            content.setdefault("paragraphs", {})[index] = fields["body"]
            names = f"paragraphs/{index}"
        elif key is None:
            content.update(fields)
            names = ",".join(sorted(fields))
        else:
            content.setdefault("sections", {}).setdefault(key, {}).update(fields)
            names = ",".join(f"sections/{key}/{field}" for field in sorted(fields))
        source = f"PRD page {section['page_id']} ({names}) {locator}"
        for name, value in (("source_locator", source), ("source_revision", page["sha256"]),
                            ("edition", "PF1 Grundregelwerk")):
            if name not in meta:
                meta[name] = value
            elif value not in meta[name].split(" | ") or meta["notice"] == "foundry":
                meta[name] += " | " + value
        require(meta["notice"] in {"foundry", "mixed", "prd"}, "unknown existing provenance")
        if meta["notice"] == "foundry":
            meta["notice"] = "mixed"
        additions[target] = meta, content
        mapping.update(status="provisional", added=names.split(","))
        item["status"] = "provisional"
    return ledger, additions


def write_tree(directory, header, existing, additions):
    records = directory / "records"
    records.mkdir(parents=True)
    notices = header["notices"] | {"prd": header["notices"].get(
        "prd", "German PRD, local research, rights pending determination.")}
    if any(meta["notice"] == "mixed" for meta, _ in additions.values()):
        notices.setdefault("mixed", notices["foundry"] + " " + notices["prd"])
    revision = header["revision"] + "-chapters-" + digest(additions)[:16]
    (directory / "pack.toml").write_text(toml(dict(format_version=1, locale="de", revision=revision))
                                       + "\n[notices]\n" + toml(notices), encoding="utf-8")
    for target, path in existing.items():
        if target not in additions:
            shutil.copyfile(path, records / path.name)
    for target, (meta, content) in additions.items():
        with (records / (sha(target.encode()) + ".translation")).open("x", encoding="utf-8") as stream:
            stream.write("+++\n" + toml(meta) + "+++\n" + dump(content))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("home", "pages", "manifest", "context"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--existing", type=Path, required=True)
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--recover", action="store_true", help="fill reviewed missing fields by span")
    args = parser.parse_args()
    home = args.home.read_bytes()
    pages, inspected = inventory(home.decode(), args.pages, read_rows(args.manifest))
    base, entries = read_context(args.context)
    pack, existing = read_existing(args.existing, entries)
    evidence = read_rows(args.evidence) if args.evidence else []
    ledger, additions = (recover if args.recover else stage)(entries, existing, inspected, evidence)
    totals = {kind: Counter(item["status"] for item in ledger.values() if item["kind"] == kind)
              for kind in sorted(KINDS)}
    output = Path(tempfile.mkdtemp(prefix="cast-iron-chapters-"))
    (output / "inventory.json").write_text(dump(dict(
        home_sha256=sha(home), pages=pages, base=base, totals=totals, english=ledger,
        evidence_sha256=digest(evidence), existing_revision=pack["revision"])), encoding="utf-8")
    write_tree(output / "editable", pack, existing, additions)
    print(output)


if __name__ == "__main__":
    main()
