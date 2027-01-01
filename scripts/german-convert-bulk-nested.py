#!/usr/bin/env python3
"""Convert local German staging and mapping evidence into provisional overlays."""

import argparse
from collections import Counter, defaultdict
from functools import cache
import json
from itertools import chain
from pathlib import Path
import re
import runpy
import subprocess
import tempfile
import tomllib
from types import SimpleNamespace

HERE = Path(__file__).parent
PILOT = runpy.run_path(str(HERE / "convert-foundry-german-nested.py"))
STAGE = runpy.run_path(str(HERE / "german-stage-nested.py"))
MAPPING = runpy.run_path(str(HERE / "german-mapping-nested.py"))
HTML = PILOT["HTML"]
INVENTORY = PILOT["INVENTORY"]
Unsupported = PILOT["Unsupported"]
sha = INVENTORY["sha"]
value_sha = INVENTORY["value_sha"]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def source_identity(row):
    return row["source_path"], row["key"], row["path"]


def source_locator(identity):
    source, key, path = identity
    return source + "#" + STAGE["pointer"]("/entries", key) + path


def unit_value(value, pointer):
    if not pointer:
        return value
    require(pointer.startswith("/"), "invalid source pointer")
    for token in pointer[1:].split("/"):
        require(not re.search(r"~(?![01])", token), "invalid source pointer escape")
        key = token.replace("~1", "/").replace("~0", "~")
        if isinstance(value, list):
            require(re.fullmatch(r"0|[1-9][0-9]*", key), "invalid source array index")
            value = value[int(key)]
        else:
            value = value[key]
    return value


def read_staging(directory, archive):
    manifest, rows, coverage = STAGE["stage"](
        archive.read_bytes(), STAGE["REVISION"], STAGE["ARCHIVE_SHA256"], 26, 10436)
    canonical = STAGE["canonical"]
    for name, expected in (("manifest.json", manifest), ("coverage.json", coverage)):
        require((directory / name).read_bytes() == canonical(expected) + b"\n",
                "staging differs from pinned source")
    with (directory / "records.jsonl").open("rb") as stream:
        for row in rows:
            require(stream.readline() == canonical(row) + b"\n",
                    "staged record differs from pinned source")
        require(not stream.read(1), "staging contains extra records")
    return manifest, {(row["source_path"], row["key"]): row for row in rows}


def typed_source_units(staging, records):
    german = defaultdict(dict)
    for (_, key), row in staging.items():
        german[row["pack"]][key] = row["value"]
    units = chain(MAPPING["pilot_units"](records, german),
                  MAPPING["coverage"]["source_units"](records, german))
    return {(unit["pack"], unit["key"], STAGE["pointer"]("/pages", unit["page"]) if "page" in unit else ""):
            unit for unit in units}


def typed_english_units(entry):
    if entry["kind"] in MAPPING["KINDS"]:
        return {"entry": {"kind": entry["kind"], "title": entry["title"]}}
    return {unit["path"]: unit for unit in MAPPING["coverage"]["english_units"]([entry])}


def candidates(mapping, staging, contexts, records):
    seen = set()
    targets = set()
    eligible = []
    source_units = typed_source_units(staging, records)
    english = {}
    for row in mapping["english"]:
        address = row["english_id"], row["path"]
        require(address not in english, "duplicate English mapping")
        english[address] = row
    for row in mapping["sources"]:
        identity = source_identity(row)
        require(identity not in seen, "duplicate source mapping")
        seen.add(identity)
        if row["status"] != "provisional":
            continue
        require(row["edition"] == mapping["edition"] == "PF1"
                and len(row["candidates"]) == len(row["records"]) == 1,
                "provisional mapping requires one PF1 candidate and source record")
        staged = staging[identity[:2]]
        value = unit_value(staged["value"], identity[2])
        target = row["candidates"][0]
        english_id, anchor = target["english_id"], target["anchor"]
        context = contexts[english_id]
        headings = dict(context["headings"])
        base_record, page = foundry_unit(row["records"][0], records)
        title = records[base_record]["pages"][page] if page else row["key"]
        expected_pointer = STAGE["pointer"]("/pages", title) if page else ""
        entry = context["entry"]
        if anchor is None:
            expected_path = "entry"
            expected_title = entry["title"]
        else:
            index = headings.get(anchor)
            require(index is not None and entry["body"][index]["t"] == "heading",
                    "candidate does not address a top-level English heading")
            expected_path = f"body/{index}"
            expected_title = MAPPING["coverage"]["text"](entry["body"][index]["content"])
        source_unit = source_units[row["pack"], row["key"], expected_pointer]
        english_unit = typed_english_units(entry).get(expected_path)
        require(english_unit and row["kind"] == source_unit["kind"] == english_unit["kind"]
                and row["records"] == source_unit["records"] and "exclusion" not in source_unit,
                "provisional mapping differs from typed source or English comparison kind")
        reciprocal = english[english_id, expected_path]
        reverse = MAPPING["source_locator"](row) | {"method": "exact", "records": row["records"]}
        require(staged["pack"] == records[base_record]["pack"] == row["pack"]
                and records[base_record]["title"] == row["key"]
                and identity[2] == expected_pointer
                and title == expected_title == row["title"] == reciprocal["title"]
                and title == source_unit["title"] == english_unit["title"]
                and row["kind"] == reciprocal["kind"]
                and target["method"] == "exact"
                and target["path"] == expected_path
                and reciprocal["anchor"] == anchor
                and reciprocal["edition"] == row["edition"]
                and reciprocal["english_sha256"] == target["english_sha256"]
                and reciprocal["status"] == "provisional"
                and reciprocal["candidates"] == [reverse]
                and row["translation_sha256"] == staged["translation_sha256"]
                and row["unit_sha256"] == value_sha(value)
                and english_id.startswith("ref/")
                and target["english_sha256"] == context["english_sha256"],
                "provisional mapping provenance or target differs from inputs")
        destination = english_id, anchor
        require(destination not in targets, "conflicting provisional overlays")
        targets.add(destination)
        eligible.append((row, identity, target, value))
    require({(target["english_id"], target["path"]) for _, _, target, _ in eligible}
            == {address for address, row in english.items() if row["status"] == "provisional"},
            "missing reciprocal provisional edge")
    require({identity[:2] for identity in seen if not identity[2]} >= staging.keys(),
            "mapping does not account for every staged record")
    return sorted(eligible, key=lambda unit: unit[1])


def foundry_unit(record, records):
    if record in records:
        return record, None
    parent, _, page = record.rpartition(".")
    require(page in records.get(parent, {}).get("pages", {}), "unknown Foundry page")
    return parent, page


def link_resolver(eligible, records, contexts):
    destinations = defaultdict(set)
    for row, _, target, _ in eligible:
        destinations[row["records"][0]].add((target["english_id"], target["anchor"]))

    @cache
    def address_target(form, address):
        record, anchor = HTML["reference_record"](form, address, records)
        if record is None:
            base, separator, fragment = address.partition("#")
            match = re.fullmatch(
                r"Compendium\.([^.]+\.[^.]+)\.(?:JournalEntry\.)?([^.]+)\.JournalEntryPage\.([^.]+)", base)
            if match and (not separator or fragment):
                pack, journal, page = match.groups()
                parent = pack + "." + journal
                if page in records.get(parent, {}).get("pages", {}):
                    record = parent + "." + page
                    anchor = fragment if separator else None
        return record, anchor

    def resolve(form, address, label, at):
        record, anchor = address_target(form, address)
        if record is None:
            raise Unsupported(f"{at}: unknown Foundry address {address}")
        choices = destinations.get(record, set())
        if not choices:
            raise Unsupported(f"{at}: Foundry target has no verified mapping {address}")
        if len(choices) > 1:
            raise Unsupported(f"{at}: Foundry target has ambiguous mappings {address}")
        english_id, section = next(iter(choices))
        if anchor is not None and (section is not None or anchor not in dict(contexts[english_id]["headings"])):
            raise Unsupported(f"{at}: unverified link anchor {address}")
        if label is None:
            parent, page = foundry_unit(record, records)
            label = records[parent]["pages"][page] if page else records[parent]["title"]
        result = {"type": "link", "target": english_id, "label": HTML["link_label"](label, at)}
        if anchor is not None or section is not None:
            result["anchor"] = anchor if anchor is not None else section
        return result

    return resolve


def replaceable(block):
    kind = block["t"]
    if kind == "list":
        return all(replaceable(child) for item in block["items"] for child in item)
    return kind in {"paragraph", "table"}


def compare_span(english, localized):
    first = next((index for index, block in enumerate(english) if block["t"] != "stat_block"),
                 len(english))
    english = english[first:]
    if not english or not all(map(replaceable, english)):
        raise Unsupported("English span has no replaceable prose or contains protected blocks")
    if not localized or any(block["type"] == "section" for block in localized):
        raise Unsupported("missing prose or unverified nested headings")
    source = PILOT["body_text"](english, True)
    translation = PILOT["body_text"](localized)
    if (PILOT["number_tokens"](source) != PILOT["number_tokens"](translation)
            or PILOT["structure"](english, True) != PILOT["structure"](localized)
            or PILOT["paragraph_count"](english, "t") > PILOT["paragraph_count"](localized, "type")
            or Counter(PILOT["links"](english)) - Counter(PILOT["links"](localized))):
        raise Unsupported("English numbers, structure, prose units or links differ")
    if PILOT["normalized"](source) == PILOT["normalized"](translation):
        raise Unsupported("prose unchanged from English")


def generic_overlay(value, context, anchor, page, resolve):
    content, issues = {}, []
    name = value.get("name")
    heading_index = dict(context["headings"]).get(anchor)
    if heading_index is not None and any(PILOT["links"](context["entry"]["body"][heading_index])):
        issues.append({"field": "name", "reason": "English heading contains links"})
    elif isinstance(name, str) and name.strip() and not re.search(r"[<>]|@\w+\[|[\x00-\x1f]", name):
        content["title"] = name.strip()
    else:
        issues.append({"field": "name", "reason": "missing or unsupported title"})
    field = "text" if page else "description"
    try:
        prose = value.get(field)
        if not isinstance(prose, str) or not prose.strip():
            raise Unsupported("missing prose")
        body = HTML["parse"](prose, resolve)
        if not page:
            overlay = PILOT["body_overlays"](body, context)
            english = PILOT["spans"](context)
            for key, section in [(None, overlay), *overlay.get("sections", {}).items()]:
                if "body" in section:
                    compare_span(english[key][1], section["body"])
            content.update(overlay)
        else:
            span = PILOT["spans"](context).get(anchor)
            if span is None:
                raise Unsupported("source page targets a nested heading with title-only support")
            compare_span(span[1], body)
            content["body"] = body
    except Unsupported as error:
        issues.append({"field": field, "reason": str(error)})
    return content, issues


def compare_draft_sets(regenerated, supplied):
    paths = ["pack.toml", "conversion-report.json"]
    records = {path.name for path in (regenerated / "records").glob("*.translation")}
    require(records == {path.name for path in (supplied / "records").glob("*.translation")},
            "supplied draft inventory differs from trusted regeneration")
    for path in paths + ["records/" + name for name in sorted(records)]:
        require((regenerated / path).read_bytes() == (supplied / path).read_bytes(),
                "supplied draft metadata, report or typed content differs from trusted regeneration")


def regenerate_drafts(args, inputs, eligible, resolve):
    targets = sorted({target["english_id"] for row, _, target, _ in eligible
                      if row["kind"] in ("spell", "feat")})
    if not targets:
        return {}
    with tempfile.TemporaryDirectory(prefix="cast-iron-german-drafts-", dir="/tmp") as directory:
        workspace = Path(directory)
        target_file = workspace / "targets.txt"
        target_file.write_text("\n".join(targets) + "\n", encoding="utf-8")
        options = SimpleNamespace(
            pin=args.pin, corpus=args.corpus, base=args.base, german=args.german,
            german_revision=inputs["german_revision"], base_revision=inputs["base_revision"],
            context=args.context, targets=target_file, output=workspace / "editable", overrides=None)
        if args.drafts:
            standalone = SimpleNamespace(**(vars(options) | {"output": workspace / "standalone"}))
            PILOT["convert"](standalone)
            compare_draft_sets(standalone.output, args.drafts)
        PILOT["convert"](options, resolve=resolve)
        return read_drafts(options.output, inputs)


def read_drafts(directory, inputs):
    report = STAGE["decode"]((directory / "conversion-report.json").read_bytes())
    require(report["base"] == inputs["library"] and report["base_revision"] == inputs["base_revision"]
            and report["german_revision"] == inputs["german_revision"]
            and report["snapshots"] == {"corpus": inputs["corpus_archive_sha256"],
                                        "base": inputs["base_sha256"], "german": inputs["german_sha256"]},
            "draft set uses different inputs")
    drafts = {}
    for path in sorted((directory / "records").glob("*.translation")):
        prefix, metadata, body = path.read_text(encoding="utf-8").split("+++\n", 2)
        require(not prefix, "invalid draft framing")
        metadata = tomllib.loads(metadata)
        target = metadata["target"]
        require(target not in drafts and metadata["review"] == "draft"
                and metadata["source_revision"] == inputs["german_revision"], "invalid draft metadata")
        drafts[target] = metadata, STAGE["decode"](body.encode()), report["records"][target]
    require(len(drafts) == report["draft_records"], "draft count differs from report")
    return drafts


def verified_context(args, inputs):
    base = inputs["library"]
    manifest_raw = (args.library / "manifest.json").read_bytes()
    manifest = STAGE["decode"](manifest_raw)
    require(base == {"manifest_sha256": sha(manifest_raw),
                     "content_version": manifest["content_version"],
                     "schema_version": manifest["schema_version"]}, "English manifest differs from mapping")
    command = [str(args.xtask.resolve())] if args.xtask else ["heavy", "cargo", "xtask"]
    with (tempfile.TemporaryFile(mode="w+", encoding="utf-8") as canonical,
          args.context.open(encoding="utf-8") as supplied):
        subprocess.run([*command, "language-pack", "conversion-context", str(args.library)],
                       stdout=canonical, check=True)
        canonical.seek(0)
        expected_header = {"base": base, "corpus_tag": inputs["corpus"]["tag"]}
        return {row["entry"]["id"]: row for row in
                MAPPING["verified_context"](supplied, canonical, expected_header)}


def verified_additions(args, mapping, stage_manifest, staging, contexts, records):
    if "reconciliation" not in mapping:
        return []
    inputs = mapping["inputs"]
    corpus, _ = INVENTORY["read_corpus"](args.corpus, inputs["corpus"])
    german = defaultdict(dict)
    for (_, key), row in staging.items():
        german[row["pack"]][key] = row["value"]
    evidence = {}
    english = MAPPING["english_units"](contexts.values(), corpus, evidence)
    sources = MAPPING["source_rows"](records, german, staging, stage_manifest["files"])
    MAPPING["classify"](english, sources, {}, corpus, german, records)
    require(mapping["english"] == english and mapping["sources"] == sources,
            "reconciled mapping differs from regenerated baseline")
    verified = MAPPING["reconcile"](english, sources, evidence, args.base, args.corpus)
    require(mapping["reconciliation"] == verified, "reconciled mapping differs from source evidence")
    return [row for row in verified["rows"] if row["disposition"] == "source_backed_identity"]


def add_verified_titles(additions, overlays, details, origins, contexts, staging):
    for row in additions:
        english_id, anchor = row["english_id"], row["anchor"]
        context = contexts[english_id]
        lead = row["mapping"]
        identity = source_identity(lead)
        locator = source_locator(identity)
        value = unit_value(staging[identity[:2]]["value"], identity[2])
        name = value.get("name")
        entry = context["entry"]
        heading = entry["body"][dict(context["headings"])[anchor]] if anchor is not None else None
        english_title = entry["title"] if heading is None else MAPPING["coverage"]["text"](heading["content"])
        title_key = MAPPING["RECONCILE"]["spell_title" if row["kind"] == "spell" else "literal_title"]
        issues = []
        content = {}
        if heading is not None and any(PILOT["links"](heading)):
            issues.append({"field": "name", "reason": "English heading contains links"})
        elif not isinstance(name, str) or not name.strip() or re.search(r"[<>]|@\w+\[|[\x00-\x1f]", name):
            issues.append({"field": "name", "reason": "missing or unsupported title"})
        elif title_key(english_title) == title_key(name):
            issues.append({"field": "name", "reason": "title unchanged from canonical English"})
        elif title_key(lead["key"]) == title_key(name):
            issues.append({"field": "name", "reason": "title unchanged from the Foundry base"})
        else:
            content["title"] = name.strip()
        if content:
            overlay = overlays.setdefault(english_id, {})
            if anchor is None:
                require("title" not in overlay, "duplicate entry title")
                overlay.update(content)
                origins[english_id]["title"] = locator
            else:
                sections = overlay.setdefault("sections", {})
                require(anchor not in sections, "duplicate section overlay")
                sections[anchor] = content
                origins[english_id]["sections/" + anchor] = locator
        details.append({"source_locator": locator, "target": english_id, "anchor": anchor,
                        "kind": row["kind"], "fields": sorted(content), "issues": issues,
                        "unit_sha256": lead["unit_sha256"], "foundry_record": lead["records"][0],
                        "translation_sha256": lead["translation_sha256"],
                        "source_fields": field_statuses(value, content, False, row["kind"]),
                        "references": [], "shared_citations": lead["shared_citations"],
                        "printing_evidence": lead["printing_evidence"]})


def field_statuses(value, content, page, kind):
    used = set()
    if "title" in content:
        used.add("/name")
    if "body" in content or "sections" in content or (kind == "feat" and "display" in content):
        used.add("/text" if page else "/description")
    if kind == "spell":
        for field, display in PILOT["SPELL_NUMERIC_FIELDS"].items():
            if display in content.get("display", {}):
                used.add("/actions/0/" + field)
    return [{"path": path, "status": "overlay_source" if path in used else "english_fallback"}
            for path, node in MAPPING["nested_nodes"](value, "")
            if path and (not isinstance(node, (dict, list)) or not node)]


def description_rejections(units):
    """Count each reason once per withheld spell or feat description."""
    totals = defaultdict(Counter)
    for unit in units:
        kind = unit["kind"]
        if kind not in {"spell", "feat"}:
            continue
        reasons = set()
        for issue in unit["issues"]:
            if not issue.get("withhold_body"):
                continue
            field, reason = issue["field"], issue["reason"]
            if field == "system.learnedAt.class":
                category = "spell_class_levels"
            elif "numeric discrepancy" in reason:
                category = "numeric_discrepancy"
            elif field.startswith("description."):
                category = "feat_field_equivalence"
            elif "unknown Foundry address" in reason:
                category = "unknown_link_address"
            elif "no verified mapping" in reason:
                category = "unmapped_link_target"
            elif "ambiguous mappings" in reason:
                category = "ambiguous_link_target"
            elif "link anchor" in reason:
                category = "unverified_link_anchor"
            elif reason.startswith("English links omitted"):
                category = "missing_english_links"
            elif reason.startswith(("description matches", "untranslated prose")):
                category = "untranslated_prose"
            elif reason in {"missing description", "empty description", "missing pinned Foundry base description"}:
                category = "missing_description"
            elif field == "description":
                # HTML parser errors carry a line and column. Body comparison
                # errors refer to canonical spans, headings or blocks.
                category = "unsupported_source_markup" if re.match(r"^\d+:\d+: ", reason) else "body_structure"
            else:
                category = "source_fields"
            reasons.add(category)
        totals[kind].update(reasons)
    return totals


def convert(args):
    staged_manifest, staging = read_staging(args.staging, args.german)
    mapping_bytes = args.mapping.read_bytes()
    mapping = STAGE["decode"](mapping_bytes)
    inputs = mapping["inputs"]
    require(mapping["schema_version"] == 1 and inputs["overrides_sha256"] is None
            and inputs["corpus"] == tomllib.loads(args.pin.read_text())
            and sha(args.corpus.read_bytes()) == inputs["corpus_archive_sha256"]
            and inputs["base_sha256"] == MAPPING["BASE_SHA"] == sha(args.base.read_bytes())
            and staged_manifest["archive_sha256"] == inputs["german_sha256"]
            and staged_manifest["revision"] == inputs["german_revision"],
            "mapping pins differ from converter inputs")
    contexts = verified_context(args, inputs)
    records = INVENTORY["read_base"](args.base, include_pages=True)
    eligible = candidates(mapping, staging, contexts, records)
    resolve = link_resolver(eligible, records, contexts)
    drafts = regenerate_drafts(args, inputs, eligible, resolve)
    overlays, details, origins = {}, [], defaultdict(dict)
    used_drafts = set()
    for row, identity, target, value in eligible:
        english_id, anchor = target["english_id"], target["anchor"]
        locator = source_locator(identity)
        context = contexts[english_id]
        if row["kind"] in ("spell", "feat"):
            metadata, content, report = drafts[english_id]
            require(not identity[2] and metadata["source_locator"] == locator
                    and metadata["english_sha256"] == target["english_sha256"]
                    and report["translation_sha256"] == row["translation_sha256"]
                    and report["foundry_record"] == row["records"][0],
                    "draft source or digest differs from eligible mapping")
            used_drafts.add(english_id)
            issues = report["issues"]
            references = report["references"]
        else:
            content, issues = generic_overlay(value, context, anchor, bool(identity[2]), resolve)
            references = []
            for field, node in MAPPING["nested_nodes"](value, ""):
                if not isinstance(node, str):
                    continue
                for match in HTML["REFERENCE"].finditer(node):
                    form, address, label = match.groups()
                    reference = {"path": field, "form": form, "target": address}
                    try:
                        link = resolve(form, address, label, field)
                        reference.update(status="mapped", english_id=link["target"])
                    except Unsupported as error:
                        reference.update(status="unresolved", reason=str(error))
                    references.append(reference)
        details.append({"source_locator": locator, "target": english_id, "anchor": anchor,
                        "kind": row["kind"], "fields": sorted(content), "issues": issues,
                        "unit_sha256": row["unit_sha256"], "foundry_record": row["records"][0],
                        "translation_sha256": row["translation_sha256"],
                        "source_fields": field_statuses(value, content, bool(identity[2]), row["kind"]),
                        "references": references})
        if not content:
            continue
        overlay = overlays.setdefault(english_id, {})
        if anchor is None:
            require(not (content.keys() - {"sections"}) & overlay.keys(), "duplicate entry overlay")
            overlay.update({key: val for key, val in content.items() if key != "sections"})
            sections = content.get("sections", {})
        else:
            sections = {anchor: content}
        if sections:
            merged = overlay.setdefault("sections", {})
            require(not sections.keys() & merged.keys(), "duplicate section overlay")
            merged.update(sections)
        if anchor is None:
            for field in content.keys() - {"sections"}:
                origins[english_id][field] = locator
        for key in sections:
            origins[english_id]["sections/" + key] = locator

    require(used_drafts == drafts.keys(), "draft set has records outside eligible spell and feat mappings")
    additions = verified_additions(args, mapping, staged_manifest, staging, contexts, records)
    add_verified_titles(additions, overlays, details, origins, contexts, staging)
    with tempfile.TemporaryDirectory(prefix="cast-iron-german-convert-", dir="/tmp", delete=False) as directory:
        output = Path(directory)
        editable = output / "editable"
        (editable / "records").mkdir(parents=True)
        toml_lines = PILOT["toml_lines"]
        header = {"format_version": 1, "locale": "de", "revision": staged_manifest["revision"]}
        notice = {"foundry": "Foundry PF1 German module, local research, rights pending determination."}
        (editable / "pack.toml").write_text(
            toml_lines(header) + "\n[notices]\n" + toml_lines(notice), encoding="utf-8")
        for english_id, content in sorted(overlays.items()):
            metadata = {"target": english_id, "source_locator": " | ".join(sorted(set(origins[english_id].values()))),
                        "source_revision": staged_manifest["revision"],
                        "edition": "PF1; Foundry " + inputs["base_revision"],
                        "rights_basis": "pending source review", "notice": "foundry", "review": "provisional",
                        "english_sha256": contexts[english_id]["english_sha256"]}
            filename = sha(english_id.encode()) + ".translation"
            (editable / "records" / filename).write_text(
                "+++\n" + toml_lines(metadata) + "+++\n" + PILOT["dump"](content), encoding="utf-8")
        (output / "reconciliation.json").write_text(PILOT["dump"]({
            "schema_version": 1, "inputs": inputs, "mapping_sha256": sha(mapping_bytes),
            "mapping_statuses": dict(Counter(row["status"] for row in mapping["sources"])),
            "translated_units": dict(Counter(row["kind"] for row in details if row["fields"])),
            "record_count": len(overlays), "units": details, "origins": origins,
            "description_rejections": description_rejections(details),
        }), encoding="utf-8")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("staging", "mapping", "context", "base", "german", "corpus", "library"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--pin", type=Path, default=Path("sources/corpus.toml"))
    parser.add_argument("--drafts", type=Path, help="verify a standalone draft set with trusted regeneration")
    parser.add_argument("--xtask", type=Path, help="trusted Cast Iron xtask executable")
    args = parser.parse_args()
    try:
        print(convert(args))
    except (KeyError, IndexError, TypeError, OSError, ValueError, ImportError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"conversion failed: {error}\n")


if __name__ == "__main__":
    main()
