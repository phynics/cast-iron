"""Source citation evidence for the local PF1 mapping ledger."""

from collections import Counter, defaultdict
from pathlib import PurePosixPath
import re
import tarfile
import tomllib
import unicodedata

# Foundry's Paizo product codes are distinct from corpus publication IDs.
BOOKS = {
    "PZO1110": "core-rulebook",
    "PZO1115": "advanced-players-guide",
    "PZO1117": "ultimate-magic",
    "PZO1118": "ultimate-combat",
    "PZO1121": "advanced-race-guide",
    "PZO1123": "ultimate-equipment",
    "PZO1125": "ultimate-campaign",
    "PZO1126": "mythic-adventures",
    "PZO1129": "advanced-class-guide",
    "PZO1131": "pathfinder-unchained",
    "PZO1132": "occult-adventures",
    "PZO1134": "ultimate-intrigue",
    "PZO1135": "horror-adventures",
    "PZO1139": "book-of-the-damned",
    "PZO1140": "ultimate-wilderness",
}
KINDS = {"spell", "feat", "item", "class_option"}
OPTION_CLASSES = {
    "advanced-rogue-talent": "rogue",
    "alchemist-discovery": "alchemist",
    "arcanist-exploit": "arcanist",
    "bardic-masterpiece": "bard",
    "investigator-talent": "investigator",
    "kineticist-wild-talent": "kineticist",
    "magus-arcana": "magus",
    "medium-spirit": "medium",
    "ninja-trick": "ninja",
    "oracle-curse": "oracle",
    "oracle-mystery": "oracle",
    "oracle-revelation": "oracle",
    "rage-power": "barbarian",
    "ranger-trap": "ranger",
    "rogue-talent": "rogue",
    "shifter-aspect": "shifter",
    "slayer-talent": "slayer",
    "social-talent": "vigilante",
    "sorcerer-bloodline": "sorcerer",
    "summoner-evolution": "summoner",
    "vigilante-talent": "vigilante",
    "warpriest-blessing": "warpriest",
    "witch-grand-hex": "witch",
    "witch-hex": "witch",
    "witch-major-hex": "witch",
    "witch-patron": "witch",
}
TYPES = {
    "pf1.spells": "spell",
    "pf1.feats": "feat",
    "pf1.class-abilities": "class_option",
    "pf1.items": "item",
    "pf1.technology": "item",
    "pf1.weapons-and-ammo": "item",
    "pf1.armors-and-shields": "item",
}


def english_evidence(row, headings):
    entry = row["entry"]
    variants = sorted(link["target"] for link in entry.get("links", [])
                      if link["target"].startswith(entry["id"] + "-")
                      or link["target"].startswith(entry["id"] + "/"))
    if entry["kind"] == "spell" and not entry.get("sources"):
        # A synthesized family can also link to children whose IDs do not extend its own.
        variants = sorted(link["target"] for link in entry.get("links", [])
                          if link["target"].startswith("ref/spell/"))
    feature_anchors = {feature["anchor"] for feature in entry["fields"].get("features", [])}
    return dict(citations=entry.get("sources", []), variants=variants, title=entry["title"],
                option=entry["fields"] if entry["kind"] == "class_option" else None,
                feature_paths=sorted(f"body/{index}" for index, anchor in headings.items()
                                     if anchor in feature_anchors))


def foundry_evidence(system):
    citations = []
    for source in system.get("sources") or []:
        if not isinstance(source, dict):
            continue
        product = source.get("id")
        product = product if isinstance(product, str) else None
        citation = dict(product=product, publication=BOOKS.get(product),
                        page=str(source.get("pages") or ""))
        citation.update({key: source[key] for key in ("printing", "edition") if key in source})
        citations.append(citation)
    return dict(citations=citations, ability_type=system.get("abilityType"),
                classes=(system.get("associations") or {}).get("classes") or [],
                subtype=system.get("subType"))


def read_evidence(archive_path, wanted):
    import yaml

    result = {}
    loader = getattr(yaml, "CSafeLoader", yaml.SafeLoader)
    with tarfile.open(archive_path, "r|*") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            if not member.isfile() or len(parts) != 4 or parts[1] != "packs":
                continue
            pack = "pf1." + parts[2]
            if pack not in TYPES or not parts[-1].endswith(".yaml"):
                continue
            record = f"{pack}.{parts[-1].removesuffix('.yaml').rsplit('.', 1)[-1]}"
            if record not in wanted:
                continue
            document = yaml.load(archive.extractfile(member), Loader=loader)
            if document["_key"] != "!items!" + record.rsplit(".", 1)[-1]:
                raise ValueError(f"Foundry file and record ID differ: {record}")
            result[record] = foundry_evidence(document.get("system") or {})
    return result


def english_printings(archive_path):
    with tarfile.open(archive_path, "r|*") as archive:
        for member in archive:
            if len(PurePosixPath(member.name).parts) == 2 and member.name.endswith("/publications.toml"):
                publications = tomllib.loads(archive.extractfile(member).read().decode())
                return {book["id"]: book["printing"] for book in publications["publication"]
                        if book.get("printing") is not None}
    raise ValueError("corpus archive lacks publication metadata")


def literal_title(title):
    # Keep word order, punctuation, hyphens and every rank or qualifier.
    return " ".join(unicodedata.normalize("NFC", title).replace("’", "'").lower().split())


def spell_title(title):
    """Recognize the PF1 index convention for a single spell variant qualifier."""
    title = literal_title(title)
    qualifiers = "communal|greater|lesser|major|mass|supreme|improved|giant"
    suffix = re.fullmatch(rf"([^,]+), ({qualifiers})", title)
    if suffix:
        return f"{suffix[2]} {suffix[1]}"
    return title


def shared_citations(english, foundry):
    def page_set(value):
        if re.fullmatch(r"[0-9]+(?:, ?[0-9]+)*", value or ""):
            return {page.strip() for page in value.split(",")}
        return set()

    return sorted({(en["publication"], page, de["product"])
                   for en in english for de in foundry if en["publication"] == de["publication"]
                   for page in page_set(en.get("page")) & page_set(de["page"])})


def printing_evidence(shared, citations, printings):
    """Evaluate English printing claims before accepting a provisional PF1 identity."""
    books = {book for book, _, _ in shared}
    if len(books) != 1:
        return {"status": "ambiguous_printing"}
    book = next(iter(books))
    english_printing = printings.get(book)
    products = {product for _, _, product in shared}
    foundry = [citation for citation in citations if citation["product"] in products]
    if any(citation.get("edition") is not None and str(citation["edition"]) not in ("PF1", "1") for citation in foundry):
        return {"status": "edition_differs"}
    claims = {str(citation["printing"]) for citation in foundry if citation.get("printing") is not None}
    if len(claims) > 1 or any(not re.fullmatch(r"[1-9][0-9]*", claim) for claim in claims):
        return {"status": "ambiguous_printing"}
    foundry_printing = int(next(iter(claims))) if claims else None
    if english_printing is not None and foundry_printing is not None and english_printing != foundry_printing:
        status = "printing_differs"
    elif english_printing is not None and english_printing == foundry_printing:
        status = "english_printing_agrees"
    else:
        status = "english_printing_unconfirmed"
    return dict(status=status, publication=book, english_printing=english_printing,
                foundry_printing=foundry_printing, german_printing=None)


def class_option_matches(row, entry, source, foundry):
    qualifier = re.search(r" \((ex|su|sp)\)$", literal_title(row["title"]))
    heading = literal_title(row["title"])
    classes = {literal_title(c) for c in foundry.get("classes", []) if isinstance(c, str)}
    if qualifier:
        if qualifier[1] != foundry.get("ability_type"):
            return False
        heading = heading[:qualifier.start()]
    if heading != literal_title(source["title"]) or foundry.get("subtype") != "classFeat":
        return False
    option = entry.get("option")
    if option is not None:
        group = OPTION_CLASSES.get(option.get("group"))
        ability = option.get("ability_type")
        return (row["path"] == "entry" and group in classes
                and (not ability or ability.lower() == foundry.get("ability_type")))
    return row["path"] in entry["feature_paths"] and literal_title(entry["title"]) in classes


def source_address(row):
    return tuple(row[key] for key in ("source_path", "key", "path"))


def english_address(row):
    return row["english_id"], row["path"]


def reconciliation(english, sources, evidence, foundry_evidence, printings):
    """Account for the baseline gaps and keep all competing leads in the ledger."""
    source_index = {source_address(row): row for row in sources}
    english_index = {english_address(row): row for row in english}
    by_title = defaultdict(list)
    for src in sources:
        if not src["path"]:
            by_title[literal_title(src["title"])].append(src)

    rows = []
    strong_by_english, strong_by_source = defaultdict(list), defaultdict(list)
    for row in english:
        if row["kind"] not in KINDS or row["status"] == "excluded":
            continue
        identity = english_address(row)
        entry = evidence[row["english_id"]]
        leads = {source_address(lead): lead["method"] for lead in row["candidates"] + row["leads"]}
        for src in by_title[literal_title(row["title"])]:
            leads.setdefault(source_address(src), "literal" if src["kind"] == row["kind"] else "cross_kind")
        variants = [
            dict(english_id=target, status=english_index[target, "entry"]["status"])
            for target in entry["variants"] if (target, "entry") in english_index
        ]
        worksheet = dict(english_id=identity[0], path=identity[1], anchor=row["anchor"],
                         english_sha256=row["english_sha256"], kind=row["kind"],
                         baseline_status=row["status"], citations=entry["citations"],
                         variants=variants, leads=[], foundry_elsewhere=row.get("foundry_elsewhere", []))
        rows.append(worksheet)
        title_key = spell_title if row["kind"] == "spell" else literal_title
        for address, method in sorted(leads.items()):
            src = source_index[address]
            record = src["records"][0] if len(src["records"]) == 1 else None
            foundry = foundry_evidence.get(record, {})
            citations = foundry.get("citations", [])
            shared = shared_citations(entry["citations"], citations)
            lead = dict(source_path=address[0], key=address[1], path=address[2],
                        translation_sha256=src["translation_sha256"], unit_sha256=src["unit_sha256"],
                        records=src["records"], excluded_records=src.get("excluded_records", []),
                        kind=src["kind"], method=method, foundry_citations=citations, shared_citations=[list(cite) for cite in shared])
            worksheet["leads"].append(lead)
            if src["kind"] != row["kind"] or src["edition"] != "PF1" or row["edition"] != "PF1":
                lead["disposition"] = "kind_or_edition_differs"
            elif len(src["records"]) != 1 or src.get("excluded_records"):
                lead["disposition"] = "base_identity_not_unique"
            elif (src.get("exclusion") or not src["has_translation"] or "name" in src.get("missing", [])
                  or src.get("reviewed") or row.get("reviewed")):
                lead["disposition"] = "source_unavailable"
            elif row["kind"] == "class_option" and not class_option_matches(row, entry, src, foundry):
                lead["disposition"] = "class_or_feature_differs"
            elif row["kind"] != "class_option" and title_key(src["title"]) != title_key(row["title"]):
                lead["disposition"] = "title_requires_review"
            elif row["kind"] == "spell" and not entry["citations"] and variants:
                lead["disposition"] = "unit_scope_requires_review"
            elif row["english_id"].endswith(("/teitr", "/mythic")):
                lead["disposition"] = "variant_requires_review"
            elif not shared:
                lead["disposition"] = "no_shared_single_page"
            else:
                printing = printing_evidence(shared, citations, printings)
                lead["printing_evidence"] = printing
                if printing["status"] in {"english_printing_agrees", "english_printing_unconfirmed"}:
                    lead["disposition"] = "shared_printed_page"
                    strong_by_english[identity].append((address, lead))
                    strong_by_source[address].append(identity)
                else:
                    lead["disposition"] = printing["status"]

    counts = defaultdict(Counter)
    for row in rows:
        identity = english_address(row)
        qualified = strong_by_english[identity]
        if row["baseline_status"] in {"provisional", "reviewed"}:
            row["disposition"] = "baseline_mapping"
        elif len(qualified) == 1:
            address, lead = qualified[0]
            src = source_index[address]
            if len(strong_by_source[address]) == 1 and src["status"] not in {"provisional", "reviewed"}:
                row.update(disposition="source_backed_identity", mapping=lead)
            else:
                row["disposition"] = "conflict"
        elif qualified or row["baseline_status"] == "conflict":
            row["disposition"] = "conflict"
        elif row["kind"] == "spell" and row["variants"] and not row["citations"]:
            row["disposition"] = "grouped_variant"
        elif row["leads"] or row["foundry_elsewhere"]:
            row["disposition"] = "unresolved_leads"
        else:
            row["disposition"] = "no_lead"
        counts[row["kind"]][row["disposition"]] += 1
    return dict(rows=rows, by_kind={kind: dict(totals) for kind, totals in sorted(counts.items())})
