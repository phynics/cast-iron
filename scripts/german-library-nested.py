"""Build an offline German PRD research database, never an installable translation."""
import argparse
from contextlib import closing
from datetime import date
import gzip
from html.parser import HTMLParser
import json
import os
from pathlib import Path
import re
import runpy
import sqlite3
import tempfile
from urllib.parse import unquote, urlsplit

C = runpy.run_path(str(Path(__file__).with_name("german-chapters-nested.py")))
require, sha, decode = C["require"], C["sha"], C["decode"]
CHECKPOINT = "0df9033c640882a625cc737131a6d456d0c23e982837b22e44e7b1d355bb7472"
SPELLS = "b5cf0fd24250d4217e9213049d6571103e9cc51e626636cf742f37fdda6d2e40"
SCHEMA = """
CREATE TABLE receipt(source TEXT PRIMARY KEY, sha256 TEXT NOT NULL);
CREATE TABLE page(path TEXT PRIMARY KEY, seed INTEGER, observed TEXT, sha256 TEXT,
                  status TEXT, title TEXT, text TEXT, structure TEXT);
CREATE TABLE marker(path TEXT REFERENCES page, ordinal INTEGER, tag TEXT,
                    anchor TEXT, prd_id INTEGER, PRIMARY KEY(path,ordinal));
CREATE INDEX by_page_id ON marker(prd_id);
CREATE TABLE reference(path TEXT REFERENCES page, ordinal INTEGER, href TEXT,
                       destination TEXT, fragment TEXT, PRIMARY KEY(path,ordinal));
CREATE INDEX destinations ON reference(destination);
CREATE TABLE catalogue(kind TEXT, prd_id INTEGER, book TEXT, title TEXT, digest TEXT,
                       payload TEXT, PRIMARY KEY(kind,prd_id));
CREATE TABLE spell_copy(prd_id INTEGER PRIMARY KEY, title TEXT, path TEXT, text TEXT,
                        payload TEXT, index_digest TEXT);
CREATE TABLE identity_map(target TEXT, english_sha256 TEXT, kind TEXT, prd_id INTEGER,
                          status TEXT, reason TEXT, PRIMARY KEY(target,kind,prd_id),
                          FOREIGN KEY(kind,prd_id) REFERENCES catalogue);
CREATE TABLE chapter_map(target TEXT, english_sha256 TEXT, path TEXT REFERENCES page,
                         fragment TEXT, english_section TEXT, status TEXT);
CREATE TABLE checkpoint(bucket TEXT, ordinal INTEGER, url TEXT, path TEXT,
                        PRIMARY KEY(bucket,ordinal));
CREATE VIEW frontier AS SELECT DISTINCT destination FROM reference
 WHERE destination IS NOT NULL AND destination NOT IN (SELECT path FROM page);
"""


def local_path(url):
    parts = urlsplit(url)
    if parts.scheme not in ("", "http", "https") or parts.netloc not in ("", "prd.5footstep.de"):
        return None
    if parts.query or bool(parts.scheme) != bool(parts.netloc):
        return None
    path = C["site_path"](parts.path)
    if path and ("/_" in path or path.startswith(("/Users", "/Benutzer", "/Konto", "/Anmeldung"))):
        return None
    return path


class Document(HTMLParser):
    """Preserve document order, repeated includes, tables and inline boundaries as data."""
    tags = set("p h1 h2 h3 h4 h5 h6 table caption thead tbody tr th td ul ol li dl dd dt "
               "strong b em i sup sub br a blockquote div span hr pre".split())

    separators = set("p h1 h2 h3 h4 h5 h6 table caption tr td th li dt dd br blockquote div hr pre".split())

    def __init__(self, markup):
        super().__init__()
        self.skip = None
        self.events, self.words, self.markers, self.links = [], [], [], []
        self.feed(markup)
        self.close()
        require(not self.skip, "unterminated non-content element")

    def handle_starttag(self, tag, pairs):
        if self.skip:
            return
        if tag in ("script", "style", "nav"):
            self.skip = tag
            return
        if tag in self.separators:
            self.words.append(" ")
        attrs = dict(pairs)
        anchor = attrs.get("id") or ""
        if anchor:
            match = re.fullmatch(r"[hp]([1-9][0-9]*)-[0-9]+", anchor)
            self.markers.append((len(self.events), tag, anchor, int(match[1]) if match else None))
        if tag == "a" and attrs.get("href"):
            href = attrs["href"]
            self.links.append((len(self.events), href, local_path(href), unquote(urlsplit(href).fragment)))
        if tag in self.tags:
            self.events.append([tag, {k: v for k, v in pairs if k in
                                      ("id", "class", "rowspan", "colspan", "href", "start")}])
        elif anchor:
            self.events.append(["anchor", anchor])

    def handle_endtag(self, tag):
        if self.skip:
            if tag == self.skip:
                self.skip = None
        elif tag in self.tags:
            self.events.append(["/" + tag])
            if tag in self.separators:
                self.words.append(" ")

    def handle_data(self, data):
        if not self.skip and data:
            self.words.append(data)
            self.events.append(["text", data])

    def handle_comment(self, data):
        if not self.skip and data in ("include", "/include"):
            self.events.append(["boundary", data])


def insert_page(db, row, raw, seed):
    path = row["path"]
    require(local_path(path) == path and path.startswith("/"), "invalid snapshot path")
    observed = date.fromisoformat(row["observed"]).isoformat()
    if raw is None:
        require(re.fullmatch(r"http-[345][0-9]{2}|unavailable", row["status"])
                and not row.get("sha256"), "invalid failure receipt")
        db.execute("INSERT INTO page VALUES(?,?,?,NULL,?,NULL,NULL,NULL)",
                   (path, seed, observed, row["status"]))
        return
    require(sha(raw) == row["sha256"], "snapshot hash mismatch")
    source = raw.decode()
    titles = re.findall(r"<title>(.*?)</title>", source, re.S)
    bodies = C["CONTENT"].findall(source)
    if len(bodies) != 1 or len(titles) != 1 or len(C["ARTICLE"].findall(source)) != 1:
        db.execute("INSERT INTO page VALUES(?,?,?,?, 'unsupported',NULL,NULL,NULL)",
                   (path, seed, observed, sha(raw)))
        return
    if "Diese Seite existiert nicht." in source:
        db.execute("INSERT INTO page VALUES(?,?,?,?, 'missing',NULL,NULL,NULL)",
                   (path, seed, observed, sha(raw)))
        return
    doc = Document(bodies[0])
    text = " ".join("".join(doc.words).split())
    title = C["Markup"](titles[0]).label.removesuffix(" - Pathfinder Referenz Dokument")
    status = "empty" if not text else "index" if 'id="prd_table"' in bodies[0] else "content"
    db.execute("INSERT INTO page VALUES(?,?,?,?,?,?,?,?)",
               (path, seed, observed, sha(raw), status, title, text, json.dumps(doc.events, ensure_ascii=False)))
    db.executemany("INSERT INTO marker VALUES(?,?,?,?,?)", ((path, *m) for m in doc.markers))
    db.executemany("INSERT INTO reference VALUES(?,?,?,?,?)", ((path, *link) for link in doc.links))


def load_pages(db, manifest, seeds):
    root = manifest.parent.resolve()
    seen = set()
    for row in C["read_rows"](manifest):
        path = row["path"]
        require(path not in seen, "duplicate snapshot path")
        seen.add(path)
        seed = seeds.get(path)
        if seed and seed["status"] == "observed":
            require(seed["sha256"] == row.get("sha256"), "changed chapter")
        raw = None
        if "file" in row:
            file = (root / row["file"]).resolve()
            require(file.is_relative_to(root) and file.is_file(), "invalid snapshot file")
            raw = gzip.decompress(file.read_bytes()) if file.suffix == ".gz" else file.read_bytes()
        insert_page(db, row, raw, int(seed is not None))
    require(seeds.keys() <= seen, "unaccounted seed paths")


def chapter_links(db, chapters, prior, seeds):
    for target, entry in chapters["english"].items():
        require(prior["english"][target]["english_sha256"] == entry["english_sha256"], "stale English chapter")
        for mapping in entry.get("mappings", []):
            path = local_path(mapping["locator"])
            require(path in seeds and mapping["snapshot_sha256"] == seeds[path]["sha256"], "stale chapter")
            db.execute("INSERT INTO chapter_map VALUES(?,?,?,?,?,?)",
                       (target, entry["english_sha256"], path, urlsplit(mapping["locator"]).fragment,
                        mapping.get("english_section"), mapping["status"]))


def spell_copies(db, data, rows):
    require(data["anzahl"] == len(data["zauber"]), "incomplete secondary spell file")
    for spell in data["zauber"]:
        page = spell["id"]
        row = rows["spell", page]
        path = local_path(spell["url"])
        require(path and spell["name"].strip() == row["title"] and spell["text"].strip(),
                "unmatched secondary spell")
        db.execute("INSERT INTO spell_copy VALUES(?,?,?,?,?,?)",
                   (page, spell["name"], path, spell["text"], json.dumps(spell, ensure_ascii=False),
                    row["digest"]))


def populate(db, args):
    db.execute("PRAGMA foreign_keys=ON")
    db.executescript(SCHEMA)

    def read(name, file, pin=None):
        raw = file.read_bytes()
        require(not pin or sha(raw) == pin, "different checkpoint revision")
        db.execute("INSERT INTO receipt VALUES(?,?)", (name, sha(raw)))
        return decode(raw)

    chapters = read("chapters", args.chapters)
    prior = read("inventory", args.inventory)
    require(chapters["base"] == prior["base"], "different English base")
    seeds = {r["path"]: r for r in chapters["pages"]}
    require(len(seeds) == len(chapters["pages"]) > 0, "duplicate or missing seeds")
    db.execute("INSERT INTO receipt VALUES('manifest',?)", (sha(args.manifest.read_bytes()),))
    load_pages(db, args.manifest, seeds)
    chapter_links(db, chapters, prior, seeds)

    rows = C["PRD"]["indexes"](args.indexes)
    require(rows == {(r["kind"], r["page"]): {k: r[k] for k in ("book", "title", "digest")}
                     for r in prior["pages"]}, "index revision mismatch")
    for kind in C["PRD"]["KINDS"]:
        for item in read(kind, args.indexes / (kind + ".json"))["data"]:
            page = item["ID"]
            row = rows[kind, page]
            require(C["digest"](item) == row["digest"], "changed index row")
            db.execute("INSERT INTO catalogue VALUES(?,?,?,?,?,?)",
                       (kind, page, row["book"], row["title"], row["digest"], json.dumps(item, ensure_ascii=False)))
    for target, entry in prior["english"].items():
        pages = [entry["page"]] if entry.get("page") else entry["leads"]
        for page in pages:
            if entry.get("row_sha256"):
                require(entry["row_sha256"] == rows[entry["kind"], page]["digest"], "stale page identity")
            db.execute("INSERT INTO identity_map VALUES(?,?,?,?,?,?)",
                       (target, entry["english_sha256"], entry["kind"], page, entry["status"],
                        entry.get("body_fallback")))
    spell_copies(db, read("TheGameTable", args.spells, SPELLS), rows)
    data = read("overfly42/mcp", args.checkpoint, CHECKPOINT)
    for bucket in ("visited", "to_visit"):
        db.executemany("INSERT INTO checkpoint VALUES(?,?,?,?)",
                       ((bucket, i, url, local_path(url)) for i, url in enumerate(data[bucket])))
    db.execute("CREATE VIRTUAL TABLE search USING fts5(path UNINDEXED,title,text)")
    db.execute("INSERT INTO search SELECT path,title,text FROM page WHERE status='content'")
    require(db.execute("PRAGMA integrity_check").fetchone() == ("ok",), "database integrity failure")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("chapters", "inventory", "manifest", "indexes", "checkpoint", "spells", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.resolve().is_relative_to(Path(__file__).resolve().parents[1]),
            "keep the database outside the checkout")
    with tempfile.TemporaryDirectory(dir=args.out.parent) as tmp:
        file = Path(tmp) / "library.sqlite"
        with closing(sqlite3.connect(file)) as db, db:
            populate(db, args)
            for table in ("catalogue", "spell_copy", "identity_map", "chapter_map", "checkpoint", "reference", "frontier"):
                print(table, db.execute(f"SELECT count(*) FROM {table}").fetchone()[0])
            print(list(db.execute("SELECT seed,status,count(*) FROM page GROUP BY seed,status")))
        file.chmod(0o600)
        os.link(file, args.out)


if __name__ == "__main__":
    main()
