#!/usr/bin/env python3
"""Convert local German staging and mapping evidence into provisional overlays."""

import argparse
from collections import Counter, defaultdict
from functools import cache
import json
from pathlib import Path
import re
import runpy
import tempfile
import tomllib

HERE = Path(__file__).parent
PILOT = runpy.run_path(str(HERE / "convert-foundry-german-nested.py"))
STAGE = runpy.run_path(str(HERE / "german-stage-nested.py"))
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


def candidates(mapping, staging, contexts, records):
    seen = set()
    targets = set()
    eligible = []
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
        require(staged["pack"] == records[base_record]["pack"] == row["pack"]
                and records[base_record]["title"] == row["key"]
                and bool(page) == bool(identity[2])
                and (not page or identity[2].startswith("/pages/"))
                and row["translation_sha256"] == staged["translation_sha256"]
                and row["unit_sha256"] == value_sha(value)
                and english_id.startswith("ref/")
                and target["english_sha256"] == context["english_sha256"]
                and ((anchor is None and target["path"] == "entry")
                     or (anchor in headings and target["path"].startswith("body/"))),
                "provisional mapping provenance or target differs from inputs")
        destination = english_id, anchor
        require(destination not in targets, "conflicting provisional overlays")
        targets.add(destination)
        eligible.append((row, identity, target, value))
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
            match = re.fullmatch(r"Compendium\.(.+?)\.(?:JournalEntry\.)?([^.]+)\.JournalEntryPage\.([^.]+)", base)
            if match and (not separator or fragment):
                record = ".".join(match.groups())
                anchor = fragment if separator else None
        return record, anchor

    def resolve(form, address, label, at):
        record, anchor = address_target(form, address)
        choices = destinations.get(record, set())
        if len(choices) != 1:
            raise Unsupported(f"{at}: unresolved Foundry link {address}")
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
    if isinstance(name, str) and name.strip() and not re.search(r"[<>]|@\w+\[|[\x00-\x1f]", name):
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


def convert(args):
    staged_manifest, staging = read_staging(args.staging, args.german)
    mapping_bytes = args.mapping.read_bytes()
    mapping = STAGE["decode"](mapping_bytes)
    inputs = mapping["inputs"]
    base, contexts = PILOT["read_context"](args.context, inputs["corpus"]["tag"])
    require(mapping["schema_version"] == 1 and base == inputs["library"]
            and sha(args.base.read_bytes()) == inputs["base_sha256"]
            and staged_manifest["archive_sha256"] == inputs["german_sha256"]
            and staged_manifest["revision"] == inputs["german_revision"],
            "mapping pins differ from converter inputs")
    records = INVENTORY["read_base"](args.base, include_pages=True)
    eligible = candidates(mapping, staging, contexts, records)
    resolve = link_resolver(eligible, records, contexts)
    drafts = read_drafts(args.drafts, inputs)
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
        else:
            content, issues = generic_overlay(value, context, anchor, bool(identity[2]), resolve)
        details.append({"source_locator": locator, "target": english_id, "anchor": anchor,
                        "kind": row["kind"], "fields": sorted(content), "issues": issues,
                        "unit_sha256": row["unit_sha256"], "foundry_record": row["records"][0],
                        "translation_sha256": row["translation_sha256"],
                        "fallback_source_fields": sorted(value.keys() - {"name", "text" if identity[2] else "description"})
                        if isinstance(value, dict) else []})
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
        }), encoding="utf-8")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("staging", "mapping", "context", "base", "german", "drafts"):
        parser.add_argument("--" + option, type=Path, required=True)
    args = parser.parse_args()
    try:
        print(convert(args))
    except (KeyError, IndexError, TypeError, OSError, ValueError) as error:
        parser.exit(1, f"conversion failed: {error}\n")


if __name__ == "__main__":
    main()
