#!/usr/bin/env python3
"""Reconcile the staged pf1e-de inventory with a verified English library offline."""

import argparse
from collections import Counter, defaultdict
from itertools import zip_longest
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import tomllib

coverage = runpy.run_path(str(Path(__file__).with_name("german-coverage-nested.py")))
inventory = coverage["inventory"]
sha = inventory["sha"]
KINDS = inventory["KINDS"]
EDITION = "PF1"
BASE_SHA = "2d5a15e86feee9abede786b418cf2c36999753e688626cde57c36df3aa4eaded"
GERMAN_SHA = "9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3"
RECONCILE = runpy.run_path(str(Path(__file__).with_name("german-reconcile-nested.py")))
NESTED_FIELDS = {"actions", "contextNotes", "pages", "results"}


def decode(raw):
    return json.loads(raw, object_pairs_hook=inventory["unique_object"])


staged_digest = inventory["value_sha"]


def read_stage(directory, files, german):
    manifest = decode((directory / "manifest.json").read_bytes())
    if (manifest["schema_version"], manifest["revision"], manifest["archive_sha256"]) != (1, "11.5.2", GERMAN_SHA):
        raise ValueError("unexpected staging schema or German source revision")
    expected = {path: (row["pack"], row["sha256"], row["entries"]) for path, row in files.items()}
    actual = {row["source_path"]: (row["pack"], row["sha256"], row["entry_count"])
              for row in manifest["files"]}
    if actual != expected or len(actual) != len(manifest["files"]):
        raise ValueError("staged file inventory differs from the German archive")
    rows = {}
    with (directory / "records.jsonl").open(encoding="utf-8") as stream:
        for line in stream:
            row = decode(line)
            path, key, pack = row["source_path"], row["key"], row["pack"]
            if ((path, key) in rows or expected[path][0] != pack
                    or row["translation_sha256"] != staged_digest(german[pack][key])
                    or row["translation_sha256"] != staged_digest(row["value"])):
                raise ValueError(f"staged record differs from the archive: {path} / {key}")
            rows[path, key] = row
    if len(rows) != sum(count for _, _, count in expected.values()):
        raise ValueError("staged record inventory is incomplete")
    return manifest, rows


def verified_context(supplied, canonical, expected_header):
    header = next(canonical, "")
    if next(supplied, "") != header or decode(header or "null") != expected_header:
        raise ValueError("conversion context does not describe the supplied English library")
    for line, canonical_line in zip_longest(supplied, canonical):
        if line is None or canonical_line is None:
            raise ValueError("conversion context and canonical context have different entry counts")
        expected = decode(canonical_line)
        if line != canonical_line:
            raise ValueError(f"conversion context differs from canonical output: {expected['entry']['id']}")
        yield expected


def read_english(context, library, pin, corpus, xtask, evidence=None):
    manifest_raw = (library / "manifest.json").read_bytes()
    manifest = decode(manifest_raw)
    base = dict(manifest_sha256=sha(manifest_raw), content_version=manifest["content_version"],
                schema_version=manifest["schema_version"])
    command = [str(xtask.resolve())] if xtask else ["heavy", "cargo", "xtask"]
    with (tempfile.TemporaryFile(mode="w+", encoding="utf-8") as canonical,
          context.open(encoding="utf-8") as stream):
        subprocess.run([*command, "language-pack", "conversion-context", str(library)],
                       stdout=canonical, check=True)
        canonical.seek(0)
        rows = verified_context(stream, canonical, {"base": base, "corpus_tag": pin["tag"]})
        return base, english_units(rows, corpus, evidence)


def english_units(rows, corpus, evidence=None):
    english = []
    compiled_pilot = set()
    for row in rows:
        entry = row["entry"]
        identity = entry["id"]
        headings = {index: anchor for anchor, index in row["headings"] if index is not None}
        if evidence is not None and entry["kind"] in {*RECONCILE["KINDS"], "class"}:
            evidence[identity] = RECONCILE["english_evidence"](row, headings)
        if entry["kind"] in KINDS:
            original = corpus[identity]
            if (original["kind"], original["title"]) != (entry["kind"], entry["title"]):
                raise ValueError(f"corpus and compiled entry differ: {identity}")
            compiled_pilot.add(identity)
            units = [dict(english_id=identity, entry_kind=entry["kind"], kind=entry["kind"],
                          title=entry["title"], books=sorted(entry["source_ids"]), path="entry")]
        else:
            units = coverage["english_units"]([entry])
        for unit in units:
            path = unit["path"]
            anchor = headings.get(int(path.split("/")[1])) if path != "entry" else None
            english.append(dict(unit, edition=EDITION, anchor=anchor,
                                english_sha256=row["english_sha256"],
                                corpus_source_sha256=corpus.get(identity, {}).get("english_sha256")))
    if compiled_pilot != corpus.keys():
        raise ValueError("English inventories disagree on entry IDs")
    return sorted(english, key=lambda row: (row["english_id"], row["path"]))


def pointer_part(value):
    return str(value).replace("~", "~0").replace("/", "~1")


def nested_nodes(value, path):
    yield path, value
    if isinstance(value, dict):
        for key, child in sorted(value.items()):
            yield from nested_nodes(child, path + "/" + pointer_part(key))
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from nested_nodes(child, path + "/" + str(index))


def pilot_units(base, german):
    groups = defaultdict(list)
    for record in base.values():
        if record["pack"] in KINDS.values():
            groups[record["pack"], record["title"]].append(record)
    for kind, pack in KINDS.items():
        keys = {key for group, key in groups if group == pack} | german[pack].keys()
        for key in sorted(keys):
            records = groups[pack, key]
            eligible = sorted(r["record"] for r in records if r["category"] == "items" and r["type"] == kind)
            value = german[pack].get(key)
            data = value if isinstance(value, dict) else {}
            unit = dict(pack=pack, key=key, title=key, kind=kind, records=eligible,
                        excluded_records=sorted(set(r["record"] for r in records) - set(eligible)),
                        missing=[k for k in ("name", "description") if not inventory["meaningful"](data.get(k))])
            if not eligible:
                unit["exclusion"] = "wrong_type_or_folder" if records else "no_base_record"
            yield unit


def source_rows(base, german, staged, files):
    paths = {file["pack"]: file["source_path"] for file in files}
    rows = {}
    units = list(pilot_units(base, german)) + list(coverage["source_units"](base, german))
    for unit in units:
        pack, key = unit["pack"], unit["key"]
        source_path = paths.get(pack, f"translations/{pack}.json")
        translation = staged.get((source_path, key), {})
        value = translation.get("value")
        page = unit.get("page")
        path = "/pages/" + pointer_part(page) if page is not None else ""
        if page is not None:
            value = value.get("pages", {}).get(page) if isinstance(value, dict) else None
        translated = unit.get("has_translation", (source_path, key) in staged)
        identity = source_path, key, path
        row = dict(unit, source_path=source_path, path=path, edition=EDITION, has_translation=translated,
                   translation_sha256=translation.get("translation_sha256"),
                   unit_sha256=staged_digest(value) if translated else None,
                   issues=[issue for issue in translation.get("issues", [])
                           if not path or issue["path"] == path or issue["path"].startswith(path + "/")])
        if pack == "pf1.rules" and not path:
            row.setdefault("exclusion", "journal_container")
        if translated and not isinstance(value, dict):
            row.setdefault("exclusion", "unsupported_structure")
        if identity in rows:
            raise ValueError(f"duplicate source locator: {identity}")
        rows[identity] = row

    for (source_path, key), translation in sorted(staged.items()):
        parent = rows[source_path, key, ""]
        value = translation["value"]
        if not isinstance(value, dict):
            continue
        for field, contents in sorted(value.items()):
            if field not in NESTED_FIELDS and not isinstance(contents, (dict, list)):
                continue
            for path, node in nested_nodes(contents, "/" + pointer_part(field)):
                identity = source_path, key, path
                if identity in rows:
                    continue
                rows[identity] = dict(source_path=source_path, key=key, path=path, pack=parent["pack"],
                                      kind=parent["kind"], edition=EDITION, has_translation=True, records=[],
                                      translation_sha256=parent["translation_sha256"],
                                      unit_sha256=staged_digest(node), exclusion="parent_owned_or_unsupported",
                                      issues=[issue for issue in parent["issues"] if issue["path"] == path])
    return [rows[key] for key in sorted(rows)]


def english_locator(row):
    return {key: row[key] for key in ("english_id", "path", "anchor", "english_sha256")}


def source_locator(row):
    return {key: row[key] for key in ("source_path", "key", "path", "translation_sha256", "unit_sha256")}


def classify(english, sources, overrides, corpus, german, base):
    by_en_review, by_de_review, en_excluded, de_excluded = inventory["validate_overrides"](
        overrides, corpus, german, base)
    for row in overrides.get("mappings", []):
        if not row["english_id"].startswith("ref/") or base[row["record"]]["category"] != "items":
            raise ValueError(f"reviewed mapping lacks a permanent PF1 target: {row['english_id']}")
    elsewhere = defaultdict(list)
    for record in base.values():
        if record["category"] != "folders":
            elsewhere[record["title"]].append(record)
    index = inventory["title_index"]((row["kind"], row["title"], i)
                                     for i, row in enumerate(english) if row["kind"] in KINDS)
    broader = defaultdict(list)
    for i, row in enumerate(english):
        row.update(candidates=[], leads=[], reviewed=by_en_review.get(row["english_id"], []))
        if row["kind"] in KINDS:
            row["foundry_elsewhere"] = sorted(record["record"] for record in elsewhere[row["title"]]
                                              if record["pack"] != KINDS[row["kind"]])
        key = coverage["match_key"](row)
        if row["kind"] in coverage["KINDS"] and key[1]:
            broader[key].append(i)

    edges, reverse = defaultdict(list), defaultdict(list)
    for j, row in enumerate(sources):
        key = row["pack"], row["key"]
        row.update(candidates=[], leads=[], books=[], reviewed=by_de_review.get(key, []) if not row["path"] else [])
        if key in de_excluded:
            row["exclusion"] = "reviewed_exclusion"
            row["evidence"] = de_excluded[key]
        if "exclusion" in row:
            continue
        if row["kind"] in KINDS:
            matches = inventory["candidates"](index, row["kind"], row["title"])
        else:
            matches = {i: "exact" if english[i]["title"] == row["title"] else "normalized"
                       for i in broader.get(coverage["match_key"](row), [])}
        for i, method in sorted(matches.items()):
            target = english[i]
            if target["english_id"] in en_excluded or target["edition"] != row["edition"]:
                continue
            addressable = target["english_id"].startswith("ref/") and (
                target["path"] == "entry" or target["anchor"] is not None)
            available = not (target["reviewed"] or row["reviewed"])
            bucket = "candidates" if method == "exact" and addressable and available else "leads"
            target[bucket].append(dict(source_locator(row), method=method, records=row["records"]))
            row[bucket].append(dict(english_locator(target), method=method))
            row["books"].extend(target["books"])
            if bucket == "candidates":
                edges[i].append(j)
                reverse[j].append(i)
        row["books"] = sorted(set(row["books"]))

    english_by_id = {row["english_id"]: row for row in english if row["path"] == "entry"}
    for j, row in enumerate(sources):
        if row["reviewed"]:
            row["books"] = sorted({book for item in row["reviewed"]
                                   for book in english_by_id[item["english_id"]]["books"]})
            row["reviewed_targets"] = [english_locator(english_by_id[item["english_id"]])
                                       for item in row["reviewed"]]
            row["status"] = "reviewed"
        elif "exclusion" in row:
            row["status"] = "excluded"
        elif (len(row["records"]) > 1 or len(reverse[j]) > 1
              or any(len(edges[i]) > 1 for i in reverse[j])):
            row["status"] = "conflict"
        elif not row["has_translation"]:
            row["status"] = "missing_translation"
        elif row["candidates"]:
            row["status"] = "provisional"
        else:
            row["status"] = "unmatched"

    for i, row in enumerate(english):
        identity = row["english_id"]
        linked = [sources[j] for j in edges[i]]
        if row["reviewed"]:
            row["status"] = "reviewed"
        elif identity in en_excluded:
            row.update(status="excluded", exclusion="reviewed_exclusion", evidence=en_excluded[identity])
        elif (not identity.startswith("ref/") or row["kind"] not in {*KINDS, *coverage["KINDS"]}
              or not row["title"]
              or (row["path"] != "entry" and row["anchor"] is None)):
            row.update(status="excluded", exclusion="unsupported_or_unaddressable")
        elif any(source["status"] == "conflict" for source in linked):
            row["status"] = "conflict"
        elif linked:
            row["status"] = "missing_translation" if not linked[0]["has_translation"] else "provisional"
        else:
            row["status"] = "unmatched"
    return english, sources


def summarize(english, sources):
    totals = defaultdict(Counter)
    research = []
    for side, rows in (("english", english), ("source", sources)):
        for row in rows:
            kind = row["kind"] or "(unknown)"
            books = row["books"] or ["(unknown)"]
            for book in ["(all)", *books]:
                totals[side, kind, book][row["status"]] += 1
            if side == "english" and row["status"] in {"unmatched", "missing_translation", "conflict"}:
                foundry = row["candidates"] or row["leads"] or row.get("foundry_elsewhere")
                priority = "review_foundry_first" if foundry else "research_german_prd"
                research.append(dict(english_locator(row), kind=kind, books=books, priority=priority))
    counts = [dict(side=side, kind=kind, book=book, statuses=dict(counts))
              for (side, kind, book), counts in sorted(totals.items())]
    return counts, research


def reconcile(english, sources, evidence, base_archive, corpus_archive):
    wanted = {record for row in sources if row["kind"] in RECONCILE["KINDS"] for record in row["records"]}
    foundry = RECONCILE["read_evidence"](base_archive, wanted)
    printings = RECONCILE["english_printings"](corpus_archive)
    report = RECONCILE["reconciliation"](english, sources, evidence, foundry, printings)
    report["english_printings"] = printings
    report["german_printing"] = None
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("corpus", "library", "context", "base", "german", "stage", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--pin", type=Path, default=Path("sources/corpus.toml"))
    parser.add_argument("--overrides", type=Path)
    parser.add_argument("--reconcile", action="store_true", help="include local citation evidence (requires PyYAML)")
    parser.add_argument("--xtask", type=Path, help="path to a trusted Cast Iron xtask executable")
    args = parser.parse_args()
    try:
        pin = tomllib.loads(args.pin.read_text())
        if sha(args.base.read_bytes()) != BASE_SHA or sha(args.german.read_bytes()) != GERMAN_SHA:
            raise ValueError("Foundry archives differ from the PF1 pins")
        files, german = inventory["read_german"](args.german, "11.5.2")
        stage_manifest, staged = read_stage(args.stage, files, german)
        base = inventory["read_base"](args.base, include_pages=True)
        corpus, _ = inventory["read_corpus"](args.corpus, pin)
        evidence = {} if args.reconcile else None
        library, english = read_english(args.context, args.library, pin, corpus, args.xtask, evidence)
        raw_overrides = args.overrides.read_bytes() if args.overrides else b"{}"
        sources = source_rows(base, german, staged, stage_manifest["files"])
        english, sources = classify(english, sources, decode(raw_overrides), corpus, german, base)
        totals, research = summarize(english, sources)
        report = dict(schema_version=1, edition=EDITION, english=english, sources=sources,
                      by_kind_book=totals, dprd_research=research,
                      inputs=dict(corpus=pin, corpus_archive_sha256=sha(args.corpus.read_bytes()),
                                  library=library, base_revision="v11.11", base_sha256=BASE_SHA,
                                  german_revision=stage_manifest["revision"], german_sha256=GERMAN_SHA,
                                  overrides_sha256=sha(raw_overrides) if args.overrides else None))
        if evidence is not None:
            report["reconciliation"] = reconcile(english, sources, evidence, args.base, args.corpus)
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=args.output.parent) as stream:
            stream.write(json.dumps(report, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n")
            stream.flush()
            # Publish the complete report atomically and keep any previous output.
            os.link(stream.name, args.output)
    except (OSError, ImportError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"mapping failed: {error}\n")


if __name__ == "__main__":
    main()
