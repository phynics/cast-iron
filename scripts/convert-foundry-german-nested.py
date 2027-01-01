#!/usr/bin/env python3
"""Convert local Foundry inventory mappings into draft Cast Iron language-pack records."""

import argparse
from collections import Counter, defaultdict
from fractions import Fraction
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import tarfile
import tomllib
import zipfile

INVENTORY = runpy.run_path(str(Path(__file__).with_name("foundry-german-nested.py")))
HTML = runpy.run_path(str(Path(__file__).with_name("foundry-translation-html.py")))
Unsupported = HTML["Unsupported"]

FEAT_LABELS = {
    "prerequisites": ("prerequisite", "prerequisites", "voraussetzung", "voraussetzungen",
                      "vorraussetzung", "vorraussetzungen", "vorraussetungen"),
    "benefit": ("benefit", "benefits", "vorteil", "vorteile"),
    "normal": ("normal", "normalerweise"),
    "special": ("special", "speziell", "besonders"),
}
SAVES = {
    "fortitude": "zähigkeit", "reflex": "reflex", "will": "willen", "half": "halbiert",
    "negates": "keine wirkung", "none": "keiner", "harmless": "harmlos",
}
SPELL_WORDING = {
    "range": {"personal": "persönlich", "touch": "berührung", "unlimited": "unbegrenzt"},
    "duration": {"instantaneous": "augenblicklich", "concentration": "konzentration",
                 "permanent": "permanent"},
}
FOUNDRY_CLASS_NAMES = {"summonerunchained": "unchained summoner"}
SPELL_NUMERIC_FIELDS = {
    "range": "range", "duration": "duration", "save": "saving_throw",
    "target": "Target", "spellArea": "Area", "spellEffect": "Effect",
}
DICE_TOKEN = re.compile(
    r"(?<![\w.,])(?P<prefix>[+-]\s*)?(?:(?P<count>\d+)\s*)?[dDwW]\s*(?P<sides>\d+|%)"
    r"(?:s\b)?(?:\s*(?P<sign>[+-])\s*(?P<modifier>\d+))?(?![\w%]|[.,]\d)")
DICE_GROUP_END = re.compile(r"(?:\s*[])}])*")
NUMBER = re.compile(r"(?<![\d.,])(?:[+\-−–]\s*)?\d+(?:(?:[.,]\d+)+|/\d+)?%?")
METRES = {
    "feet": Fraction(3, 10), "foot": Fraction(3, 10), "ft": Fraction(3, 10),
    "Fuß": Fraction(3, 10),
    "inch": Fraction(1, 40), "inches": Fraction(1, 40),
    "mile": 1500, "miles": 1500,
    "cm": Fraction(1, 100), "m": 1, "Meter": 1, "Metern": 1, "km": 1000,
}
LENGTH = re.compile(rf"(?:\s*-\s*|\s*)({'|'.join(METRES)})(?![\w²³]|\s*[²³])")
RANGE_PREFIX = re.compile(r"\d\s*(?:-\s*|\s+(?:to|bis)\s+)?$")
SPACE = re.compile(r"\s+")


def dump(value):
    return json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def number_tokens(text):
    text = text.replace("−", "-").replace("–", "-")
    tokens = Counter()
    for match in DICE_TOKEN.finditer(text):
        count = match["count"] or "1"
        sides = "100" if match["sides"] == "%" else match["sides"]
        modifier = (match["sign"] or "") + (match["modifier"] or "")
        prefix = SPACE.sub("", match["prefix"] or "")
        group_end = DICE_GROUP_END.match(text, match.end()).end()
        unit = LENGTH.match(text, group_end)
        # A roll in feet isn't a roll in metres. Preserve the unit scale
        # because converting the whole expression would change its values.
        scale = f":length:{METRES[unit[1]]}" if unit else ""
        tokens[f"{prefix}{count}d{sides}{modifier}{scale}"] += 1
    text = DICE_TOKEN.sub(lambda match: " " * len(match[0]), text)
    for match in NUMBER.finditer(text):
        number = SPACE.sub("", match[0])
        unit = LENGTH.match(text, match.end())
        if (unit and not RANGE_PREFIX.search(text[:match.start()])
                and re.fullmatch(r"[+-]?\d+(?:[.,]\d{1,2}|/\d+)?", number)):
            # The pinned PF1 pairs use 1.5 m per 5 ft, 2.5 cm per inch
            # and 1.5 km per mile. Keep the localized prose verbatim.
            try:
                length = Fraction(number.replace(",", ".")) * METRES[unit[1]]
            except ZeroDivisionError:
                pass
            else:
                sign = number[0] if number.startswith("+") or (not length and number.startswith("-")) else ""
                tokens[f"length:{sign}{length}"] += 1
                continue
        if unit:
            tokens[f"unconverted:{number}:{unit[1]}"] += 1
            continue
        tokens[number.replace(",", ".")] += 1
    return tokens


def normalized(text):
    return SPACE.sub(" ", text).strip().casefold()


def packed_text(nodes):
    return "".join(n.get("v", " " if n["t"] == "break" else packed_text(n.get("c", [])))
                   for n in nodes)


def body_text(blocks, source=False):
    words = []
    for block in blocks:
        kind = block["t" if source else "type"]
        if kind == "paragraph":
            words.append((packed_text if source else HTML["plain"])(block["content"]))
        elif kind == "list":
            words.extend(body_text(item, source) for item in block["items"])
        elif kind == "table":
            if source:
                cells = (cell["content"] for group in ("head", "body", "foot")
                         for row in block.get(group, []) for cell in row["cells"])
            else:
                cells = iter([*block["headings"], *(cell for row in block["rows"] for cell in row)])
            words.extend((packed_text if source else HTML["plain"])(cell) for cell in cells)
    return " ".join(words)


def paragraph_count(blocks, key):
    count = 0
    for block in blocks:
        if block[key] == "paragraph":
            count += 1
        elif block[key] == "list":
            count += sum(paragraph_count(item, key) for item in block["items"])
    return count


def links(value):
    if isinstance(value, list):
        for item in value:
            yield from links(item)
    elif isinstance(value, dict):
        if value.get("t", value.get("type")) == "link":
            yield value["target"], value.get("anchor")
        for child in value.values():
            yield from links(child)


def structure(body, source=False):
    """Compare non-prose structure and table dimensions, descending into lists."""
    result = []
    for block in body:
        kind = block["t" if source else "type"]
        if kind == "paragraph":
            if source and block.get("style"):
                raise Unsupported("English paragraph uses a structural style")
            continue
        if kind == "list":
            result.append(("list", block["ordered"], [structure(item, source) for item in block["items"]]))
        elif kind == "table":
            if source:
                rows = [*block.get("head", []), *block["body"]]
                if (block.get("caption") or block.get("foot") or len(block.get("head", [])) != 1
                        or any(cell.get("colspan", 1) != 1 or cell.get("rowspan", 1) != 1
                               for row in rows for cell in row["cells"])):
                    raise Unsupported("English table has structure outside format 1")
                cells = [[packed_text(cell["content"]) for cell in row["cells"]] for row in rows]
            else:
                cells = [[HTML["plain"](cell) for cell in row] for row in [block["headings"], *block["rows"]]]
            result.append(("table", [[(bool(cell.strip()), number_tokens(cell)) for cell in row] for row in cells]))
        else:
            raise Unsupported(f"English span contains structural block {kind}")
    return result


def spans(context):
    body = context["entry"]["body"]
    keys = {index: key for key, index in context["headings"] if index is not None}
    result = {}
    start, key, level = 0, None, None
    for index, block in enumerate(body):
        if block["t"] == "heading":
            result[key] = (level, body[start:index])
            start, key, level = index + 1, keys.get(index, ""), block["level"]
            if not key:
                raise Unsupported("English heading has no canonical key")
    result[key] = (level, body[start:])
    return result


def body_overlays(body, context):
    source = spans(context)
    overlay = {}
    key, title, translated = None, None, []
    last_index = -1

    def save():
        nonlocal last_index
        index = list(source).index(key)
        if index <= last_index:
            raise Unsupported(f"duplicate or reordered section {key}")
        last_index = index
        _, english = source[key]
        while english and english[0]["t"] == "stat_block":
            english = english[1:]
        if translated:
            english_text, localized = body_text(english, True), body_text(translated)
            if number_tokens(english_text) != number_tokens(localized):
                raise Unsupported(f"numeric discrepancy in {key or 'initial span'}")
            if not english or structure(english, True) != structure(translated):
                raise Unsupported(f"body structure differs in {key or 'initial span'}")
            if paragraph_count(english, "t") > paragraph_count(translated, "type"):
                raise Unsupported(f"possible omitted prose in {key or 'initial span'}")
            if Counter(links(english)) - Counter(links(translated)):
                raise Unsupported(f"English links omitted in {key or 'initial span'}")
            if normalized(english_text) == normalized(localized):
                raise Unsupported(f"untranslated prose in {key or 'initial span'}")
        elif english and any(block["t"] != "entry_link" for block in english):
            raise Unsupported(f"missing prose in {key or 'initial span'}")
        overlay[key] = {}
        if title:
            overlay[key]["title"] = title
        if translated:
            overlay[key]["body"] = translated

    for block in body:
        if block["type"] != "section":
            translated.append(block)
            continue
        save()
        key, title, translated = block["key"], block["title"], []
        if key not in source or source[key][0] != block["level"]:
            raise Unsupported(f"unmapped section {key}")
        index = dict(context["headings"])[key]
        if any(links(context["entry"]["body"][index])):
            raise Unsupported(f"English section title contains links: {key}")
    save()
    if set(source) - set(overlay):
        raise Unsupported("English sections omitted")
    result = overlay.pop(None)
    sections = {key: value for key, value in overlay.items() if value}
    if sections:
        result["sections"] = sections
    return result


def label_values(blocks):
    values = defaultdict(list)
    active = None
    incomplete = set()
    for block in blocks:
        label = None
        rest = []
        if block["type"] == "paragraph" and block["content"][0]["type"] == "strong":
            heading, *rest = block["content"]
            label = normalized(HTML["plain"](heading["content"])).rstrip(":")
        key = next((key for key, labels in FEAT_LABELS.items() if label in labels), None)
        if key is None and active is not None:
            incomplete.add(active)
        if key is not None:
            active = key
            values[key].append((HTML["plain"](rest).lstrip(": ").strip(), list(links(rest))))
    return values, incomplete


SIMPLE_REQUIREMENTS = (
    (("str", "strength"), ("st", "stärke")),
    (("dex", "dexterity"), ("ge", "geschicklichkeit", "geschick")),
    (("con", "constitution"), ("ko", "konstitution")),
    (("int", "intelligence"), ("in", "intelligenz")),
    (("wis", "wisdom"), ("we", "weisheit")),
    (("cha", "charisma"), ("ch", "charisma")),
    (("caster level",), ("zauberstufe",)),
)


def same_simple_requirement(english, localized):
    """Compare a whole single threshold without interpreting other prerequisite prose."""
    original = re.fullmatch(r"([a-z ]+) ([1-9][0-9]*)\.?", normalized(english))
    translated = re.fullmatch(r"([a-zäöü ]+) ([1-9][0-9]*)\.?", normalized(localized))
    return bool(original and translated and original[2] == translated[2] and any(
        original[1] in source and translated[1] in german for source, german in SIMPLE_REQUIREMENTS))


def save_semantics(text, localized):
    words = SAVES.values() if localized else SAVES
    result = []
    remaining = normalized(text)
    for canonical, word in zip(SAVES, words):
        matches = list(re.finditer(rf"\b{word}\b", remaining))
        if len(matches) > 1:
            return None
        if matches:
            result.append((matches[0].start(), canonical))
            # Preserve offsets as tokens are removed.
            remaining = re.sub(rf"\b{word}\b", " " * len(word), remaining)
    return [word for _, word in sorted(result)] if result and not re.search(r"\w", remaining) else None


def spell_display(fields, actions, display, flag):
    translated_actions = {}
    if len(actions) == 1:
        translated_actions = actions[0]
    for key, equivalents in SPELL_WORDING.items():
        english = fields.get(key)
        localized = translated_actions.get(key)
        if english and isinstance(localized, str) and equivalents.get(normalized(english)) == normalized(localized):
            display[key] = localized.strip()
    saves = [action["save"] for action in actions if action.get("save")]
    english = fields.get("saving_throw")
    if saves and english:
        expected = save_semantics(english, False)
        if (len(actions) == 1 and len(saves) == 1 and isinstance(saves[0], str)
                and expected and expected == save_semantics(saves[0], True)):
            display["saving_throw"] = saves[0].strip()
        else:
            flag("actions.save", "saving throw wording or action cardinality needs comparison", blocks=False)

    canonical = fields | dict(fields.get("effects", []))
    for index, action in enumerate(actions):
        for key, value in sorted(action.items()):
            field_name = SPELL_NUMERIC_FIELDS.get(key)
            if field_name in display:
                continue
            locator = f"actions[{index}].{key}"
            english = canonical.get(field_name)
            if english and isinstance(value, str) and number_tokens(english) != number_tokens(value):
                flag(locator, "numeric discrepancy against canonical spell field", blocks=False)
            else:
                flag(locator, "action field remains English; actions are never executed", blocks=False)
    for key in ("casting_time", "components", "range", "duration", "saving_throw", "spell_resistance"):
        if fields.get(key) and key not in display:
            flag(f"display.{key}", "canonical field has no safe display overlay", blocks=False)


def differences(mapping, value, system, context, resolve):
    """Return overlays plus diagnostics. Any discrepancy withholds the body."""
    fields = context["entry"]["fields"]
    kind = fields["kind"]
    issues = []

    def flag(field, reason, *, blocks=True):
        issues.append({"field": field, "reason": reason, "withhold_body": blocks})

    if not isinstance(value, dict):
        flag("entry", "translation record must contain named fields")
        return {}, issues
    if not isinstance(system, dict):
        flag("system", "pinned Foundry record has no structured rules data")
        return {}, issues

    content = {}
    title = value.get("name")
    if isinstance(title, str) and title.strip() and not re.search(r"[<>]|@\w+\[", title):
        content["title"] = title.strip()
        if normalized(title) == normalized(mapping["key"]):
            flag("name", "title unchanged from the Foundry base", blocks=False)
    else:
        flag("name", "missing or unsupported title", blocks=False)

    body = []
    body_matches = False
    try:
        description = value.get("description")
        if not isinstance(description, str) or not description.strip():
            raise Unsupported("missing description")
        body = HTML["parse"](description, resolve)
        description_fields = system.get("description")
        base_description = description_fields.get("value") if isinstance(description_fields, dict) else None
        if not isinstance(base_description, str) or not base_description.strip():
            raise Unsupported("missing pinned Foundry base description")
        # Foundry comparison ignores HTML presentation and detects obvious numeric drift.
        english_text = comparison_text(base_description)
        localized_text = body_text(body)
        if number_tokens(english_text) != number_tokens(localized_text):
            flag("description", "numeric discrepancy against pinned Foundry base")
        if normalized(english_text) == normalized(localized_text):
            flag("description", "description matches pinned English Foundry text")
        if not body:
            raise Unsupported("empty description")
        overlays = body_overlays(body, context)
        body_matches = True
    except Unsupported as error:
        flag("description", str(error))
        overlays = {}

    display = {}
    if kind == "spell":
        canonical = {normalized(row["class"]): row["level"] for row in fields["levels"]}
        learned = system.get("learnedAt")
        classes = learned.get("class") if isinstance(learned, dict) else None
        if not isinstance(classes, dict):
            flag("system.learnedAt.class", "Foundry class/level associations are missing")
        else:
            foundry = {FOUNDRY_CLASS_NAMES.get(normalized(cls), normalized(cls)): level
                       for cls, level in classes.items()}
            if (len(foundry) != len(classes) or len(canonical) != len(fields["levels"])
                    or any(type(level) is not int for level in foundry.values()) or canonical != foundry):
                flag("system.learnedAt.class", "Foundry class/level associations differ from canonical English")
        actions = value.get("actions", [])
        if not isinstance(actions, list) or any(not isinstance(action, dict) for action in actions):
            flag("actions", "unsupported action structure")
            actions = []
        spell_display(fields, actions, display, flag)
    elif kind == "feat":
        values, incomplete = label_values(body)
        for key in FEAT_LABELS:
            if not fields.get(key) and not values[key]:
                continue
            if not fields.get(key) or len(values[key]) != 1 or not values[key][0][0]:
                flag(f"description.{key}", "missing, extra or repeated feat field")
                continue
            wording, localized_links = values[key][0]
            if number_tokens(wording) != number_tokens(fields[key]):
                flag(f"description.{key}", "numeric discrepancy against canonical feat field")
                continue
            if key == "prerequisites":
                required = set(fields.get("prerequisite_feats", []))
                if required != {target for target, _ in localized_links}:
                    flag(f"description.{key}", "prerequisite links differ from canonical feat IDs")
                elif (required or key in incomplete
                      or not same_simple_requirement(fields[key], wording)):
                    flag(f"description.{key}", "prerequisite equivalence needs review")
                continue
            if key in incomplete:
                flag(f"description.{key}", "multi-block feat field withheld from display", blocks=False)
                continue
            if not body_matches:
                flag(f"description.{key}", "description comparison failed; display field withheld", blocks=False)
                continue
            if localized_links:
                flag(f"description.{key}", "links retained in typed body only", blocks=False)
            elif normalized(wording) != normalized(fields[key]):
                display[key] = wording
            else:
                flag(f"description.{key}", "display wording unchanged from English", blocks=False)

    reported_action_fields = {"actions"} if kind == "spell" else set()
    for key in sorted(value.keys() - {"name", "description"} - reported_action_fields):
        flag(key, "source field has no safe overlay", blocks=False)

    if not any(issue["withhold_body"] for issue in issues):
        content.update(overlays)
    if display:
        content["display"] = display
    return content, issues


def comparison_text(source):
    # This text is used only for diagnostics, never emitted. Use HTMLParser
    # so a '>' in a quoted attribute cannot leak attribute digits into checks.
    from html.parser import HTMLParser

    class Text(HTMLParser):
        parts = None

        def handle_data(self, data):
            self.parts.append(data)

        def handle_starttag(self, tag, attrs):
            if tag == "br" or (self.parts and tag in HTML["PARAGRAPH_BOUNDARY"]):
                self.parts.append(" ")

        def handle_endtag(self, tag):
            if tag in {"p", "li", "td", "th", "div"}:
                self.parts.append(" ")

    parser = Text()
    parser.parts = []
    parser.feed(source)
    parser.close()
    text = HTML["REFERENCE"].sub(lambda match: match[3] or "", "".join(parser.parts))
    return HTML["DICE"].sub(lambda match: match[1], text)


def select(english, german):
    if english["status"] == "excluded":
        raise Unsupported("inventory exclusion")
    reviewed = english["reviewed"]
    if reviewed:
        if len(reviewed) != 1:
            raise Unsupported("multiple reviewed source records need an editorial split")
        mapping = reviewed[0]
        if len(german[mapping["pack"], mapping["key"]]["reviewed"]) != 1:
            raise Unsupported("shared source record needs an editorial split")
        return mapping, "reviewed_mapping"
    winners = INVENTORY["winning_candidates"](english["candidates"])
    if english["status"] != "needs_review" or len(winners) != 1:
        raise Unsupported(f"inventory status {english['status']}")
    pack = INVENTORY["KINDS"][english["kind"]]
    row = german[pack, winners[0]]
    if (INVENTORY["winning_candidates"](row["candidates"]) != [english["english_id"]]
            or row["status"] != "needs_review" or len(row["dedicated_base"]) != 1
            or english["candidates"][row["key"]] == "family"):
        raise Unsupported("mapping lacks a unique reciprocal non-family candidate and dedicated record")
    return {"english_id": english["english_id"], "pack": pack, "key": row["key"],
            "record": row["dedicated_base"][0], "english_sha256": english["english_sha256"],
            "translation_sha256": row["translation_sha256"]}, "draft_candidate"


def read_context(path, tag):
    with path.open(encoding="utf-8") as stream:
        header = json.loads(next(stream))
        if header["corpus_tag"] != tag:
            raise ValueError("compiled English corpus tag differs from source pin")
        return header["base"], {row["entry"]["id"]: row for row in map(json.loads, stream)}


def systems(path, selected):
    # PyYAML is used for data only. Never load or execute Foundry scripts.
    import yaml

    found = {}
    with tarfile.open(path, "r|*") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            if not member.isfile() or len(parts) != 4 or parts[1] != "packs" or not parts[-1].endswith(".yaml"):
                continue
            filename = parts[-1].removesuffix(".yaml")
            key = f"pf1.{parts[2]}.{filename.rsplit('.', 1)[-1]}"
            if key in selected:
                document = yaml.safe_load(archive.extractfile(member).read())
                if document["_key"] != f"!items!{key.rsplit('.', 1)[-1]}":
                    raise ValueError(f"Foundry file key differs from selected record: {key}")
                found[key] = document["system"]
    if selected - found.keys():
        raise ValueError(f"missing Foundry YAML records: {sorted(selected - found.keys())}")
    return found


def resolver(records, approved, contexts):
    def resolve(form, address, label, at):
        record, anchor = HTML["reference_record"](form, address, records)
        if record is not None and records[record]["category"] == "folders":
            raise Unsupported(f"{at}: link addresses a Foundry folder: {address}")
        candidates = approved.get(record, set())
        if len(candidates) != 1:
            reason = "unknown address" if record is None else "unmapped or ambiguous target"
            raise Unsupported(f"{at}: {reason}: @{form}[{address}]")
        target = next(iter(candidates))
        if not target.startswith("ref/") or target not in contexts:
            raise Unsupported(f"{at}: target missing from compiled English: {target}")
        if anchor is not None and anchor not in dict(contexts[target]["headings"]):
            raise Unsupported(f"{at}: unknown canonical section: {target}#{anchor}")
        label = records[record]["title"] if label is None else label
        result = {"type": "link", "target": target, "label": HTML["link_label"](label, at)}
        if anchor is not None:
            result["anchor"] = anchor
        return result
    return resolve


def convert(args, *, resolve=None):
    pin = tomllib.loads(args.pin.read_text())
    source, _ = INVENTORY["read_corpus"](args.corpus, pin)
    records = INVENTORY["read_base"](args.base)
    _, german = INVENTORY["read_german"](args.german, args.german_revision)
    overrides = json.loads(args.overrides.read_bytes(), object_pairs_hook=INVENTORY["unique_object"]) if args.overrides else {}
    reports = INVENTORY["audit"](source, records, german, overrides)
    base, contexts = read_context(args.context, pin.get("tag"))
    german_rows = {(row["pack"], row["key"]): row for row in reports["german"]}
    english_rows = {row["english_id"]: row for row in reports["english"]}
    ids = args.targets.read_text().split()
    if not ids or len(set(ids)) != len(ids):
        raise ValueError("target file must contain distinct permanent IDs")
    approved, report, selection = defaultdict(set), {}, {}
    for row in overrides.get("mappings", []):
        approved[row["record"]].add(row["english_id"])
    linked = {identity for targets in approved.values() for identity in targets}
    for identity in sorted(set(ids) | linked):
        row = english_rows[identity]
        entry = contexts[identity]["entry"]
        if (not identity.startswith("ref/") or entry["kind"] != row["kind"]
                or entry["title"] != row["title"] or sorted(entry["source_ids"]) != row["books"]):
            raise ValueError(f"compiled English identity differs from pinned corpus: {identity}")
    for identity in sorted(ids):
        row = english_rows[identity]
        details = report[identity] = {
            "kind": row["kind"], "books": row["books"], "fields": [],
            "candidate_keys": INVENTORY["winning_candidates"](row["candidates"]),
        }
        try:
            mapping, status = select(row, german_rows)
        except Unsupported as error:
            details.update(status="withheld_mapping", reason=str(error))
            continue
        if (mapping["english_sha256"] != source[identity]["english_sha256"]
                or mapping["translation_sha256"] != INVENTORY["value_sha"](german[mapping["pack"]][mapping["key"]])):
            raise ValueError(f"stale inventory mapping: {identity}")
        selection[identity] = mapping, status

    base_systems = systems(args.base, {mapping["record"] for mapping, _ in selection.values()})
    if resolve is None:
        resolve = resolver(records, approved, contexts)
    all_records = {}
    for identity, (mapping, status) in selection.items():
        locator = f"translations/{mapping['pack']}.json#/entries/" + mapping["key"].replace("~", "~0").replace("/", "~1")
        value = german[mapping["pack"]][mapping["key"]]
        content, issues = differences(mapping, value, base_systems[mapping["record"]], contexts[identity], resolve)
        # Report all inventory link observations, even when the strict parser
        # stops at the first unsafe node. Include field paths for review.
        references = list(INVENTORY["references"](value, records, approved))
        for ref in references:
            try:
                link = resolve(ref["form"], ref["target"], None, "inventory")
                ref.update(status="mapped", english_id=link["target"])
            except Unsupported as error:
                ref.update(status="unresolved", reason=str(error), english_id=None)
        details = report[identity]
        details.update(status=status, source_locator=locator, foundry_record=mapping["record"],
                       corpus_source_sha256=mapping["english_sha256"], translation_sha256=mapping["translation_sha256"],
                       compiled_entry_sha256=contexts[identity]["english_sha256"], fields=sorted(content),
                       display_fields=sorted(content.get("display", {})), issues=issues, references=references)
        if content:
            metadata = {"target": identity, "source_locator": locator, "source_revision": args.german_revision,
                        "edition": f"Foundry PF1 {args.base_revision}; printing pending",
                        "rights_basis": "pending source review", "notice": "foundry",
                        "review": "draft", "english_sha256": contexts[identity]["english_sha256"]}
            all_records[identity] = (metadata, content)

    args.output.mkdir()
    (args.output / "records").mkdir()
    for identity, (metadata, content) in all_records.items():
        filename = INVENTORY["sha"](identity.encode()) + ".translation"
        (args.output / "records" / filename).write_text(
            "+++\n" + toml_lines(metadata) + "+++\n" + dump(content), encoding="utf-8")
    totals = {kind: dict(Counter(field for row in report.values() if row["kind"] == kind
                                 for field in ("requested", row["status"], *row["fields"])))
              for kind in INVENTORY["KINDS"]}
    (args.output / "conversion-report.json").write_text(dump({
        "base": base, "totals": totals, "records": report, "draft_records": len(all_records),
        "inventory_summary": reports["summary"]["pilot_totals"],
        "snapshots": {name: INVENTORY["sha"](getattr(args, name).read_bytes())
                      for name in ("corpus", "base", "german")},
        "base_revision": args.base_revision, "german_revision": args.german_revision,
    }), encoding="utf-8")
    # A partial conversion cannot be opened by the pack compiler.
    header = {"format_version": 1, "locale": "de", "revision": args.german_revision}
    (args.output / "pack.toml").write_text(toml_lines(header) + "\n[notices]\n" + toml_lines({
        "foundry": "Source attribution pending determination: Foundry PF1 German module " + args.german_revision
    }), encoding="utf-8")


def toml_lines(values):
    # JSON basic string escaping is valid TOML for these strings with Unicode kept literal.
    return "".join(f"{key} = {json.dumps(value, ensure_ascii=False)}\n" for key, value in values.items())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("corpus", "base", "german", "context", "targets", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--pin", type=Path, default=Path("sources/corpus.toml"))
    parser.add_argument("--base-revision", default="v11.11")
    parser.add_argument("--german-revision", default="11.5.2")
    parser.add_argument("--overrides", type=Path)
    try:
        convert(parser.parse_args())
    except (OSError, ValueError, KeyError, tarfile.TarError, zipfile.BadZipFile, ImportError) as error:
        parser.exit(1, f"conversion failed: {error}\n")


if __name__ == "__main__":
    main()
