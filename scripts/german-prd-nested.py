"""Inventory offline German PRD indexes and fill explicitly checked provisional fields.

For a confirmed index review, pass --pages and add a passage object with file
(a snapshot basename), sha256 (of the saved HTML bytes), locator (chapter URL),
anchor (the reviewed include anchor), printing and mechanics (review evidence).
The optional links map must account for every distinct href in the passage.
Use an English target with an optional anchor for canonical links, or null to
retain only the label of a source-only link. Keep evidence and output local.
"""

import argparse
from collections import Counter, defaultdict
from functools import cache
from html import unescape
from pathlib import Path
from urllib.parse import unquote
import re
import runpy
import tempfile
import tomllib

bulk = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))
decode = bulk["STAGE"]["decode"]
sha, digest = bulk["sha"], bulk["value_sha"]
require = bulk["require"]
dump, toml = bulk["PILOT"]["dump"], bulk["PILOT"]["toml_lines"]
HTML = bulk["HTML"]
spell_display = runpy.run_path(str(Path(__file__).with_name("german-spell-display-nested.py")))["additions"]
Unsupported = HTML["Unsupported"]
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


def page_title(title):
    return re.sub(r"\s+\[[^\[\]]+\]$", "", " ".join(title.split())).casefold()


class PassageTree(HTML["Tree"]):
    """Accept PRD presentation attributes and record inline links for explicit review."""

    def __init__(self, source):
        self.links = []
        self.link_ids = []
        super().__init__(source)

    def handle_starttag(self, tag, attrs):
        if tag == "a":
            require(len(self.stack) < 64, "PRD nesting limit")
            attributes = dict(attrs)
            href = attributes.get("href", "")
            require(len(attributes) == len(attrs) and set(attributes) <= {"href", "id", "title"}
                    and href.startswith("/") and not href.startswith("//")
                    and not re.search(r"[\s\\<>]", href), "unsupported PRD link")
            self.stack.append(HTML["Node"]("a", self.at(), attributes))
        elif tag == "p" and dict(attrs).get("class") == "auto":
            require(len(attrs) == 2 and re.fullmatch(r"p\d+-\d+", dict(attrs).get("id") or ""),
                    "unsupported PRD paragraph attributes")
            super().handle_starttag(tag, [])
        else:
            super().handle_starttag(tag, attrs)

    def handle_endtag(self, tag):
        if tag != "a":
            super().handle_endtag(tag)
            return
        link = self.stack[-1]
        require(link.tag == "a" and len(self.stack) > 1
                and all(isinstance(child, str) for child in link.children), "unsupported PRD link label")
        self.stack.pop()
        label = " ".join("".join(link.children).split())
        HTML["link_label"](label, link.at)
        require(not re.search(r"[{}<>]", label), "unsupported PRD link label")
        index = len(self.links)
        self.links.append(link.attrs["href"])
        self.link_ids.append(link.attrs.get("id", ""))
        self.stack[-1].children.append(f"@UUID[{index}]{{{label}}}")

    def handle_data(self, data):
        require(not HTML["SPECIAL"].search(data), "unsupported PRD text expression")
        super().handle_data(re.sub(r"\s+", " ", data))

    def handle_comment(self, data):
        raise Unsupported("unexpected comment inside PRD passage")


@cache
def read_page(directory, filename, expected_sha):
    require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", filename), "expected a local snapshot filename")
    path = directory / filename
    require(path.resolve().parent == directory.resolve(), "snapshot leaves the local page directory")
    raw = path.read_bytes()
    require(sha(raw) == expected_sha, "stale PRD snapshot")
    return raw.decode("utf-8")


def page_body(directory, passage, row, page, english):
    """Read the entire reviewed chapter include, bounded by the saved page and heading."""
    require(directory is not None and re.fullmatch(r"https://prd\.5footstep\.de/[^\s#?]+", passage["locator"])
            and passage["printing"].strip() and passage["mechanics"].strip(),
            "expected local pages and explicit locator, printing and mechanics evidence")
    source = read_page(directory, passage["file"], passage["sha256"])
    heading = re.escape(f"h{page}-1")
    includes = re.findall(r"<!--include-->((?:(?!<!--/?include-->).)*)<!--/include-->", source, re.S)
    matches = [include for include in includes if re.search(fr'<h[2-6] id="{heading}" ', include)]
    require(len(matches) == 1, "expected one complete PRD include for the indexed page")
    match = re.fullmatch(
        fr'\s*<a id="([^"]+)" name="\1" href="#\1" class="anchor" title=""></a>\s*'
        fr'<h([2-6]) id="{heading}" class="heading">([^<>]+)'
        fr'<a class="self-link" href="#{heading}"></a></h\2>(.*)', matches[0], re.S)
    require(match and unescape(match[1]) == passage["anchor"]
            and page_title(unescape(match[3])) == page_title(row["title"]),
            "PRD include anchor or heading differs from review and index")
    tree = PassageTree(match[4])
    root = tree.stack[0]
    require(all(not isinstance(node, str) or not node.strip() for node in root.children)
            and all(node.tag in {"p", "br", "ul", "ol", "table"}
                    for node in root.children if not isinstance(node, str)),
            "unexpected material outside PRD passage blocks")
    links = passage.get("links", {})
    require(set(links) == set(tree.links), "every PRD link needs an explicit disposition")
    canonical = set(bulk["PILOT"]["links"](english))

    def resolve(form, address, label, at):
        destination = links[tree.links[int(address)]]
        if destination is None:
            return {"type": "text", "text": label}
        target, anchor = destination["target"], destination.get("anchor")
        require((target, anchor) in canonical, "PRD link differs from canonical English destinations")
        result = {"type": "link", "target": target, "label": label}
        return result | ({"anchor": anchor} if anchor is not None else {})

    blocks = HTML["blocks"](root.children, resolve, root)
    require(Counter(bulk["PILOT"]["links"](blocks)) == Counter(bulk["PILOT"]["links"](english)),
            "PRD links differ from canonical English links")
    return blocks


def feat_units(body, source):
    """Account for the introduction and each labeled feat field across paragraph breaks."""
    pilot = bulk["PILOT"]
    kind = "t" if source else "type"
    inline_text = pilot["packed_text"] if source else HTML["plain"]
    units = {"intro": []}
    current = "intro"
    for block in body:
        require(block[kind] == "paragraph", "unsupported feat body structure")
        starts_line = True
        for node in block["content"]:
            if node[kind] == "break":
                starts_line = True
                units[current].append(" ")
                continue
            text = inline_text([node])
            if starts_line and node[kind] == "strong" and text.strip().endswith(":"):
                label = pilot["normalized"](text).rstrip(":")
                current = next((key for key, labels in pilot["FEAT_LABELS"].items() if label in labels), None)
                require(current is not None and current not in units, "unknown or repeated feat field")
                units[current] = []
            else:
                units[current].append(text)
            if text.strip():
                starts_line = False
        units[current].append(" ")
    return {key: pilot["number_tokens"]("".join(parts)) for key, parts in units.items()
            if "".join(parts).strip()}


def apply_reviews(report, records, rows, books, contexts, reviews, pages=None):
    seen, used = set(), set()
    for review in reviews:
        target = review["target"]
        result = report[target]
        require(target not in seen and review["english_sha256"] == result["english_sha256"]
                and review["evidence"].strip(), f"duplicate or stale review for {target}")
        seen.add(target)
        decision = review["decision"]
        require(decision in ("confirmed", "ambiguous", "absent", "excluded"), "unknown identity decision")
        result.update(status=decision, review_evidence=review["evidence"])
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
        require(not {"passage", "paragraphs"} <= review.keys(), "choose one body evidence format")
        if "passage" in review:
            passage = review["passage"]
            result["passage"] = {key: value for key, value in passage.items() if key != "links"}
            if content.get("body"):
                result["body_fallback"] = "Foundry body takes priority"
            else:
                try:
                    require(not content.get("sections"), "would replace existing sections")
                    english = contexts[target]["entry"]["body"]
                    blocks = page_body(pages, passage, row, key[1], english)
                    bulk["compare_span"](english, blocks)
                    if result["kind"] == "feat":
                        require(feat_units(english, True) == feat_units(blocks, False),
                                "feat introduction, labeled fields or field numbers differ")
                    fields["body"] = blocks
                except ValueError as error:
                    result["body_fallback"] = str(error)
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
            if "passage" in review:
                locator += " " + passage["locator"] + "#" + passage["anchor"]
                revision += "/" + passage["sha256"] + "/" + digest(passage)
            else:
                revision += "/" + review["paragraphs_sha256"]
        mixed = bool(meta)
        if mixed:
            locator = meta["source_locator"] + " | " + locator
            revision = meta["source_revision"] + " | " + revision
        records[target] = (dict(target=target, source_locator=locator, source_revision=revision,
                                edition=(meta["edition"] + " | " if mixed else "") + "PF1 " + row["book"]
                                + (" / " + passage["printing"] if "body" in fields
                                   and "passage" in review else ""),
                                rights_basis="pending source review", notice="mixed" if mixed else "prd",
                                review="provisional", english_sha256=result["english_sha256"]),
                           content | fields)


SCHOOLS = {
    "abjuration": "Bannzauber", "conjuration": "Beschwörung", "divination": "Erkenntnis",
    "enchantment": "Verzauberung", "evocation": "Hervorrufung", "illusion": "Illusion",
    "necromancy": "Nekromantie", "transmutation": "Verwandlung", "universal": "Allgemein",
}
CLASSES = {
    "Magier": "Wizard", "Hexenmeister": "Sorcerer", "Kleriker": "Cleric",
    "Druide": "Druid", "Barde": "Bard", "Paladin": "Paladin", "Waldläufer": "Ranger",
    "Hexe": "Witch", "Alchemist": "Alchemist", "Inquisitor": "Inquisitor",
    "Kampfmagus": "Magus", "Paktmagier": "Summoner", "Antipaladin": "Antipaladin",
    "Blutwüter": "Bloodrager", "Schamane": "Shaman", "Jäger": "Hunter", "Mystiker": "Oracle",
}


PRINTED_CLASSES = {
    "MAG": "Wizard", "HXM": "Sorcerer", "BAR": "Bard", "KLE": "Cleric",
    "DRU": "Druid", "PAL": "Paladin", "WAL": "Ranger",
    "ALC": "Alchemist", "INQ": "Inquisitor", "HEX": "Witch", "PKM": "Summoner",
    "SHA": "Shaman", "WLD": "Ranger", "ANP": "Antipaladin", "MYS": "Oracle", "KAM": "Magus",
}


class SpellTree(PassageTree):
    def __init__(self, source, page):
        self.page = page
        self.next_paragraph = 2
        super().__init__(source)
        require(self.next_paragraph > 2, "missing description")
        require(all(not node.strip() if isinstance(node, str) else node.tag in {"p", "br"}
                    for node in self.stack[0].children), "unnumbered spell material")

    def handle_starttag(self, tag, attrs):
        if tag == "p":
            require(dict(attrs).get("id") == f"p{self.page}-{self.next_paragraph}",
                    "inconsistent paragraphs")
            self.next_paragraph += 1
        super().handle_starttag(tag, attrs)


SCHOOL_LABELS = {
    "Bannzauber": {"Bannmagie"}, "Erkenntnis": {"Erkenntnismagie", "Erkenntniszauber"},
    "Illusion": {"Illusionsmagie", "Illusionen"}, "Verzauberung": {"Verzauberungsmagie"},
    "Hervorrufung": {"Hervorrufungsmagie"}, "Beschwörung": {"Beschwörungsmagie"},
    "Verwandlung": {"Verwandlungsmagie"}, "Allgemein": {"Universal"},
}


def standalone(section, page):
    """Keep one continuous passage outside other, explicitly bounded spell variants."""
    parts = re.split(r"<!--(/?include)-->", section)
    require(len(parts) % 4 == 1, "incomplete spell variants")
    passages = []
    for i in range(0, len(parts), 4):
        if i:
            opening, variant, closing = parts[i - 3:i]
            headings = re.findall(r'<h3 id="h(\d+)-1" class="heading">', variant)
            require(opening == "include" and closing == "/include" and len(headings) == 1
                    and int(headings[0]) != page, "unverified additional material")
        text = re.sub(r"^(?:\s|<br>)+", "", parts[i])
        if text:
            passages.append(text)
    require(len(passages) == 1, "interleaved spell material")
    return passages[0]


def reviewed_links(items, contexts):
    links = {}
    for item in items:
        path, target = item["href"], item["target"]
        require(re.fullmatch(r"/[^/\s][^\s<>]*", path) and path not in links
                and not path.startswith("/Permalink") and "/Zauber/" not in path
                and item["evidence"].strip() and target in contexts
                and contexts[target]["english_sha256"] == item["english_sha256"],
                "invalid, competing or stale cross-reference")
        links[path] = (target, item.get("anchor"))
    return links


def split_spell_paragraphs(root):
    """Treat direct line breaks in reviewed paragraphs as paragraph boundaries."""
    paragraphs = []
    for node in root.children:
        if isinstance(node, str) or node.tag != "p":
            continue  # SpellTree permits only whitespace and breaks between paragraphs.
        parts = [[]]
        for child in node.children:
            if not isinstance(child, str) and child.tag == "br":
                parts.append([])
            else:
                parts[-1].append(child)
        for part in parts:
            if part and isinstance(part[0], str):
                part[0] = part[0].lstrip()
            if part and isinstance(part[-1], str):
                part[-1] = part[-1].rstrip()
            paragraphs.append(HTML["Node"]("p", node.at, children=part))
    return paragraphs


def restore_spell_references(blocks, references, remaining, join_percent):
    """Wrap reviewed spans of existing text. Never replace a resolved link or supply prose."""
    spans = defaultdict(list)
    for item in references:
        node, offset, label = item["node"], item["offset"], item["label"]
        destination = item["target"], item.get("anchor")
        require(type(node) is int and type(offset) is int and offset >= 0 and remaining[destination],
                "unexpected spell reference")
        HTML["link_label"](label, "spell reference")
        spans[node].append(item)
        remaining[destination] -= 1

    def visit(nodes):
        nonlocal index
        for node in nodes:
            if node["type"] != "text":
                if "content" in node:
                    node["content"] = list(visit(node["content"]))
                yield node
                continue
            text = node["text"]
            if join_percent:
                text = re.sub(r"(?<=\d) %", "%", text)
            cursor = 0
            index += 1
            for item in sorted(spans.pop(index, []), key=lambda x: x["offset"]):
                offset, label = item["offset"], item["label"]
                require(cursor <= offset and text.startswith(label, offset), "stale spell reference label")
                if cursor < offset:
                    yield dict(type="text", text=text[cursor:offset])
                link = dict(type="link", target=item["target"], label=label)
                if "anchor" in item:
                    link["anchor"] = item["anchor"]
                yield link
                cursor = offset + len(label)
            if cursor < len(text):
                yield dict(type="text", text=text[cursor:])

    index = -1
    for block in blocks:
        block["content"] = list(visit(block["content"]))
    require(not spans, "missing spell reference node")


def split_spell_sentences(blocks, starts):
    """Split at reviewed sentence starts, preserving inline markup on both sides."""
    plain = HTML["plain"]
    for start in starts:
        matches = [(i, text, text.index(start)) for i, block in enumerate(blocks)
                   if start in (text := plain(block["content"]))]
        require(start.strip() and len(matches) == 1, "missing or ambiguous spell sentence")
        i, text, offset = matches[0]
        require(text.count(start) == 1 and re.search(r"[.!?:]\s*$", text[:offset])
                and start[0].isupper(), "unconfirmed spell sentence")
        nodes = blocks[i]["content"]
        for j, node in enumerate(nodes):
            if not offset:
                break
            length = len(plain([node]))
            if offset < length:
                require(node["type"] == "text", "spell sentence splits markup")
                nodes[j:j+1] = [dict(type="text", text=node["text"][:offset]),
                                dict(type="text", text=node["text"][offset:])]
                j += 1
                break
            offset -= length
        blocks[i:i+1] = [dict(type="paragraph", content=part) for part in (nodes[:j], nodes[j:])]


def spell_header(source, page, row, entry, start=None):
    """Validate the identification and isolate statistics before checking prose."""
    fields = entry["fields"]
    school = row["Schule"]
    require(school and SCHOOLS.get(fields.get("school")) == school, "different school")
    levels = {level["class"]: level["level"] for level in fields["levels"]}
    shared = [(levels[name], row[key]) for key, name in CLASSES.items()
              if name in levels and row.get(key) is not None]
    require(shared and all(str(level) == printed for level, printed in shared),
            "missing or conflicting class levels")
    sections = re.findall(r'<section id="section-content"[^>]*>(.*?)</section>', source, re.S)
    require(len(sections) == 1, "expected one complete content section")
    passage = standalone(sections[0], page)
    match = re.fullmatch(
        r'\s*<a [^>]+ class="anchor" title=""></a>\s*'
        fr'<h3 id="h{page}-1" class="heading"><span class="cl-stat-block-title">([^<>]+)</span>'
        fr'<a class="self-link" href="#h{page}-1"></a></h3>\s*<br>\s*'
        fr'<p id="p{page}-1" class="auto">((?:(?!</?p\b).)*)</p>(.*)', passage, re.S)
    require(match and page_title(unescape(match[1])) == page_title(row["title"]),
            "different spell heading or layout")
    header, description = match[2], match[3]
    if start == "resistance":
        joined = re.fullmatch(r"(.*?<strong>Zauberresistenz:</strong>\s*Ja)<br>(.+)", header, re.S)
        require(joined and not description.strip(), "unexpected joined spell description")
        header = joined[1]
        description = f'<p id="p{page}-2" class="auto">{joined[2]}</p>'
    stats = " ".join(unescape(re.sub("<[^>]+>", "", header.replace("<br>", " "))).split())
    labels = {school} | SCHOOL_LABELS.get(school, set())
    require(any(re.match(r"Schule: " + re.escape(label) + r"\b", stats) for label in labels)
            and "Grad:" in stats,
            "spell header differs from index")
    grades = stats.split("Grad:", 1)[1].split("Zeitaufwand:", 1)[0]
    observed = [(levels[name], int(level)) for group, level in
                re.findall(r"\b([A-ZÄÖÜ]{2,}(?:/[A-ZÄÖÜ]{2,})*)\s*([0-9])\b", grades)
                for code in group.split("/") if (name := PRINTED_CLASSES.get(code)) in levels]
    require(observed and all(a == b for a, b in observed), "unconfirmed printed level")
    return header, description


def spell_body(source, page, row, entry, destinations, start=None, review=None):
    """Extract one complete standalone spell. Never use the index summary as prose."""
    _, description = spell_header(source, page, row, entry, start)
    return spell_description(description, page, entry, destinations, start, review)


def spell_description(description, page, entry, destinations, start, review):
    prose = re.sub(r'<a id="([^"]+)" name="\1" href="#\1" class="anchor" title=""></a>', "", description)
    tree = SpellTree(prose, page)
    english = entry["body"]
    expected = Counter(bulk["PILOT"]["links"](english))
    remaining = expected.copy()

    def resolve(form, address, label, at):
        href = unquote(tree.links[int(address)])
        destination = destinations.get(href)
        if re.fullmatch(r"/[^/]+/Zauber/[^/#?]+", href):
            destination = destinations.get(tree.link_ids[int(address)])
        if destination and remaining[destination]:
            remaining[destination] -= 1
            target, anchor = destination
            return dict(type="link", target=target, label=label) | ({"anchor": anchor} if anchor else {})
        return dict(type="text", text=label)

    root = tree.stack[0]
    children = split_spell_paragraphs(root) if start else root.children
    blocks = HTML["blocks"](children, resolve, root)
    if review:
        require(all(block["type"] == "paragraph" for block in blocks), "expected spell paragraphs")
        restore_spell_references(blocks, review.get("references", []), remaining,
                                 review.get("join_percent") is True)
        split_spell_sentences(blocks, review.get("sentences", []))
    require(Counter(bulk["PILOT"]["links"](blocks)) == expected, "unresolved English links")
    bulk["compare_span"](english, blocks)
    return blocks


def add_spells(directory, index, report, records, rows, contexts, links=(), boundaries=()):
    """Fill missing bodies and display fields for unique title, kind and book leads."""
    owners = defaultdict(list)
    for target, result in report.items():
        if result["kind"] == "spell":
            pages = [result["page"]] if result["status"] == "confirmed" else result["leads"]
            for page in pages:
                owners[page].append(target)
    destinations = reviewed_links(links, contexts)
    reviews = {}
    for item in boundaries:
        target, page = item["target"], item["page"]
        require(target not in reviews and type(page) is int and owners.get(page) == [target]
                and report[target]["status"] == "lead" and "body" in report[target]["missing"]
                and item["english_sha256"] == report[target]["english_sha256"]
                and item["row_sha256"] == rows["spell", page]["digest"]
                and item["start"] in ("paragraph", "resistance") and item["evidence"].strip(),
                "invalid, competing or stale spell boundary review")
        for ref in item.get("references", []):
            require(ref["target"] in contexts and ref["english_sha256"] == contexts[ref["target"]]["english_sha256"],
                    "unknown or stale spell reference target")
        reviews[target] = item
    for page, targets in owners.items():
        if len(targets) == 1 and report[targets[0]]["status"] in {"lead", "confirmed"}:
            destinations[f"a-{page}"] = (targets[0], None)
            destinations[f"/Permalink?page_id={page}"] = (targets[0], None)
    for target, result in report.items():
        if result["kind"] != "spell" or result["status"] != "lead":
            continue
        page, = result["leads"]
        row = rows["spell", page]
        meta, content = records[target]
        path = directory / f"{page}.html"
        review = reviews.get(target)
        try:
            require(len(owners[page]) == 1, "shared PRD page")
            require(path.is_file() and path.resolve().parent == directory.resolve(), "snapshot missing")
            raw = path.read_bytes()
            result["snapshot_sha256"] = sha(raw)
            if review:
                require(review["snapshot_sha256"] == result["snapshot_sha256"], "stale spell snapshot")
            require(digest(index[page]) == row["digest"], "changed spell index")
            source = raw.decode()
            entry = contexts[target]["entry"]
            indexed = index[page] | {"title": row["title"]}
            start = review and review["start"]
            header, description = spell_header(source, page, indexed, entry, start)
        except ValueError as error:
            result["header_fallback"] = str(error)
            if "body" in result["missing"]:
                result["body_fallback"] = str(error)
            continue
        existing = content.get("display", {})
        extra = spell_display(header, entry["fields"], existing)
        additions = {}
        if extra:
            result["added_display"] = sorted(extra)
            additions["display"] = existing | extra
        if "body" in result["missing"]:
            try:
                require(not content.get("sections") and not content.get("paragraphs"), "partial Foundry prose")
                additions["body"] = spell_description(description, page, entry, destinations, start, review)
            except ValueError as error:
                result["body_fallback"] = str(error)
        if not additions:
            continue
        locator = f"https://prd.5footstep.de/Permalink?page_id={page}"
        result.update(status="provisional", added=sorted(additions), page=page, row_sha256=row["digest"])
        revision = row["digest"] + "/" + sha(raw)
        if review:
            result["boundary_review_sha256"] = digest(review)
            revision += "/" + result["boundary_review_sha256"]
        names = (["body"] if "body" in additions else []) + ["display/" + k for k in sorted(extra)]
        records[target] = (meta | dict(
            source_locator=meta["source_locator"] + f" | PRD page {page} ({','.join(names)}) " + locator,
            source_revision=meta["source_revision"] + " | " + revision,
            edition=meta["edition"] + " | PF1 " + row["book"],
            rights_basis="pending source review", notice="mixed"), content | additions)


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
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for arg in ("library", "context", "foundry", "indexes", "evidence", "xtask"):
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--pages", type=Path, help="private directory of reviewed chapter HTML snapshots")
    parser.add_argument("--spell-pages", type=Path, help="local standalone spell snapshots named ID.html")
    args = parser.parse_args()
    with args.context.open("rb") as stream:
        header = decode(stream.readline())
    contexts = bulk["verified_context"](args, dict(library=header["base"], corpus=dict(tag=header["corpus_tag"])))
    pack, records = foundry(args.foundry, contexts)
    rows = indexes(args.indexes)
    evidence = decode(args.evidence.read_bytes())
    books = evidence["books"]
    report = inventory(contexts, records, rows, books)
    apply_reviews(report, records, rows, books, contexts, evidence["reviews"], args.pages)
    if args.spell_pages:
        index = decode((args.indexes / "spell.json").read_bytes())["data"]
        add_spells(args.spell_pages, {row["ID"]: row for row in index}, report, records, rows, contexts,
                   evidence.get("spell_links", []), evidence.get("spell_boundaries", []))
    totals = defaultdict(Counter)
    coverage = defaultdict(Counter)
    for result in report.values():
        for book in ["(all)", *set(result["books"])]:
            group = result["kind"] + "/" + book
            totals[group][result["status"]] += 1
            coverage[group].update("missing_" + field for field in result["missing"])
            if "body" in result["missing"] and result["leads"]:
                coverage[group]["missing_body_with_lead"] += 1
            if "body_fallback" in result:
                coverage[group]["body_withheld"] += 1
            coverage[group].update("added_" + field for field in result.get("added", []))
    output = Path(tempfile.mkdtemp(prefix="cast-iron-prd-"))
    (output / "inventory.json").write_text(dump(dict(
        base=header, evidence_sha256=digest(evidence), totals=totals, fields=coverage, english=report,
        pages=[dict(kind=k, page=p, **row) for (k, p), row in sorted(rows.items())])))
    write_pack(output / "editable", pack, records)
    print(output)


if __name__ == "__main__":
    main()
