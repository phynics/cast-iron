"""Add structurally compatible German PRD passages to a private editable pack."""

import argparse
from collections import Counter, defaultdict
import gzip
from html import unescape
import json
from pathlib import Path
import re
import runpy
import shutil
import tomllib
from urllib.parse import quote

chapters = runpy.run_path(str(Path(__file__).with_name("german-chapters-nested.py")))
prd, pilot = chapters["PRD"], chapters["PILOT"]
require, sha, dump, toml = (prd[k] for k in ("require", "sha", "dump", "toml"))
normalize = pilot["normalized"]
BOOKS = {
    "Grundregelwerk": "core-rulebook", "Expertenregeln": "advanced-players-guide",
    "Ausbauregeln-Magie": "ultimate-magic", "Ausbauregeln-II-Kampf": "ultimate-combat",
    "Ausbauregeln-III-Völker": "advanced-race-guide", "Ausbauregeln-IV-Kampagnen": "ultimate-campaign",
    "Ausbauregeln-V-Legenden": "mythic-adventures", "Ausbauregeln-VI-Klassen": "advanced-class-guide",
    "Ausbauregeln-VII-Okkultes": "occult-adventures", "Ausbauregeln-VIII-Intrigen": "ultimate-intrigue",
    "Ausrüstungskompendium": "ultimate-equipment",
}
OPTIONS = {"Barbar": "ragepower", "Schurke": "talent", "Alchemist": "discovery",
           "Hexe": "hex", "Kampfmagus": "arcana", "Ninja": "ninjatrick"}
INCLUDE = re.compile(r"<!--include-->((?:(?!<!--/?include-->).)*)<!--/include-->", re.S)
HEADING = re.compile(
    r'\s*<h([2-6]) id="h(\d+)-1" class="heading">(?:<span class="cl-stat-block-title">)?'
    r'([^<>]+)(?:</span>)?<a class="self-link" href="#h\2-1"></a></h\1>(.*)', re.S)
LABEL = re.compile(r'\s*(?:<br>\s*)?(<p id="(p\d+-\d+)" class="auto">)\s*'
                   r'<(em|strong)>((?:(?!</\3>).)+)</\3>\s*:?\s*(.*)', re.S)
DIVIDER = re.compile(r'<hr>\s*<p id="p\d+-\d+" class="auto">\s*'
                     r'<strong>(BESCHREIBUNG|ERSCHAFFUNG)</strong>\s*</p>\s*<hr>', re.I)
# Known changes of scope, omitted detail or incompatible descriptions.
HOLDS = {
    "ref/feat/boar-style", "ref/feat/feral-combat-training", "ref/feat/steadfast-personality",
    "ref/feat/greater-spell-specialization", "ref/eq-misc/magnet", "ref/feat/grant-initiative",
    "ref/feat/snap-shot", "ref/feat/power-attack/mythic",
    "ref/carried/core-rulebook/rules/equipment/weapons/weapon-descriptions/shortsword",
    "ref/magic-ring/ring-of-telekinesis", "ref/magic-ring/ring-of-water-walking",
    "ref/magic-wondrous/helm-of-teleportation", "ref/magic-wondrous/cloak-of-resistance",
    "ref/magic-wondrous/mantle-of-faith", "ref/talent/skill-mastery",
    "ref/hex/cauldron", "ref/ragepower/overbearing-advance", "ref/discovery/fast-bombs",
}


def snapshots(root, extra, receipts=None):
    manifest = (root / "manifest.json").read_bytes()
    rows = [(root, row) for row in json.loads(manifest)]
    if receipts is not None:
        receipts.append(dict(rows=len(rows), sha256=sha(manifest)))
    for path in extra:
        raw = path.read_bytes()
        lines = raw.splitlines()
        if receipts is not None:
            receipts.append(dict(rows=len(lines), sha256=sha(raw)))
        rows.extend((path.parent, json.loads(line)) for line in lines)
    for directory, row in rows:
        path = row["path"]
        parts = path.split("/")
        if row.get("status") == "excluded" or "file" not in row or len(parts) < 3 or parts[1] not in BOOKS:
            continue
        if parts[2] not in {"Talente", "Legendäre-Talente", "Ausrüstung", "Magische-Gegenstände",
                            "Neue-Regeln", "Klassen", "Archetypen", "Zauberkundige", *OPTIONS}:
            continue
        file = (directory / row["file"]).resolve()
        require(file.is_relative_to(directory.resolve()), "snapshot escapes directory")
        raw = gzip.decompress(file.read_bytes())
        require(sha(raw) == row["sha256"], "stale snapshot " + path)
        yield path, row["sha256"], raw.decode()


def label(fragment):
    match = LABEL.fullmatch(fragment)
    if match:
        title = unescape(re.sub(r"<[^>]+>", "", match[4])).strip().rstrip(":").strip()
        title = re.sub(r"\s*\((?:AF|ÜF|ZF)\)$", "", title)
        return normalize(title), match[2], match[1] + match[5]


def passages(path, source):
    parts = path.split("/")
    if parts[2] in {"Klassen", "Archetypen", "Zauberkundige", *OPTIONS}:
        # A class feature must end at a sibling anchor. Do not take just its first paragraph.
        anchors = list(chapters["ANCHOR"].finditer(source))
        for start, end in zip(anchors, anchors[1:]):
            parsed = label(source[start.end():end.start()])
            if parsed:
                title, marker, fragment = parsed
                if fragment.count("<p ") == 1 and fragment.strip().endswith("</p>"):
                    yield "class", title, marker, fragment, None
        return
    for fragment in INCLUDE.findall(source):
        heading = HEADING.fullmatch(chapters["ANCHOR"].sub("", fragment, count=1))
        if heading:
            title = prd["page_title"](unescape(heading[3]))
            if parts[2] in {"Talente", "Legendäre-Talente"}:
                yield "feat", title, "h" + heading[2] + "-1", heading[4], None
            else:
                fields = DIVIDER.split(heading[4])
                if len(fields) == 5 and [fields[i].upper() for i in (1, 3)] == ["BESCHREIBUNG", "ERSCHAFFUNG"]:
                    yield "magic", title, "h" + heading[2] + "-1", fields[2], fields[3]
        elif parts[2] == "Ausrüstung" and (parsed := label(fragment)):
            yield "equipment", *parsed, None


def feat_parts(blocks, source):
    """Separate the introduction and each labeled field, retaining link ownership."""
    key = "intro"
    parts = {key: []}
    kind = "t" if source else "type"
    plain = pilot["packed_text"] if source else prd["HTML"]["plain"]
    for block in blocks:
        start = True
        for node in block["content"]:
            if node[kind] == "break":
                start = True
                parts[key].append(node)
                continue
            text = plain([node]).strip()
            if start and node[kind] == "strong" and text.endswith(":"):
                label = normalize(text[:-1])
                key = next((k for k, labels in pilot["FEAT_LABELS"].items() if label in labels), None)
                require(key and key not in parts, "unsupported feat label")
                parts[key] = []
            else:
                parts[key].append(node)
            if text:
                start = False
        parts[key].append({kind: "break"})
    return {k: (" ".join(plain(v).split()), list(pilot["links"](v)))
            for k, v in parts.items() if plain(v).strip()}


def feat_display(english, blocks, fields):
    original = feat_parts(english, True)
    translated = feat_parts(blocks, False)
    require("benefit" in original and original.keys() == translated.keys(), "feat field mismatch")
    display = {}
    for key, (text, links) in original.items():
        wording, destinations = translated[key]
        require(links == destinations and pilot["number_tokens"](text) == pilot["number_tokens"](wording),
                "feat field mismatch")
        if (not links and fields.get(key) and normalize(fields[key]) == normalize(text)
                and normalize(text) != normalize(wording)):
            display[key] = wording
    return display


def compatible(english, fragment, kind, titles):
    while english and english[0]["t"] == "stat_block":
        english = english[1:]
    require(english and all(b["t"] == "paragraph" for b in english), "protected structure")
    # Local fragment links are labels unless the exact German name identifies
    # an English destination. The chapter parser accepts root-relative paths.
    fragment = fragment.replace('href="#', 'href="/#')
    tree = prd["PassageTree"](fragment)
    expected = list(pilot["links"](english))

    def resolve(form, address, name, at):
        matches = titles.get(normalize(name), set())
        if len(matches) == 1:
            target = next(iter(matches))
            if (target, None) in expected:
                return dict(type="link", label=name, target=target)
        return dict(type="text", text=name)

    root = tree.stack[0]
    require(all(not n.strip() if isinstance(n, str) else n.tag in {"p", "br"}
                for n in root.children), "unsupported blocks")
    blocks = prd["HTML"]["blocks"](root.children, resolve, root)
    require(list(pilot["links"](blocks)) == expected, "link mismatch")
    prd["bulk"]["compare_span"](english, blocks)
    if kind == "feat":
        feat_display(english, blocks, {})
    else:
        require(len(english) == len(blocks), "paragraph mismatch")
        for original, translated in zip(english, blocks):
            prd["bulk"]["compare_span"]([original], [translated])
    return blocks


def kind_of(target, entry):
    if entry["kind"] == "item":
        return "magic" if target.startswith("ref/magic-") else "equipment"
    if entry["kind"] in {"feat", "class", "class_option"}:
        return entry["kind"]


def candidates(contexts, records, inventory, pages):
    names = defaultdict(list)
    for target, row in contexts.items():
        entry = row["entry"]
        kind = kind_of(target, entry)
        content = records[target][1]
        if kind == "class":
            for anchor, section in content.get("sections", {}).items():
                if section.get("title") and content.get("title"):
                    names["class", normalize(section["title"])].append((target, anchor))
        elif content.get("title"):
            key = "class" if kind == "class_option" else kind
            names[key, prd["page_title"](content["title"])].append((target, None))
    found = defaultdict(dict)
    for path, digest, source in pages:
        parts = path.split("/")
        for kind, title, marker, fragment, construction in passages(path, source):
            owners = []
            for target, anchor in names[kind, title]:
                entry = contexts[target]["entry"]
                if BOOKS[parts[1]] not in entry["source_ids"]:
                    continue
                if kind == "class":
                    parent = next((part for part in parts[2:] if part in OPTIONS), None)
                    if anchor is None:
                        if OPTIONS.get(parent) != target.split("/")[1]:
                            continue
                    elif parts[-1] != records[target][1]["title"]:
                        continue
                elif kind in {"feat", "magic"}:
                    review = inventory.get(target, {})
                    if (review.get("status") != "confirmed" or review["page"] != int(marker[1:-2])
                            or review["english_sha256"] != contexts[target]["english_sha256"]):
                        continue
                owners.append((target, anchor))
            if len(owners) == 1:
                found[owners[0]][marker, fragment, construction] = (path, digest)
    return found


def run(args):
    require(not args.output.resolve().is_relative_to(Path(__file__).resolve().parents[1]),
            "use a new private output outside the checkout")
    inventory = json.loads((args.library / "inputs/inventory.json").read_bytes())
    header, files = chapters["read_existing"](args.editable, {})
    records, titles = {}, defaultdict(set)
    for target, file in files.items():
        _, front, body = file.read_bytes().split(b"+++\n", 2)
        meta, content = tomllib.loads(front.decode()), prd["decode"](body)
        records[target] = meta, content
        if "title" in content:
            titles[normalize(content["title"])].add(target)
    contexts, seen = {}, set()
    counts = defaultdict(Counter)
    with args.context.open("rb") as stream:
        require(json.loads(next(stream)) == inventory["base"], "stale English context")
        for line in stream:
            row = json.loads(line)
            entry = row["entry"]
            target = entry["id"]
            if target in records:
                require(target not in seen, "duplicate English target")
                seen.add(target)
                require(records[target][0]["english_sha256"] == row["english_sha256"], "stale " + target)
            if kind := kind_of(target, entry):
                if target in records:
                    contexts[target] = row
                else:
                    counts[kind]["no existing record"] += 1
    require(seen == records.keys(), "record missing from English context")
    receipts = []
    pages = snapshots(args.library, args.extra, receipts)
    found = candidates(contexts, records, inventory["english"], pages)
    additions, ledger = {}, []
    for target, context in contexts.items():
        kind = kind_of(target, context["entry"])
        meta, content = records[target]
        anchors = list(content.get("sections", {})) if kind == "class" else [None]
        if not anchors:
            counts[kind]["no section title"] += 1
        for anchor in anchors:
            destination = content if anchor is None else content["sections"][anchor]
            matches = found[target, anchor]
            if "body" in destination:
                counts[kind]["existing body"] += 1
                continue
            if target in HOLDS or content.get("paragraphs") or meta["review"] != "provisional":
                counts[kind]["held"] += 1
                continue
            if len(matches) != 1:
                counts[kind]["ambiguous" if matches else "no bounded match"] += 1
                continue
            ((marker, fragment, construction), (path, digest)), = matches.items()
            try:
                spans = pilot["spans"](context)
                require(anchor in spans, "unsupported section")
                blocks = compatible(spans[anchor][1], fragment, kind, titles)
            except ValueError as error:
                reason = re.sub(r"^\d+:\d+: ", "", str(error))
                counts[kind][reason.split(" at ")[0][:90]] += 1
                continue
            destination["body"] = blocks
            counts[kind]["added"] += 1
            fields = [f"sections/{anchor}/body" if anchor else "body"]
            if kind == "feat":
                display = feat_display(spans[None][1], blocks, context["entry"].get("fields", {}))
                for key, wording in display.items():
                    if key not in content.setdefault("display", {}):
                        content["display"][key] = wording
                        fields.append("display/" + key)
                        counts[kind]["display " + key] += 1
            if (construction and "sec-construction" in spans
                    and not any(pilot["links"](context["entry"]["body"][dict(context["headings"])["sec-construction"]]))):
                section = content.setdefault("sections", {}).setdefault("sec-construction", {})
                if "title" not in section:
                    section["title"] = construction
                    fields.append("sections/sec-construction/title")
                    counts[kind]["construction title"] += 1
            locator = "https://prd.5footstep.de" + quote(path) + "#" + marker
            ledger.append(dict(target=target, fields=fields, source=locator, sha256=digest,
                               english_sha256=context["english_sha256"]))
            for key, value in [("source_locator", locator), ("source_revision", digest),
                               ("edition", "PF1 " + path.split("/")[1])]:
                if value not in meta[key].split(" | "):
                    meta[key] += " | " + value
            if meta["notice"] != "prd":
                require(meta["notice"] in {"foundry", "mixed"}, "unsupported prior notice")
                meta["notice"] = "mixed"
            additions[target] = meta, content
    args.output.mkdir(mode=0o700)
    out = args.output / "editable"
    shutil.copytree(args.editable, out)
    if additions:
        header["revision"] = "features-" + prd["digest"]([header["revision"], additions])[:24]
    notices = header.pop("notices")
    (out / "pack.toml").write_text(toml(header) + "\n[notices]\n" + toml(notices))
    for target, (meta, content) in additions.items():
        require(meta["notice"] in notices, "missing source notice")
        (out / "records" / files[target].name).write_text("+++\n" + toml(meta) + "+++\n" + dump(content))
    (args.output / "features.json").write_text(dump(dict(manifests=receipts, counts=counts, additions=ledger)))
    print(dump(counts))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("context", "library", "editable", "output"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--extra", type=Path, action="append", default=[], help="additional local JSONL manifest")
    run(parser.parse_args())
