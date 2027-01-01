#!/usr/bin/env python3
"""Offline inventory for Cast Iron #1382. See docs/research/foundry-german-inventory.md."""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import runpy
import tarfile
import tomllib
import zipfile

KINDS = {"spell": "pf1.spells", "feat": "pf1.feats"}
MATCHING = runpy.run_path(str(Path(__file__).with_name("cross-check.py")))
REFERENCE = re.compile(r"@(Compendium|UUID)\[([^\]]+)\]")
FAMILY = re.compile(r"\s+(?:[IVX]+|[1-9][0-9]*)$", re.I)
TOKENS = re.compile(r"[a-z0-9]+")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read_corpus(path, pin):
    entries = {}
    hashes = {}
    exclusions = []
    with tarfile.open(path, "r|*") as archive:
        for member in archive:
            if not member.isfile():
                continue
            relative = "/".join(PurePosixPath(member.name).parts[1:])
            data = archive.extractfile(member).read()
            if relative in hashes:
                raise ValueError(f"duplicate corpus file: {relative}")
            hashes[relative] = sha(data)
            if relative == "exclusions.toml":
                exclusions = tomllib.loads(data.decode())["excluded"]
            if not (relative.startswith("entries/") and relative.endswith(".md")):
                continue
            front, metadata, _ = re.split(r"^\+\+\+\r?$", data.decode(), maxsplit=2, flags=re.M)
            if front.strip():
                raise ValueError(f"invalid corpus front matter: {relative}")
            row = tomllib.loads(metadata)
            if row["kind"] in KINDS:
                if row["id"] in entries:
                    raise ValueError(f"duplicate English ID: {row['id']}")
                entries[row["id"]] = {
                    "kind": row["kind"], "title": row["title"], "books": sorted(row["source_ids"]),
                    "english_sha256": hashes[relative],
                }
    tree = sha("".join(f"{hashes[p]}  {p}\n" for p in sorted(hashes, key=str.encode)).encode())
    if tree != pin["tree_sha256"]:
        raise ValueError(f"corpus tree SHA-256 {tree} does not match the supplied pin")
    return entries, exclusions


def scalar(line):
    """Read the single-line top-level name, type or _key in the pinned export."""
    if line.startswith("'") and line.endswith("'"):
        return line[1:-1].replace("''", "'")
    if line.startswith('"'):
        return json.loads(line)
    if not line or line.startswith((">", "|", "'", "&", "*", "!", "[", "{")):
        raise ValueError(f"unsupported Foundry scalar: {line!r}")
    return line


def journal_pages(source):
    """Read the pinned export's page list. Reject unfamiliar layouts rather than dropping pages."""
    match = re.search(r"^pages:\n((?:  .*\n|\n)*)", source + "\n", re.M)
    if not match:
        if re.search(r"^pages: (?!\[\]$)", source, re.M):
            raise ValueError("unsupported journal pages")
        return {}
    pages = {}
    for block in re.split(r"^  - ", match[1], flags=re.M):
        if not block.strip():
            continue
        identity = re.match(r"_id: (.+)", block)
        titles = re.findall(r"^    name: (.+)$", block, re.M)
        if not identity or len(titles) != 1:
            raise ValueError("unsupported journal page")
        page_id = scalar(identity[1])
        if page_id in pages:
            raise ValueError("duplicate journal page ID")
        pages[page_id] = scalar(titles[0])
    return pages


def read_base(path, *, include_pages=False):
    records = {}
    with tarfile.open(path, "r|*") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            if not member.isfile() or len(parts) != 4 or parts[1] != "packs" or not parts[-1].endswith(".yaml"):
                continue
            source = archive.extractfile(member).read().decode()
            fields = dict(re.findall(r"^(name|type|_key): (.+)$", source, re.M))
            pack = "pf1." + parts[2]
            category, record_id = scalar(fields["_key"]).strip("!").split("!")
            record = f"{pack}.{record_id}"
            if record in records:
                raise ValueError(f"duplicate Foundry record: {record}")
            records[record] = {"pack": pack, "title": scalar(fields["name"]),
                               "type": scalar(fields["type"]) if "type" in fields else "",
                               "category": category, "record": record}
            if include_pages and pack == "pf1.rules" and category == "journal":
                records[record]["pages"] = journal_pages(source)
    if not all(any(r["pack"] == pack for r in records.values()) for pack in KINDS.values()):
        raise ValueError("Foundry snapshot must contain the dedicated spell and feat packs")
    return records


def unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate JSON object key in German snapshot")
    return result


def read_german(path, revision):
    files, keys = {}, {}
    with zipfile.ZipFile(path) as archive:
        module = json.loads(archive.read("module.json"))
        if module["version"] != revision:
            raise ValueError(f"German module version is {module['version']}, expected {revision}")
        for name in sorted(archive.namelist()):
            if not name.startswith("translations/") or not name.endswith(".json"):
                continue
            raw = archive.read(name)
            document = json.loads(raw, object_pairs_hook=unique_object)
            entries = document.get("entries", {})
            pack = Path(name).stem
            if pack in keys:
                raise ValueError(f"duplicate translation pack: {pack}")
            keys[pack] = entries
            files[name] = {"pack": pack, "sha256": sha(raw), "entries": len(entries),
                           "scope": "pilot" if pack in KINDS.values() else "excluded",
                           "folder_keys": sorted(document.get("folders", {})),
                           "mapping_fields": sorted(document.get("mapping", {}))}
    if not all(pack in keys for pack in KINDS.values()):
        raise ValueError("German snapshot must contain the dedicated spell and feat files")
    return files, keys


def match_keys(title):
    return {
        "exact": title,
        "normalized": MATCHING["norm"](title),
        "reordered": tuple(sorted(TOKENS.findall(title.lower()))),
        "without_qualifier": MATCHING["unbracketed"](title),
        "family": MATCHING["norm"](FAMILY.sub("", title)),
    }


def title_index(rows):
    result = defaultdict(set)
    for kind, title, identity in rows:
        for method, key in match_keys(title).items():
            if key:
                result[kind, method, key].add(identity)
    return result


def candidates(index, kind, title):
    found = {}
    for method, key in match_keys(title).items():
        for identity in sorted(index.get((kind, method, key), ())):
            found.setdefault(identity, method)
    return found


def exact_status(matches):
    count = sum(method == "exact" for method in matches.values())
    return "unique_exact" if count == 1 else "ambiguous_exact" if count else "no_exact"


def validate_overrides(overrides, english, german, records):
    by_english, by_german = defaultdict(list), defaultdict(list)
    excluded_english, excluded_german = {}, {}
    for row in overrides.get("mappings", []):
        identity, pack, key, record = (row[k] for k in ("english_id", "pack", "key", "record"))
        if identity not in english or pack not in KINDS.values() or key not in german[pack]:
            raise ValueError(f"stale mapping: {identity}, {pack}, {key}")
        if (records.get(record, {}).get("title") != key or records[record]["pack"] != pack
                or english[identity]["kind"] != records[record]["type"]
                or row["english_sha256"] != english[identity]["english_sha256"]
                or row["translation_sha256"] != value_sha(german[pack][key])
                or not row["evidence"].strip()):
            raise ValueError(f"invalid or stale reviewed mapping: {identity}, {record}")
        if any(existing["record"] == record for existing in by_english[identity]):
            raise ValueError(f"duplicate reviewed mapping: {identity}, {record}")
        by_english[identity].append(row)
        by_german[pack, key].append(row)
    for row in overrides.get("exclusions", []):
        reason = row["evidence"].strip()
        if "english_id" in row:
            if "pack" in row or "key" in row:
                raise ValueError("mixed English and German exclusion")
            identity = row["english_id"]
            if identity not in english or identity in by_english or identity in excluded_english or not reason:
                raise ValueError(f"invalid English exclusion: {identity}")
            excluded_english[identity] = reason
        else:
            pack, key = row["pack"], row["key"]
            identity = pack, key
            if (pack not in KINDS.values() or key not in german.get(pack, {})
                    or identity in by_german or identity in excluded_german or not reason):
                raise ValueError(f"invalid German exclusion: {identity}")
            excluded_german[identity] = reason
    return by_english, by_german, excluded_english, excluded_german


def strings(value, path=()):
    if isinstance(value, str):
        yield path, value
    elif isinstance(value, dict):
        for key, child in sorted(value.items()):
            yield from strings(child, (*path, key))
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from strings(child, (*path, index))


def meaningful(value):
    return bool(re.sub(r"<[^>]*>|&nbsp;", "", value).strip()) if isinstance(value, str) else bool(value)


def value_sha(value):
    return sha(json.dumps(value, ensure_ascii=False, sort_keys=True).encode())


def references(value, records, approved):
    for path, text in strings(value):
        for form, target in REFERENCE.findall(text):
            address, _, fragment = target.removeprefix("Compendium.").partition("#")
            parts = address.split(".")
            if len(parts) >= 4 and parts[2] in {"Item", "Actor", "JournalEntry", "RollTable"}:
                parts.pop(2)
            record = ".".join(parts[:3])
            if fragment or len(parts) != 3 or (form == "UUID" and not target.startswith("Compendium.")):
                status = "unsupported_address"
            elif record not in records:
                status = "missing_base_record"
            elif len(approved[record]) != 1:
                status = "ambiguous_target" if approved[record] else "unmapped_target"
            else:
                status = "mapped"
            yield {"field": path, "form": form, "target": target, "status": status,
                   "english_id": next(iter(approved[record])) if status == "mapped" else None}


def mapping_status(reviewed, excluded, matches):
    if reviewed:
        return "reviewed"
    if excluded:
        return "excluded"
    count = len(winning_candidates(matches))
    if count:
        return "ambiguous_mapping" if count > 1 else "needs_review"
    return "no_candidate"


def winning_candidates(matches):
    for method in ("exact", "normalized", "reordered", "without_qualifier", "family"):
        winners = [identity for identity, candidate in matches.items() if candidate == method]
        if winners:
            return winners
    return []


def audit(english, records, german, overrides):
    review_en, review_de, exclude_en, exclude_de = validate_overrides(overrides, english, german, records)
    english_index = title_index((row["kind"], row["title"], i) for i, row in english.items())
    german_index = title_index((kind, key, key) for kind, pack in KINDS.items() for key in german[pack])
    base_index = defaultdict(list)
    for identity, row in sorted(records.items()):
        if row["category"] != "folders":
            base_index[row["title"]].append(identity)
    dedicated = defaultdict(list)
    for identity, row in sorted(records.items()):
        if row["category"] == "items" and KINDS.get(row["type"]) == row["pack"]:
            dedicated[row["pack"], row["title"]].append(identity)
    approved = defaultdict(set)
    for identity, rows in review_en.items():
        for row in rows:
            approved[row["record"]].add(identity)

    english_rows, german_rows, review, dprd, base_gaps = [], [], [], [], []
    counts, german_counts = defaultdict(Counter), defaultdict(Counter)
    for identity, row in sorted(english.items()):
        kind, title = row["kind"], row["title"]
        pack = KINDS[kind]
        matches = candidates(german_index, kind, title)
        exact = "no_exact"
        if title in german[pack]:
            exact = "unique_exact" if len(english_index[kind, "exact", title]) == 1 else "ambiguous_exact"
        base = dedicated.get((pack, title), [])
        elsewhere = [r for r in base_index[title] if records[r]["pack"] != pack]
        evidence = exclude_en.get(identity)
        reviewed = sorted(review_en.get(identity, []), key=lambda r: r["record"])
        status = mapping_status(reviewed, evidence, matches)
        if status == "needs_review":
            reverse_collision = any(
                len(winners) > 1 and identity in winners
                for key in winning_candidates(matches)
                if (winners := winning_candidates(candidates(english_index, kind, key)))
            )
            if reverse_collision or len(base) > 1:
                status = "ambiguous_mapping"
        reordered = any(match_keys(k)["reordered"] == match_keys(title)["reordered"] for k in matches)
        baseline = ("same_sorted_words" if reordered else "remaining") if exact == "no_exact" else exact
        result = dict(row, english_id=identity, status=status, baseline=baseline, reviewed=reviewed,
                      exclusion=evidence, candidates=matches, dedicated_base=base, elsewhere=elsewhere,
                      base_status="dedicated" if base else "elsewhere" if elsewhere else "no_exact_foundry_title",
                      missing_translation=bool(base and title not in german[pack]))
        english_rows.append(result)
        for book in ["(all)", *row["books"]]:
            counts[kind, book][baseline] += 1
            counts[kind, book]["ids"] += 1
        if status not in {"reviewed", "excluded", "no_candidate"} or (status == "no_candidate" and elsewhere):
            review.append({"side": "english", **result})
        if status not in {"reviewed", "excluded"} and baseline == "remaining":
            dprd.append(dict(result, review_foundry_first=bool(base or elsewhere or matches)))

    for pack, translations in sorted(german.items()):
        kind = next((k for k, p in KINDS.items() if p == pack), None)
        for key, value in sorted(translations.items()):
            if kind is None:
                german_rows.append({"pack": pack, "key": key, "status": "excluded_out_of_scope"})
                continue
            matches = candidates(english_index, kind, key)
            base = dedicated.get((pack, key), [])
            elsewhere = [r for r in base_index[key] if records[r]["pack"] != pack]
            evidence = exclude_de.get((pack, key))
            reviewed = sorted(review_de.get((pack, key), []), key=lambda r: (r["english_id"], r["record"]))
            status = mapping_status(reviewed, evidence, matches)
            if len(base) > 1 and status == "needs_review":
                status = "ambiguous_mapping"
            fields = value if isinstance(value, dict) else {}
            book_ids = {r["english_id"] for r in reviewed} if reviewed else matches
            result = {"pack": pack, "kind": kind, "key": key, "status": status, "reviewed": reviewed,
                      "baseline": exact_status(matches), "dedicated_base": base, "elsewhere": elsewhere,
                      "base_status": "dedicated" if base else "elsewhere" if elsewhere else "no_exact_foundry_title",
                      "exclusion": evidence, "candidates": matches,
                      "candidate_books": sorted({book for i in book_ids for book in english[i]["books"]}),
                      "missing_fields": [f for f in ("name", "description") if not meaningful(fields.get(f))],
                      "field_names": sorted(fields), "translation_sha256": value_sha(value),
                      "references": list(references(value, records, approved))}
            german_rows.append(result)
            for book in ["(all)", *(result["candidate_books"] or ["(unknown)"])]:
                german_counts[kind, book][status] += 1
            if status not in {"reviewed", "excluded"} or result["missing_fields"] or any(
                ref["status"] != "mapped" for ref in result["references"]
            ):
                review.append({"side": "german", **result})

    for record, row in sorted(records.items()):
        if (KINDS.get(row["type"]) == row["pack"] and row["category"] == "items"
                and row["title"] not in german[row["pack"]]):
            base_gaps.append(row)
    return {
        "english": english_rows, "german": german_rows, "review-queue": review, "dprd-study": dprd,
        "base-without-translation": base_gaps,
        "foundry-records": records,
        "summary": {
            "pilot_totals": {
                kind: {
                    "english_statuses": dict(Counter(r["status"] for r in english_rows if r["kind"] == kind)),
                    "german_statuses": dict(Counter(r["status"] for r in german_rows if r.get("kind") == kind)),
                    "english_ids_missing_translation": sum(r["missing_translation"] for r in english_rows
                                                           if r["kind"] == kind),
                    "german_keys_missing_fields": sum(bool(r["missing_fields"]) for r in german_rows
                                                      if r.get("kind") == kind),
                    "missing_fields": dict(Counter(f for r in german_rows if r.get("kind") == kind
                                                   for f in r["missing_fields"])),
                    "reference_statuses": dict(Counter(ref["status"] for r in german_rows if r.get("kind") == kind
                                                       for ref in r["references"])),
                }
                for kind in KINDS
            },
            "english_by_book": [{"kind": kind, "book": book, **count} for (kind, book), count in sorted(counts.items())],
            "dedicated_base_comparison": {
                kind: {
                    "item_records": sum(len(ids) for (p, _), ids in dedicated.items() if p == pack),
                    "unique_titles": sum(p == pack for p, _ in dedicated),
                    "translation_keys": len(german[pack]),
                    "base_titles_without_key": sum(p == pack and key not in german[pack] for p, key in dedicated),
                    "keys_without_base_title": sum((pack, key) not in dedicated for key in german[pack]),
                }
                for kind, pack in KINDS.items()
            },
            "german_by_book": [{"kind": kind, "book": book, **count}
                               for (kind, book), count in sorted(german_counts.items())],
            "german_by_kind": {kind: dict(Counter(r["baseline"] for r in german_rows if r.get("kind") == kind))
                               for kind in KINDS},
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("corpus", "base", "german"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--pin", type=Path, default=Path("sources/corpus.toml"))
    parser.add_argument("--base-revision", default="v11.11")
    parser.add_argument("--german-revision", default="11.5.2")
    parser.add_argument("--overrides", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    try:
        pin = tomllib.loads(args.pin.read_text())
        english, exclusions = read_corpus(args.corpus, pin)
        base = read_base(args.base)
        files, german = read_german(args.german, args.german_revision)
        overrides = json.loads(args.overrides.read_bytes(), object_pairs_hook=unique_object) if args.overrides else {}
        reports = audit(english, base, german, overrides)
        reports["inventory"] = {
            "format_version": 1,
            "corpus": {**pin, "archive_sha256": sha(args.corpus.read_bytes())},
            "foundry": {"revision": args.base_revision, "archive_sha256": sha(args.base.read_bytes()),
                        "records_by_pack": dict(Counter(r["pack"] for r in base.values()))},
            "german": {"revision": args.german_revision, "archive_sha256": sha(args.german.read_bytes()),
                       "files": files},
            "overrides_sha256": sha(args.overrides.read_bytes()) if args.overrides else None,
            "corpus_exclusions": exclusions,
        }
        args.output.mkdir(parents=True, exist_ok=True)
        for name, report in reports.items():
            (args.output / f"{name}.json").write_text(
                json.dumps(report, ensure_ascii=False, sort_keys=True, indent=2) + "\n", encoding="utf-8"
            )
    except (OSError, ValueError, KeyError, tarfile.TarError, zipfile.BadZipFile) as error:
        parser.exit(1, f"inventory failed: {error}\n")


if __name__ == "__main__":
    main()
