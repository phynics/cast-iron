"""Read-only, bidirectional coverage beyond the dedicated spell and feat packs."""
import argparse
from collections import Counter, defaultdict
import gzip
import json
from pathlib import Path
import re
import runpy
import tomllib

inventory = runpy.run_path(str(Path(__file__).with_name("foundry-german-nested.py")))
sha = inventory["sha"]
PILOT = set(inventory["KINDS"].values())
# Pack, document category and document type must all agree.
TYPES = {
    "items": ("items", {"loot", "equipment", "container", "weapon", "consumable"}, "item"),
    "technology": ("items", {"loot", "equipment", "weapon", "consumable", "implant"}, "item"),
    "weapons-and-ammo": ("items", {"weapon", "loot"}, "item"),
    "armors-and-shields": ("items", {"equipment"}, "item"),
    "classes": ("items", {"class"}, "class"),
    "races": ("items", {"race"}, "race"),
    "basic-monsters": ("actors", {"npc"}, "creature"),
    "monster-templates": ("items", {"feat"}, "template"),
    "class-abilities": ("items", {"feat"}, "class_option"),
    "monster-abilities": ("items", {"feat", "attack"}, "monster_ability"),
    "template-abilities": ("items", {"feat", "attack"}, "template_ability"),
    "rules": ("journal", {""}, "rule"),
    "roll-tables": ("tables", {""}, "table"),
    "ultimate-equipment": ("tables", {""}, "table"),
}
KINDS = {kind for _, _, kind in TYPES.values()}
ABILITIES = {"class": "class_option", "creature": "monster_ability", "template": "template_ability"}


def entries(root, manifest, pin):
    if manifest["corpus_tag"] != pin["tag"]:
        raise ValueError("wrong English corpus tag")
    seen = set()
    for file in manifest["files"]:
        if not file["path"].startswith(manifest["content_version"] + "/entries/"):
            continue
        stored = (root / file["path"]).read_bytes()
        if sha(stored) != file["sha256"]:
            raise ValueError("stored shard digest mismatch")
        raw = gzip.decompress(stored)
        if sha(raw) != file["gzip"]["sha256"]:
            raise ValueError("decoded shard digest mismatch")
        for row in json.loads(raw):
            if row["id"] in seen:
                raise ValueError("duplicate English ID")
            seen.add(row["id"])
            yield row
    if len(seen) != manifest["entry_count"]:
        raise ValueError("incomplete English library")


def text(items):
    if isinstance(items, str):
        return items
    return "".join(i.get("v", "") if i["t"] == "text" else text(i.get("c", [])) for i in items)


def english_units(rows):
    for row in rows:
        kind = row["kind"]
        if kind in inventory["KINDS"]:
            continue
        parent = dict(english_id=row["id"], books=sorted(row["source_ids"]), entry_kind=kind)
        yield dict(parent, kind=kind, title=row["title"], path="entry")
        ability_level = None
        for index, block in enumerate(row["body"]):
            if block["t"] == "table":
                yield dict(parent, kind="table", title=text(block.get("caption") or []),
                           path=f"body/{index}", anchor=None)
            elif block["t"] == "heading" and kind in {*ABILITIES, "rule"}:
                title = text(block["content"])
                if kind in {"creature", "template"}:
                    if ability_level is not None and block["level"] <= ability_level:
                        ability_level = None
                    if title.casefold() == "special abilities":
                        ability_level = block["level"]
                        continue
                    if ability_level is None and not re.search(r"\((Ex|Su|Sp)\)$", title):
                        continue
                yield dict(parent, kind=ABILITIES.get(kind, kind), title=title,
                           path=f"body/{index}", anchor=block.get("anchor"))


def source_units(records, german):
    groups = defaultdict(list)
    for record in records.values():
        if record["pack"] not in PILOT:
            groups[record["pack"], record["title"]].append(record)
    keys = {(p, k) for p, values in german.items() if p not in PILOT for k in values}
    for pack, key in sorted(groups.keys() | keys):
        base = groups[pack, key]
        spec = TYPES.get(pack.removeprefix("pf1.")) if pack.startswith("pf1.") else None
        eligible = [r["record"] for r in base if spec and r["category"] == spec[0]
                    and r["type"] in spec[1]]
        excluded = sorted(r["record"] for r in base if r["record"] not in eligible)
        value = german.get(pack, {}).get(key)
        data = value if isinstance(value, dict) else {}
        unit = dict(pack=pack, key=key, records=sorted(eligible), excluded_records=excluded,
                    kind=spec[2] if spec else None, has_translation=(pack, key) in keys)
        if not spec:
            unit["exclusion"] = "unsupported_pack"
        elif base and not eligible:
            unit["exclusion"] = "wrong_type_or_folder"
        elif not base:
            unit["exclusion"] = "no_base_record"
        nested = {k: len(data[k]) for k in ("pages", "results", "actions")
                  if isinstance(data.get(k), (list, dict))}
        fields = ["name", "pages" if pack == "pf1.rules" else "description"]
        if spec and spec[2] == "table":
            fields.append("results")
        yield dict(unit, title=key, nested=nested,
                   missing=[k for k in fields if not inventory["meaningful"](data.get(k))])
        if pack == "pf1.rules":
            page_ids = defaultdict(list)
            for record in base:
                if record["record"] in eligible:
                    for identity, title in record["pages"].items():
                        page_ids[title].append(record["record"] + "." + identity)
            translations = data.get("pages", {})
            for page in sorted(page_ids.keys() | translations.keys()):
                content = translations.get(page, {})
                child = dict(unit, page=page, title=page, records=sorted(page_ids[page]),
                             has_translation=page in translations,
                             missing=[k for k in ("name", "text") if not inventory["meaningful"](content.get(k))])
                if not page_ids[page]:
                    child["exclusion"] = "no_base_page"
                yield child


def match_key(row):
    title = re.sub(r"\s+\((?:Ex|Su|Sp)\)$", "", row["title"], flags=re.I)
    return row["kind"], inventory["MATCHING"]["norm"](title)


def audit(english, sources):
    indexes = []
    for rows in (english, sources):
        index = defaultdict(list)
        for number, row in enumerate(rows):
            key = match_key(row)
            if row["kind"] not in KINDS:
                row.setdefault("exclusion", "unsupported_kind")
            if not key[1]:
                row.setdefault("exclusion", "untitled")
            if "exclusion" not in row:
                index[key].append(number)
        indexes.append(index)
    totals = defaultdict(Counter)
    for side, rows in enumerate((english, sources)):
        for row in rows:
            key = match_key(row)
            matches = [] if "exclusion" in row else indexes[1-side].get(key, [])
            row["candidates"] = matches
            linked = [sources[i] for i in matches] if not side else [row]
            if "exclusion" in row:
                status = row["exclusion"]
            elif not matches:
                status = "unmatched"
            elif (len(matches) > 1 or len(indexes[side][key]) > 1
                  or any(len(s["records"]) > 1 for s in linked)):
                status = "conflict"
            else:
                status = "candidate"
            row["status"] = status
            if not side:
                row["missing"] = [s["missing"] for s in linked]
                row["translation_keys"] = sum(s["has_translation"] for s in linked)
                buckets = [f"english/{row['kind']}/{book}" for book in ["(all)", *row["books"]]]
            else:
                row["books"] = sorted({book for i in matches for book in english[i]["books"]})
                buckets = [f"source/{row['pack']}/{book}" for book in ["(all)", *row["books"]]]
            for bucket in buckets:
                totals[bucket][status] += 1
                if linked and not any(s["has_translation"] for s in linked):
                    totals[bucket]["no_translation_key"] += 1
                for field in {k for s in linked for k in s["missing"]}:
                    totals[bucket]["missing_" + field] += 1
    return dict(english=english, sources=sources, totals=dict(totals))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--library", type=Path, default=Path("generated/content"))
    for arg in ("base", "german", "output"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    pin = tomllib.loads(Path("sources/corpus.toml").read_text())
    manifest = (args.library / "manifest.json").read_bytes()
    base = inventory["read_base"](args.base, include_pages=True)
    _, german = inventory["read_german"](args.german, "11.5.2")
    english = sorted(english_units(entries(args.library, json.loads(manifest), pin)),
                     key=lambda r: (r["english_id"], r["path"]))
    report = audit(english, list(source_units(base, german)))
    report["inputs"] = dict(corpus_tag=pin["tag"], manifest_sha256=sha(manifest),
                            base_sha256=sha(args.base.read_bytes()), german_sha256=sha(args.german.read_bytes()))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, ensure_ascii=False, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    main()
