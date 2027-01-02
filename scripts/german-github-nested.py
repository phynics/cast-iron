"""Import the pinned pathfinder_web fixtures into a private offline SQLite file."""

import argparse
from collections import defaultdict
from contextlib import closing
from hashlib import sha256
import json
import os
from pathlib import Path
import runpy
import sqlite3
import tempfile

ROOT = Path(__file__).resolve().parents[1]
prd = runpy.run_path(str(Path(__file__).with_name("german-prd-nested.py")))
REVISION = "1165f7b9373d26a7f0849f7f37ae92661060b1d6"
BASE = f"https://github.com/overfly42/pathfinder_web/blob/{REVISION}/backend/app/fixtures/imported/"
# Fixture stem, observation kind and SHA-256 of the exact downloaded bytes.
PINS = {
    "ausruestung_prd_import": ("gear",
        "762cfc5a2ddfd591443616d5b3992984b707044f0f4fe185039c0f4d19681973"),
    "ausruestung_ringe_prd_import": ("ring",
        "79fce277144db6ca361a908c305a0be0e79aba3bb1e790d52c472edc027de4dd"),
    "hexenmeister_bloodline_bonus_feats": ("bloodline",
        "60948c3e4be13818c3382ebb9c748bd475f876fda4a33a0f24d9cb76d967c6bc"),
    "kleriker_domains_prd_import": ("domain",
        "4c8edcdf96579d5f93e28d7633cb8f57843cce2df6b9b9e8384dc09a6db038b4"),
    "mystiker_prd_import": ("oracle",
        "2451a11564228c622afc58991352338be16cd80c004b2df3014e7f3960177799"),
    "talente_prd_import": ("feat",
        "ae4042c9364d81e9b93dcc06b79cc7d6cd311bda1494cbab55a5336786ed3417"),
    "waffen_prd_import": ("weapon",
        "da5b424f596193393d0274386e712a7d8027f32fe73ed9f9b32fcf6282b687d5"),
    "waffeneigenschaften_prd_import": ("weapon_property",
        "187a8a6434734d9e456dccbafaa5af6afc215bbe0a31ddd88a9fea70622bcc1f"),
    "wondrous_items_prd_import": ("wondrous",
        "ab3f0b1b0b27ec4d978a8ce524764b8cd52d1fe17292b3844f1717ef16bccd66"),
    "zauber_prd_details": ("spell_detail",
        "d39573cd4337800171a1faada535fd8db3f9c55cd9fa71384f0b8a0e25890502"),
    "zauber_prd_import": ("spell",
        "108cdf18672bab6b0105ebe4cff549fa14626b96278fb392614dec0a3cb2e293"),
}

SCHEMA = """
CREATE TABLE fixture(file TEXT PRIMARY KEY, url TEXT NOT NULL, sha256 TEXT NOT NULL);
CREATE TABLE observation(
    file TEXT REFERENCES fixture, pointer TEXT, kind TEXT NOT NULL, stable_key TEXT NOT NULL,
    title TEXT NOT NULL, german_text TEXT, payload TEXT NOT NULL, row_sha256 TEXT NOT NULL,
    prd_id INTEGER, identity_check TEXT NOT NULL, summary_check TEXT NOT NULL,
    PRIMARY KEY(file, pointer)
);
CREATE INDEX by_key ON observation(stable_key, kind);
CREATE TABLE evidence(
    file TEXT, pointer TEXT, relation TEXT, ordinal INTEGER, prd_kind TEXT, page INTEGER,
    title_check TEXT NOT NULL, index_row_sha256 TEXT,
    PRIMARY KEY(file, pointer, relation, ordinal, prd_kind, page),
    FOREIGN KEY(file, pointer) REFERENCES observation
);
CREATE VIEW accounting AS
    SELECT kind, stable_key, count(*) AS occurrences, count(DISTINCT payload) AS variants,
           count(*) - count(DISTINCT payload) AS repeats,
           count(DISTINCT payload) > 1 AS conflict
    FROM observation GROUP BY kind, stable_key;
"""


def records(kind, data):
    if kind == "oracle":
        for title, row in data["mysteries"].items():
            yield "mystery", "/mysteries/" + title.replace("~", "~0").replace("/", "~1"), title, row
        for i, row in enumerate(data["curses"]):
            yield "curse", f"/curses/{i}", row["name"], row
    else:
        for i, row in enumerate(data):
            yield kind, f"/{i}", row["bloodline" if kind == "bloodline" else "name"], row


def compare(index, kind, page, title):
    target = index.get((kind, page))
    if not target:
        return "missing", None
    return ("match" if target["title"] == title else "different"), target["digest"]


def ingest(db, directory, index, summaries):
    db.execute("PRAGMA foreign_keys = ON")
    db.executescript(SCHEMA)
    items = defaultdict(list)
    for (kind, page), target in index.items():
        if kind == "item":
            items[target["title"]].append(page)

    for stem, (source_kind, expected) in PINS.items():
        file = stem + ".json"
        raw = (directory / ("pathfinder_web-" + file)).read_bytes()
        if sha256(raw).hexdigest() != expected:
            raise ValueError(f"fixture digest mismatch for {file}")
        db.execute("INSERT INTO fixture VALUES (?,?,?)", (file, BASE + file, expected))
        for kind, pointer, title, row in records(source_kind, json.loads(raw)):
            payload = json.dumps(row, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            text = (row.get("full_description") or row.get("description") or row.get("text")
                    or row.get("granted") or row.get("class_skills_text"))
            page = None
            identity = summary = "unchecked"
            links = []
            if kind in ("spell", "spell_detail", "feat"):
                category = "feat" if kind == "feat" else "spell"
                page = int(row["prd_id"])
                key = f"{category}:prd:{page}"
                identity, digest = compare(index, category, page, title)
                links.append(("identity", 0, category, page, identity, digest))
                if identity == "match" and "description" in row:
                    summary = "match" if row["description"] == summaries[category, page] else "different"
            else:
                key = f"{kind}:id:{row['id']}" if "id" in row else f"{kind}:title:{title}"
                if kind in ("ring", "wondrous", "weapon_property", "gear", "weapon"):
                    for candidate in items[title]:
                        links.append(("title_only", 0, "item", candidate, "match",
                                      index["item", candidate]["digest"]))
                if kind == "bloodline":
                    for i, feat in enumerate(row["bonus_feats"]):
                        if feat.get("prd_id"):
                            ref = int(feat["prd_id"])
                            links.append(("bonus_feat", i, "feat", ref,
                                          *compare(index, "feat", ref, feat["feat_name"])))
            db.execute("INSERT INTO observation VALUES (?,?,?,?,?,?,?,?,?,?,?)",
                       (file, pointer, kind, key, title, text, payload,
                        sha256(payload.encode()).hexdigest(), page, identity, summary))
            db.executemany("INSERT INTO evidence VALUES (?,?,?,?,?,?,?,?)",
                           ((file, pointer, *link) for link in links))


def build(directory, indexes, output):
    if output.resolve().is_relative_to(ROOT):
        raise ValueError("private output must be outside the repository")
    index = prd["indexes"](indexes)
    summaries = {}
    for kind in ("spell", "feat"):
        for row in prd["decode"]((indexes / f"{kind}.json").read_bytes())["data"]:
            key = kind, row["ID"]
            if prd["digest"](row) != index[key]["digest"]:
                raise ValueError("index changed while reading")
            summaries[key] = row["Beschreibung"]
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        path = Path(temp) / "github.sqlite"
        with closing(sqlite3.connect(path)) as db, db:
            path.chmod(0o600)
            ingest(db, directory, index, summaries)
            for result in db.execute("""
                SELECT kind, sum(occurrences), count(*), sum(repeats), sum(conflict)
                FROM accounting GROUP BY kind ORDER BY kind
            """):
                print(*result)
        os.link(path, output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixtures", type=Path, required=True)
    parser.add_argument("--indexes", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    print("kind rows keys repeats conflicting_keys")
    build(args.fixtures, args.indexes, args.out)
