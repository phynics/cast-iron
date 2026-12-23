#!/usr/bin/env python3
"""Compare the corpus with local snapshots of the approved outside datasets (#668).

Research only: not part of the build or CI. It reads local files, makes no network
request and edits nothing outside the output directory. Every row it writes is a
candidate, never an error: `docs/cross-checking.md` says what to do with it.

    python3 -I scripts/cross-check.py CORPUS_DIR SNAPSHOT_DIR [OUTPUT_DIR] [--kind KIND]

SNAPSHOT_DIR holds the community sheets `spells.csv`, `feats.csv`, `magicitems.csv` and
`afflictions.csv`, and checkouts of the two approved repositories: `open-reference/` (creatures)
and `pf1e-content/` (trait and racial trait titles). A kind without its snapshot is skipped, and
the summary says so. The files are untrusted data and are only parsed.
"""

import argparse
import collections
import csv
import difflib
import hashlib
import io
import json
import re
import subprocess
import sys
import tomllib
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
KNOWN = Path(__file__).with_name("cross-check-known.tsv")
COLUMNS = ("id", "field", "corpus", "witness", "witnesses", "print", "book", "page", "action",
           "class", "title", "match")
SHEETS, PSRD, FOUNDRY = "community sheets", "PSRD data", "Foundry module"
KINDS = {"spell": "spells.csv", "feat": "feats.csv", "item": "magicitems.csv",
         "affliction": "afflictions.csv", "creature": "open-reference",
         "trait": "pf1e-content/src/packs/pf-traits",
         "racial_trait": "pf1e-content/src/packs/pf-racial-traits"}
WITNESSES = {"creature": PSRD, "trait": FOUNDRY, "racial_trait": FOUNDRY}

# Classes of a difference (docs/cross-checking.md). Format-only and coverage differences are
# counted in the summary and not written as rows.
FORMAT = "format only"
COVERAGE = "coverage"
CONFLICT = "value conflict"
TYPO = "corpus typo"
DEFECT = "witness defect"
TITLE = "title conflict"
VARIES = "corpus varies"
EMPTY = "missing in corpus"
DISMISS = "dismissible marker"
WORDING = "wording"
SILENT = (FORMAT, COVERAGE)

SHEET_CLASSES = {
    "sor": "Sorcerer", "wiz": "Wizard", "cleric": "Cleric", "druid": "Druid", "ranger": "Ranger",
    "bard": "Bard", "paladin": "Paladin", "alchemist": "Alchemist", "summoner": "Summoner",
    "witch": "Witch", "inquisitor": "Inquisitor", "oracle": "Oracle",
    "antipaladin": "Antipaladin", "magus": "Magus", "adept": "Adept",
    "bloodrager": "Bloodrager", "shaman": "Shaman", "psychic": "Psychic", "medium": "Medium",
    "mesmerist": "Mesmerist", "occultist": "Occultist", "spiritualist": "Spiritualist",
    "skald": "Skald", "investigator": "Investigator", "hunter": "Hunter",
    "summoner_unchained": "Unchained Summoner",
}
# Boolean sheet columns that name a feat type the `type` column leaves out.
SHEET_TYPE_FLAGS = (
    "teamwork", "critical", "grit", "style", "performance", "panache", "betrayal", "targeting",
    "esoteric", "stare", "weapon_mastery", "item_mastery", "armor_mastery", "shield_mastery",
    "blood_hex", "trick",
)
SOURCE_ALIASES = {"pfrpg core": "core-rulebook", "apg": "advanced-players-guide"}

# --- names ---------------------------------------------------------------------------------

BRACKET = re.compile(r"\s*[\(\[]([^)\]]*)[\)\]]")


def norm(text):
    """Normalised title: ASCII, lower case, no punctuation."""
    text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode().lower()
    text = text.replace("&amp;", "and").replace("&", "and").replace("'", "")
    return " ".join(re.sub(r"[^a-z0-9]+", " ", text).split())


def bag(text):
    """Word set: `X, Greater` meets `Greater X`."""
    return " ".join(sorted(norm(text).split()))


def unbracketed(text):
    return bag(BRACKET.sub("", text))


def squeezed(text):
    """A witness defect, `Deepbreath` or `Leapf Rog`: the title without spaces."""
    return norm(text).replace(" ", "")


def brackets(text):
    return " ".join(sorted(norm(found) for found in BRACKET.findall(text)))


MYTHIC_SUFFIX = re.compile(r"(,\s*mythic|\s*\(mythic\))\s*$", re.I)


class Name:
    """A title with its mythic flag; the mythic form of a feat is another entry."""

    def __init__(self, title, mythic=False):
        stripped = MYTHIC_SUFFIX.sub("", title)
        self.mythic = mythic or stripped != title
        self.title = title
        self.keys = tuple((self.mythic, key(stripped)) for key in (norm, bag, unbracketed, squeezed))
        self.brackets = brackets(stripped)


PASSES = ("title", "word set", "without brackets", "without spaces")


def match(rows, entries):
    """Match witness rows to corpus entries: three passes, then one for lost spaces.

    `rows` and `entries` are dicts with `name` (a Name); rows may hold `source` (a publication
    id). Returns ({row index: (entry index, pass)}, {row index: [candidate ids]}). A row with
    several candidates is ambiguous and is not guessed; only two facts narrow the candidates:
    a `revision` entry is a later form, and the row's source book.
    """
    indexes = [collections.defaultdict(list) for _ in PASSES]
    for number, entry in enumerate(entries):
        for index, key in zip(indexes, entry["name"].keys):
            index[key].append(number)
    matched, ambiguous, claimed = {}, {}, set()
    for level, pass_name in enumerate(PASSES):
        tentative = collections.defaultdict(list)
        for row_number, row in enumerate(rows):
            if row_number in matched or row_number in ambiguous:
                continue
            found = [n for n in indexes[level].get(row["name"].keys[level], []) if n not in claimed]
            if level == 2:
                # Two different bracket texts name two different things.
                mine = row["name"].brackets
                found = [n for n in found
                         if not (mine and entries[n]["name"].brackets
                                 and mine != entries[n]["name"].brackets)]
            if len(found) > 1:
                originals = [n for n in found if not entries[n].get("revision")]
                found = originals or found
            if len(found) > 1 and row.get("source"):
                in_book = [n for n in found if row["source"] in entries[n].get("source_ids", ())]
                found = in_book or found
            if len(found) > 1:
                ambiguous[row_number] = sorted(entries[n]["id"] for n in found)
            elif found:
                tentative[found[0]].append(row_number)
        for entry_number, claimants in tentative.items():
            claimed.add(entry_number)
            if len(claimants) == 1:
                matched[claimants[0]] = (entry_number, pass_name)
            else:
                for row_number in claimants:
                    ambiguous[row_number] = [entries[entry_number]["id"]]
    return matched, ambiguous


# --- value normalisers ----------------------------------------------------------------------

def plain(text):
    """Lower case, one kind of dash and apostrophe, single spaces, no closing full stop."""
    text = unicodedata.normalize("NFKC", text or "").lower()
    text = re.sub("[‐-―−]", "-", text)
    text = text.replace("’", "'").replace("‘", "'").replace("×", "x")
    text = " ".join(text.split())
    return text.rstrip(" .;,")


SEE_NOTE = re.compile(r"\s*[;,]?\s*\(?\bsee (text|below)\b\)?\s*$")


def units(text):
    """Unit spellings that differ between the corpus and the sheets."""
    text = plain(text)
    for pattern, replacement in (
            (r"\s*(\+|\bplus\b)\s*", " + "), (r"(\d)(ft\b|feet\b)", r"\1 \2"),
            (r"\bcaster levels?\b", "level"),
            (r"\bminutes?\b|\bmins?\b\.?", "min"), (r"\brounds?\b|\brds?\b\.?", "round"),
            (r"\bhours?\b|\bhrs?\b\.?", "hour"), (r"\bdays?\b", "day"),
            (r"\bfeet\b|\bfoot\b|\bft\b\.?", "ft"), (r"\bmiles?\b", "mile"),
            (r"\blevels\b|\blvls?\b\.?", "level"), (r"\bper\b", "/"),
            (r"\s*/\s*", "/"), (r"(\d)\s*-\s*(ft|mile)\b", r"\1 \2"), (r"(\d),(\d{3})", r"\1\2"),
            (r"//+", "/"), (r"^(\d+)/(round|min)\b", r"\1 \2"), (r"\bft\.? level\b", "ft/level")):
        text = re.sub(pattern, replacement, text)
    return text.strip(" .;,")


def full_round(text):
    return re.sub(r"\bfull[- ]round\b(?! action)", "full-round action", text)


def casting_time(text):
    text = SEE_NOTE.sub("", units(text)).removeprefix("casting time ")
    text = full_round(text)
    text = re.sub(r"^(full-round|full round|standard|swift|immediate)\b", r"1 \1", text)
    text = re.sub(r"^(1 (standard|swift|immediate))$", r"\1 action", text)
    return re.sub(r"\b(standard|swift|immediate|full-round|full round|move|free) actions?\b",
                  lambda m: m.group(1).replace(" ", "-") + " action", text).strip(" .;,")


def spell_range(text):
    text = re.sub(r"^short(?= \()", "close", units(text))
    return SEE_NOTE.sub("", text).strip(" .;,")


def duration(text):
    """(text without the dismissible marker and see-text note, dismissible)."""
    text = full_round(units(text))
    dismissible = bool(re.search(r"\(d\)|\[d\]", text))
    text = re.sub(r"\s*[\(\[]d[\)\]]", "", text)
    return SEE_NOTE.sub("", text).strip(" .;,"), dismissible


def outcome(text):
    """Saving throw or spell resistance: the words, with the notes in any bracket layout."""
    text = SEE_NOTE.sub("", units(text))
    text = re.sub(r"\bfort\b\.?", "fortitude", text).replace(";", ",")
    notes = []
    for found in re.findall(r"\(([^()]*)\)", text):
        notes += [part.strip() for part in re.split(r"[,;]", found) if part.strip()]
    text = re.sub(r"\([^()]*\)", " ", text)
    text = " ".join(re.sub(r"\s*,\s*", ", ", text).split()).strip(" ,")
    notes = sorted(set(n for n in notes if n not in ("see text", "see below")))
    return text + (" [" + ", ".join(notes) + "]" if notes else "")


COMPONENT = re.compile(r"\b(m/df|f/df|df/m|df/f|df|v|s|m|f|xp)\b")


def saving_throw(text):
    """`no` and `none` say the same."""
    return re.sub(r"^no\b", "none", outcome(text))


def spell_resistance(text):
    """`none` and `no` say the same."""
    return re.sub(r"^none\b", "no", outcome(text))


def components(text):
    """(component letters, gp amounts in the material notes). Material prose is not compared."""
    text = plain(text)
    notes = re.findall(r"\(.*?\)", text)
    letters = re.sub(r"\s*/\s*", "/", re.sub(r"\(.*?\)|\(.*$", " ", text))
    letters = re.sub(r"\b(df or m|m or df)\b", "m/df", letters)
    found = sorted({{"df/m": "m/df", "df/f": "f/df"}.get(c, c) for c in COMPONENT.findall(letters)})
    costs = sorted(int(n.replace(",", ""))
                   for note in notes for n in re.findall(r"(\d[\d,]*)\s*gp", note))
    return found, costs


def squash(text):
    """For typo detection: letters and digits only."""
    return re.sub(r"[^a-z0-9]+", " ", plain(text)).split()


def text_class(corpus, witness, vocabulary):
    """Sort an unequal text pair: a typo is a near-identical word that only one side knows."""
    if witness.count("(") != witness.count(")") or witness == "?":
        return DEFECT
    a, b = squash(corpus), squash(witness)
    if "".join(a) == "".join(b):
        return FORMAT
    changes = [op for op in difflib.SequenceMatcher(a=a, b=b, autojunk=False).get_opcodes()
               if op[0] != "equal"]
    if len(changes) == 1 and re.findall(r"\d+", corpus) == re.findall(r"\d+", witness):
        _, i1, i2, j1, j2 = changes[0]
        mine, theirs = "".join(a[i1:i2]), "".join(b[j1:j2])
        if mine and theirs and difflib.SequenceMatcher(a=mine, b=theirs).ratio() >= 0.75:
            seen = lambda words: min((vocabulary[w] for w in words), default=0)
            if seen(a[i1:i2]) <= 1 < seen(b[j1:j2]):
                return TYPO
            if seen(b[j1:j2]) <= 1 < seen(a[i1:i2]):
                return DEFECT
    return CONFLICT


# --- item values ----------------------------------------------------------------------------

def split_top(text):
    """Split at commas and semicolons outside brackets, not at thousands separators."""
    parts, depth, current = [], 0, ""
    for position, char in enumerate(text):
        depth += char in "([" or -(char in ")]")
        if depth == 0 and char in ",;" and not re.match(r"\d{3}\b", text[position + 1:]):
            parts.append(current)
            current = ""
        else:
            current += char
    return [p.strip() for p in parts + [current] if p.strip()]


def variants(value):
    """`1,000 gp (+1), 4,000 gp (+2)` -> [(value, label)]; None when it is not such a list."""
    # `5,250 gp (normal) 12,250 gp (greater)` has no comma between its parts.
    parts = split_top(re.sub(r"\) (?=\d)", "), ", value))
    found = [re.fullmatch(r"(.*?)\s*\((.*)\)\.?", part) for part in parts]
    if len(parts) < 2 or not all(found):
        return None
    # Some entries write `ogre (39,165 gp)` instead of `39,165 gp (ogre)`.
    return [(m.group(2), m.group(1)) if re.fullmatch(r"[\d,.]+ (gp|lbs?\.?)", m.group(2))
            else (m.group(1), m.group(2)) for m in found]


def title_variant(title, listed):
    """The list value that the entry title names, else None."""
    wanted = brackets(title)
    if not wanted:
        plus = re.search(r"\+\d+", title)
        wanted = norm(plus.group()) if plus else ""
    if not wanted:
        return None
    for exact in (True, False):
        for value, label in listed:
            found = norm(label)
            if found == wanted or (not exact and found.startswith(wanted + " ")):
                return value
    return None


NONE = ("", "-", "none", "0", "0 gp")


def money(text):
    text = plain(text).replace(",", "")
    text = re.sub(r"(\d)\s*(gp|sp|cp)\b", r"\1 \2", text)
    text = re.sub(r"\s*\*+$", "", text).replace("gp gp", "gp")
    text = re.sub(r"^(\d+)$", r"\1 gp", text) if text != "0" else text
    return "none" if text in NONE else text


def weight(text):
    text = plain(text).replace(",", "")
    text = re.sub(r"\blbs?\b\.?|\bpounds?\b", "lb", text).strip(" .")
    text = re.sub(r"(\d+)[ -]1/2", r"\1.5", text)
    text = re.sub(r"(?<![\d.])1/2", "0.5", text)
    text = re.sub(r"(\d+)\.0\b", r"\1", text).strip()
    text = re.sub(r"\s*lb$", "", text)
    return "none" if text in NONE else text


def caster_level(text):
    text = plain(text)
    text = re.sub(r"\b(\d+)\s*(st|nd|rd|th)\b", r"\1", text)
    return "none" if text in NONE else text


def slot(text):
    text = plain(text)
    words = {"shoulder": "shoulders", "wrist": "wrists", "hand": "hands", "foot": "feet",
             "eye": "eyes", "rings": "ring"}
    text = " ".join(words.get(word, word) for word in text.split())
    return "none" if text in NONE else text


def aura(text):
    text = plain(text).replace("(", " ").replace(")", " ")
    text = re.sub(r"\bno aura\b.*", "none", text)
    text = re.sub(r"\baura\b|\bschools\b", " ", text)
    text = re.sub(r"\bvarious\b", "varies", text)
    text = re.sub(r"\band\b|&|[,;/]", " ", text)
    return "none" if text.strip() in NONE else " ".join(sorted(text.split()))


ITEM_FIELDS = (("price", "Price", money), ("cost", "Cost", money), ("caster_level", "CL", caster_level),
               ("slot", "Slot", slot), ("aura", "Aura", aura), ("weight", "Weight", weight))


def aura_variant(title, value):
    """`faint (minor) or moderate (major) illusion` on the entry titled `(Minor)`."""
    found = re.fullmatch(r"(\w+) \((\w+)\) or (\w+) \((\w+)\) (.+)", value)
    if found:
        wanted = brackets(title)
        for strength, label in ((found[1], found[2]), (found[3], found[4])):
            if norm(label) == wanted:
                return f"{strength} {found[5]}"
    return value


def body_cost(entry):
    """The construction cost: a `Cost:` stat line in the body, or the item attribute."""
    found = re.findall(r"^\**Cost:?\**\s+(.+?)\\?$", entry["body"], re.M)
    if not found:
        found = [a["value"] for a in entry["fields"].get("attributes", [])
                 if a["label"] in ("Construction: Cost", "Construction Requirements: Cost")]
    values = sorted({f.strip() for f in found})
    return values[0] if len(values) == 1 else ""


# --- comparisons ----------------------------------------------------------------------------

class Report:
    """Candidate rows and per-field, per-class counts of one kind."""

    def __init__(self, known, witness=SHEETS):
        self.rows, self.known, self.witness_name = [], known, witness
        self.counts = collections.Counter()
        self.used = set()

    def add(self, entry, field, corpus, witness, cls, how):
        if cls is None:
            return
        key = (entry["id"], field, clean(corpus))
        if cls not in SILENT and key in self.known:
            self.used.add(key)
            self.counts[field, "known difference"] += 1
            return
        self.counts[field, cls] += 1
        if cls not in SILENT:
            self.rows.append({
                "id": entry["id"], "field": field, "corpus": clean(corpus),
                "witness": clean(witness), "witnesses": self.witness_name, "print": "",
                "book": entry["book"], "page": entry["page"], "action": "", "class": cls,
                "title": entry["name"].title, "match": how})


def clean(value):
    return " ".join(str(value).split())


def compare_value(report, entry, field, corpus, witness, normalise, how, vocabulary=None):
    """One typed field: equal raw, equal normalised, one side empty, or different."""
    corpus, witness = clean(corpus), clean(witness)
    if corpus == witness:
        return
    if not witness:
        report.add(entry, field, corpus, witness, COVERAGE, how)
    elif normalise(corpus) == normalise(witness):
        report.add(entry, field, corpus, witness, FORMAT, how)
    elif not corpus:
        report.add(entry, field, corpus, witness, EMPTY, how)
    else:
        cls = text_class(corpus, witness, vocabulary if vocabulary is not None else
                         collections.Counter())
        # A normaliser saw a difference, so squashed equality must not hide it.
        report.add(entry, field, corpus, witness, CONFLICT if cls == FORMAT else cls, how)


# The three range formulas the rules fix. A sheet cell that changes one is a sheet slip.
STANDARD_RANGES = ("close (25 ft + 5 ft/2 level)", "medium (100 ft + 10 ft/level)",
                   "long (400 ft + 40 ft/level)")


def compare_spells(report, pairs, vocabularies, _context):
    fields = (("school", "school", plain), ("casting_time", "casting_time", casting_time),
              ("range", "range", spell_range), ("saving_throw", "saving_throw", saving_throw),
              ("spell_resistance", "spell_resistance", spell_resistance))
    for row, entry, how in pairs:
        data, values = row["data"], entry["fields"]
        for field, column, normalise in fields:
            if field == "range":
                mine, theirs = (spell_range(values.get(field, "")), spell_range(data.get(column, "")))
                if mine in STANDARD_RANGES and mine != theirs \
                        and theirs.startswith(mine.split(" (")[0] + " ("):
                    report.add(entry, field, values[field], data[column], DEFECT, how)
                    continue
            compare_value(report, entry, field, values.get(field, ""), data.get(column, ""),
                          normalise, how, vocabularies[field])
        # Components: compare the letters and the gp amounts.
        mine, theirs = clean(values.get("components", "")), clean(data.get("components", ""))
        if mine != theirs:
            if not theirs:
                cls = COVERAGE
            elif components(mine) == components(theirs):
                cls = text_class(mine, theirs, vocabularies["components"])
                # A material note that differs in wording is free prose; a typo is not.
                cls = TYPO if cls == TYPO else FORMAT
            else:
                cls = CONFLICT if mine else EMPTY
            report.add(entry, "components", mine, theirs, cls, how)
        # Duration: the dismissible marker is its own difference.
        mine, theirs = clean(values.get("duration", "")), clean(data.get("duration", ""))
        dismissible = data.get("dismissible") == "1"
        if mine != theirs or (dismissible and mine and not duration(mine)[1]):
            (my_text, my_d), (their_text, their_d) = duration(mine), duration(theirs)
            their_d = their_d or dismissible
            if not theirs:
                report.add(entry, "duration", mine, theirs, COVERAGE, how)
            elif my_text != their_text:
                compare_value(report, entry, "duration", mine, theirs,
                              lambda v: duration(v)[0], how, vocabularies["duration"])
            else:
                report.add(entry, "duration", mine, theirs,
                           DISMISS if my_d != their_d else FORMAT, how)
        levels = {level["class"]: level["level"] for level in values.get("levels", [])}
        for column, name in SHEET_CLASSES.items():
            theirs = data.get(column, "")
            theirs = "" if theirs in ("", "NULL") else theirs
            mine = str(levels.get(name, ""))
            if mine == theirs:
                continue
            cls = COVERAGE if not theirs else EMPTY if not mine else CONFLICT
            report.add(entry, "levels." + name.lower(), mine, theirs, cls, how)


def type_set(values):
    """Feat types as a set; `General` is the absence of a type."""
    found = set()
    for value in values:
        value = norm(value).removesuffix(" feat")
        if value and value not in ("general",):
            found.add(value)
    return found


def sheet_types(data):
    values = [part for part in re.split(r"[,;]", data.get("type", "")) if part.strip()]
    # A stray sentence in the type column is not a type.
    values = [v for v in values if len(norm(v).split()) <= 3]
    values += [flag.replace("_", " ") for flag in SHEET_TYPE_FLAGS if data.get(flag) == "1"]
    return type_set(values)


# Book tags the sheet glues to a feat name (`Whip MasteryUC`), and footnote stars.
SHEET_TAG = re.compile(r"(?<=[a-z)*])(?:APG|ACG|ARG|UCA|UC|UM|UI|OA|ISWG|ISM|ISG|TG|POP)\b|\*")
LINK = re.compile(r"\[([^\]]*)\]\([^)]*\)")
# `(Pathfinder ...)` or `(Some Book Title 46)`.
CITATION = re.compile(r"\s*\((?:Pathfinder[^()]*|(?:all of which )?[A-Z][^()]*\s\d+)\)")
ABILITIES = {"strength": "str", "dexterity": "dex", "constitution": "con",
             "intelligence": "int", "wisdom": "wis", "charisma": "cha"}


def sheet_layout(mine, theirs):
    """The sheets add book citations and drop the `(oracle)` after a background's name."""
    theirs = CITATION.sub("", SHEET_TAG.sub("", theirs))
    mine = LINK.sub(r"\1", mine)
    if "background" in mine and "(" not in theirs:
        mine = re.sub(r"\s*\([^()]*\)", "", mine)
    return mine, theirs


def prerequisite_clauses(text):
    text = units(LINK.sub(r"\1", SHEET_TAG.sub("", text)))
    text = re.sub(r"\b(%s) (?=\d)" % "|".join(ABILITIES), lambda m: ABILITIES[m[1]] + " ", text)
    text = text.replace("base attack bonus", "bab")
    text = re.sub(r"\b(class features?|the|a|an)\b", " ", text)
    text = re.sub(r"\b(\d+)(st|nd|rd|th)[- ]level\b", r"level \1", text)
    text = re.sub(r"\b(\d+)(st|nd|rd|th)\b", r"\1", text)
    clauses = [" ".join(part.split()).strip(" .") for part in re.split(r"[,;]|\. ", text)]
    return sorted(c for c in clauses if c)


def prerequisite_class(mine, theirs, vocabulary):
    """Typo, then value conflict when numbers or clause names differ, else wording."""
    if not mine:
        return EMPTY
    mine, theirs = sheet_layout(mine, theirs)
    a, b = prerequisite_clauses(mine), prerequisite_clauses(theirs)
    words = lambda clauses: sorted(re.findall(r"[a-z0-9]+", " ".join(clauses)))
    if a == b:
        return FORMAT
    if words(a) == words(b):
        return FORMAT
    cls = text_class(mine, theirs, vocabulary)
    if cls in (TYPO, DEFECT, FORMAT):
        return cls
    if re.findall(r"\d+", " ".join(a)) != re.findall(r"\d+", " ".join(b)):
        return CONFLICT
    extra = set(words(a)) ^ set(words(b))
    filler = {"or", "and", "of", "with", "to", "in", "as", "ability", "rank", "ranks", "level",
              "have", "must", "be", "able", "at", "least", "any", "one"}
    return WORDING if extra <= filler else CONFLICT


def prerequisite_targets(entry):
    """Feat ids the entry lists: `prerequisite_feats` and prerequisite relations."""
    targets = list(entry["fields"].get("prerequisite_feats", []))
    targets += [r["target"] for r in entry["relations"] if r["kind"] == "prerequisite"]
    return list(dict.fromkeys(targets))


def closure(targets, by_id):
    """Every feat reached through the prerequisites of the listed feats."""
    found, queue = set(), list(targets)
    while queue:
        target = queue.pop()
        if target in by_id and target not in found:
            found.add(target)
            queue += prerequisite_targets(by_id[target])
    return found


def compare_feats(report, pairs, vocabularies, context):
    by_id = {e["id"]: e for e in context["feats"]}
    feat_titles = {key: e["name"].title for key, e in by_id.items()}
    # A type that the sheets never state cannot be compared.
    stated = set().union(*[sheet_types(row["data"]) for row, _, _ in pairs])
    key = lambda title: bag(BRACKET.sub("", MYTHIC_SUFFIX.sub("", title)))
    for row, entry, how in pairs:
        data, values = row["data"], entry["fields"]
        mine = type_set(values.get("feat_types", []))
        theirs = sheet_types(data)
        if mine - stated:
            report.add(entry, "feat_types", ", ".join(sorted(mine - stated)), "", COVERAGE, how)
            mine &= stated
        if row["name"].mythic:
            mine.discard("mythic")
            theirs.discard("mythic")
        if mine != theirs:
            # `General` is the sheets' default, so a row without a type says nothing.
            cls = CONFLICT if mine and theirs else EMPTY if theirs else COVERAGE
            report.add(entry, "feat_types", ", ".join(sorted(mine)), ", ".join(sorted(theirs)),
                       cls, how)
        mine = clean(values.get("prerequisites", ""))
        theirs = clean(data.get("prerequisites", ""))
        if mine != theirs:
            cls = (COVERAGE if not theirs else
                   prerequisite_class(mine, theirs, vocabularies["prerequisites"]))
            report.add(entry, "prerequisites", mine, theirs, cls, how)
        targets = prerequisite_targets(entry)
        mine = {key(feat_titles[t]) for t in targets if t in feat_titles}
        theirs = {key(part) for part in re.split(r"[,|]", SHEET_TAG.sub(
                  "", data.get("prerequisite_feats", ""))) if part.strip()}
        # The base feat of a mythic feat is implied by its `addon` relation.
        if row["name"].mythic:
            theirs.discard(key(entry["name"].title))
        if mine != theirs:
            titles = ", ".join(sorted(feat_titles[t] for t in targets if t in feat_titles))
            cls = COVERAGE if not theirs else EMPTY if not mine else CONFLICT
            # The sheet also lists the prerequisites of the prerequisites.
            if theirs and not mine - theirs and theirs - mine <= {
                    key(feat_titles[t]) for t in closure(targets, by_id) if t in feat_titles}:
                cls = FORMAT
            # Words the sheet lists as feats and the corpus entry names only in its text.
            if theirs and all(name and set(name.split()) <= set(squash(
                    values.get("prerequisites", ""))) for name in theirs - mine) \
                    and not mine - theirs:
                cls = EMPTY
            report.add(entry, "prerequisite_feats", titles,
                       clean(data.get("prerequisite_feats", "")), cls, how)


def compare_items(report, pairs, vocabularies, _context):
    for row, entry, how in pairs:
        data, values = row["data"], entry["fields"]
        for field, column, normalise in ITEM_FIELDS:
            mine = clean(body_cost(entry) if field == "cost" else values.get(field, ""))
            theirs = clean(data.get(column, ""))
            if field == "aura":
                mine = aura_variant(entry["name"].title, mine)
            listed = variants(mine) if mine else None
            if listed:
                chosen = title_variant(entry["name"].title, listed)
                if chosen is not None:
                    mine = chosen
                elif theirs and normalise(theirs) in [normalise(v) for v, _ in listed]:
                    report.add(entry, field, mine, theirs, COVERAGE, how)
                    continue
            if mine.lower() == "varies" and theirs and normalise(theirs) != "varies":
                report.add(entry, field, mine, theirs, VARIES, how)
                continue
            if field == "cost" and not mine:
                report.add(entry, field, mine, theirs, COVERAGE if theirs else None, how)
                continue
            compare_value(report, entry, field, mine, theirs, normalise, how, vocabularies[field])


# `Save: ...` in a stat block, or `**Save:** ...` on a poison item.
AFFLICTION_LINE = re.compile(
    r"^\**(Type|Contracted|Save|Save DC|Fortitude DC|Onset|Frequency|Cure):?\**:?\s+(.+?)\\?$", re.M)
DELIVERY = ("contact", "ingested", "inhaled", "injury")
AFFLICTION_TYPES = ("poison", "disease", "curse")


def affliction_values(body):
    """The printed rows of an affliction: the first value of each label."""
    found = {}
    # A wrapped paragraph is one line up to each hard break.
    body = re.sub(r"^\*\*.+?(?=\n\n|\Z)", lambda m: re.sub(r"(?<!\\)\n", " ", m[0]), body,
                  flags=re.M | re.S)
    # `**Type** poison; **Save** Fortitude DC 13`: one line can hold several values.
    body = re.sub(r";\s*(?=\*\*(?:Save|Onset|Frequency|Cure|Effect)\b)", "\n", body)
    for label, value in AFFLICTION_LINE.findall(body):
        found.setdefault(label.lower(), LINK.sub(r"\1", value).strip())
    if "save" not in found:
        if "fortitude dc" in found:
            found["save"] = "Fortitude DC " + found["fortitude dc"]
        elif "save dc" in found:
            found["save"] = "DC " + found["save dc"]
    return found


def delivery(text):
    """The ways of contact that a type names, in any layout."""
    return " or ".join(word for word in DELIVERY if re.search(rf"\b{word}\b", plain(text)))


def affliction_type(text):
    return " ".join(word for word in AFFLICTION_TYPES if re.search(rf"\b{word}\b", plain(text)))


def affliction_save(text):
    """`fortitude dc 17` for each save; what a save does and other notes are prose."""
    text = re.sub(r"\bfort\b\.?", "fortitude", plain(text))
    text = re.sub(r"\bref\b\.?", "reflex", text)
    found = re.findall(r"\b(?:(fortitude|reflex|will)\s+)?(?:save\s+)?dc\s*(\d+)", text)
    saves, last = [], ""
    for ability, number in found:
        last = ability or last  # `Fortitude DC 12 (negates; DC 20 to avoid effects)`
        saves.append(f"{last} dc {number}".strip())
    return ", ".join(saves) or text


def cure(text):
    """`2 consecutive saves`; a sentence after the first full stop is prose."""
    text = SEE_NOTE.sub("", plain(re.split(r"\.\s", text or "")[0]))
    return re.sub(r"\bsaves?\b", "save", text)


def frequency(text):
    """`Once per round` is `1/round`."""
    text = re.sub(r"\bfor(?=\d)", "for ", plain(text))
    return units(re.sub(r"^once per (\d*)", r"1/\1", text))


def compare_afflictions(report, pairs, vocabularies, _context):
    """The sheet writes `-` for a value it does not state."""
    for row, entry, how in pairs:
        data, values = row["data"], affliction_values(entry["body"])
        kind = " ".join((values.get("type", ""), values.get("contracted", "")))
        for field, normalise in (("type", affliction_type), ("delivery", delivery)):
            mine, theirs = normalise(kind), normalise(data.get("type", ""))
            if mine != theirs:
                report.add(entry, field, mine, theirs,
                           COVERAGE if not theirs else EMPTY if not mine else CONFLICT, how)
        for field, normalise in (("save", affliction_save), ("onset", units),
                                 ("frequency", frequency), ("cure", cure)):
            theirs = data.get(field, "")
            theirs = "" if plain(theirs) in ("-", "none", "") else theirs
            if len(theirs) > 40 and clean(values.get(field, "")) != clean(theirs) \
                    and plain(values.get(field, "")).startswith(plain(theirs)):
                report.add(entry, field, values[field], theirs, DEFECT, how)  # a cut-off cell
                continue
            compare_value(report, entry, field, values.get(field, ""), theirs, normalise, how)


ALIGNMENTS = {"L": "lawful", "N": "neutral", "C": "chaotic", "G": "good", "E": "evil"}
SIZES = "Fine|Diminutive|Tiny|Small|Medium|Large|Huge|Gargantuan|Colossal"
CREATURE_TYPES = ("aberration", "animal", "construct", "dragon", "fey", "magical beast",
                  "monstrous humanoid", "humanoid", "ooze", "outsider", "plant", "undead", "vermin")
# The line above an NPC's stat block: `LG Medium humanoid (elf)`.
NPC_LINE = re.compile(rf"^(LG|NG|CG|LN|N|CN|LE|NE|CE) ({SIZES}) ([a-z]+(?: [a-z]+)?)", re.M)


def alignment(text):
    """`CE` and `chaotic evil`; a note such as `(but see below)` stays."""
    return re.sub(r"\b[LNC]?[GNE]\b|\b[LC]N\b",
                  lambda m: " ".join(ALIGNMENTS[letter] for letter in m[0]), text or "").lower()


def creature_size(text):
    """`Large (10 ft.)`: the space is another value."""
    return plain(re.sub(r"\s*\(.*", "", text or ""))


# `Dragon, Primal, Brine, Adult` is `Adult Brine Dragon`.
DRAGON = re.compile(r"Dragon, (?:Primal|Imperial), (.+), (\w+)")


def challenge(text):
    """`&mdash` is the witness's dash: the creature has no CR of its own."""
    text = plain(text).replace("&mdash", "-")
    return "" if text in ("-", "") else text


def creature_values(entry):
    """The typed fields, else the line above the stat block of an NPC."""
    values = {key: entry["fields"].get(key, "") for key in
              ("cr", "creature_type", "size", "alignment")}
    line = NPC_LINE.search(LINK.sub(r"\1", entry["body"]))
    if line:
        kind = next((t for t in CREATURE_TYPES if line[3].startswith(t)), "")
        for key, value in (("alignment", alignment(line[1])), ("size", line[2]),
                           ("creature_type", kind)):
            values[key] = values[key] or value
    return values


def compare_creatures(report, pairs, _vocabularies, _context):
    for row, entry, how in pairs:
        values = creature_values(entry)
        for field, column, normalise in (("cr", "cr", challenge), ("creature_type", "type", plain),
                                         ("size", "size", creature_size),
                                         ("alignment", "alignment", alignment)):
            theirs = row["data"].get(column) or ""
            if field == "alignment" and re.fullmatch(r"[A-Z][a-z]+", theirs):
                report.add(entry, field, values[field], theirs, DEFECT, how)
                continue
            compare_value(report, entry, field, values[field],
                          theirs if normalise(theirs) else "", normalise, how)


def titles_only(_report, _pairs, _vocabularies, _context):
    """The kind is compared by name."""


COMPARE = {"spell": compare_spells, "feat": compare_feats, "item": compare_items,
           "affliction": compare_afflictions, "creature": compare_creatures,
           "trait": titles_only, "racial_trait": titles_only}


# --- input ----------------------------------------------------------------------------------

def read_corpus(directory):
    publications = {}
    with open(directory / "publications.toml", "rb") as handle:
        for publication in tomllib.load(handle)["publication"]:
            publications[publication["id"]] = publication["title"]
    entries = collections.defaultdict(list)
    for path in sorted((directory / "entries").rglob("*.md")):
        head, _, body = path.read_text(encoding="utf-8")[4:].partition("\n+++\n")
        data = tomllib.loads(head)
        if data["kind"] not in KINDS and data["kind"] != "race":
            continue
        fields = data.get("fields", {})
        mythic = data["kind"] == "feat" and "Mythic" in fields.get("feat_types", [])
        sources = data.get("sources", [])
        entries[data["kind"]].append({
            "id": data["id"], "name": Name(data["title"], mythic), "fields": fields,
            "body": body, "source_ids": data.get("source_ids", []),
            "relations": data.get("relations", []),
            "revision": any(r["kind"] == "revision" for r in data.get("relations", [])),
            "parent": data.get("parent"), "tags": data.get("tags", []),
            "carried": {p["dataset"] for p in data.get("provenance", [])} == {"psrd-data"},
            "book": "; ".join(publications.get(s["publication"], s["publication"])
                              for s in sources),
            "page": "; ".join(s.get("page", "-") for s in sources)})
    return entries, publications


GENERIC_AFFLICTION = re.compile(r"(poison|disease|curse|venom)", re.I)


def affliction_name(title):
    """The sheet writes `Aranea Poison` where the corpus writes `Aranea Venom`."""
    return Name(re.sub(r"\bvenom\b", "poison", title, flags=re.I))


def affliction_entries(entries):
    """Affliction entries, and the poisons and drugs that the corpus files as items.

    A creature's `Poison (Ex)` takes the creature's name, as the sheet names it.
    """
    titles = {e["id"]: e["name"].title for e in entries["creature"]}
    found = []
    for entry in entries["affliction"]:
        title = entry["name"].title
        word = GENERIC_AFFLICTION.fullmatch(BRACKET.sub("", title).strip())
        if word and entry["parent"] in titles:
            title = f"{BRACKET.sub('', titles[entry['parent']])} {word[1]}"
        found.append(entry | {"name": affliction_name(title)})
    for entry in entries["item"]:
        if {"type", "save"} <= affliction_values(entry["body"]).keys():
            found.append(entry | {"name": affliction_name(entry["name"].title)})
    # The glossary copy of a poison gives way to the poison's own entry.
    own = {e["name"].keys[0] for e in found if not e["carried"]}
    return [e for e in found if not (e["carried"] and e["name"].keys[0] in own)]


# A racial trait on a race page: `**Fearless:** ...` or a heading.
RACE_LABEL = re.compile(r"^(?:\*\*([^*\n]+?):?\*\*:?(?=\s|\\|$)|#{2,6} (.+?)(?: \{#[^}]*\})?$)", re.M)


def racial_trait_name(title, races):
    """Without `(Ex)` or the race in brackets: the race is the group."""
    return Name(BRACKET.sub(lambda m: "" if norm(m[1]) in {"ex", "su", "sp", *races} else m[0],
                            title))


def racial_trait_entries(entries):
    """Racial trait entries, and the labels on the race pages, grouped by race.

    One entry stands for a trait of a race: only its name is compared.
    """
    races = {norm(e["name"].title): e for e in entries["race"]}
    found = []
    for entry in entries["racial_trait"]:
        parts = [r["target"] for r in entry["relations"] if r["kind"] == "part"]
        groups = {race for race, page in races.items() if page["id"] in parts}
        groups |= {norm(tag) for tag in entry["tags"]} & set(races)
        found.append(entry | {"groups": groups})
    for race, entry in races.items():
        for label in dict.fromkeys(a or b for a, b in RACE_LABEL.findall(entry["body"])):
            found.append(entry | {"name": Name(label), "groups": {race}})
    kept, seen = [], set()
    for entry in found:
        name = racial_trait_name(entry["name"].title, races)
        groups = {g for g in entry["groups"] if (g, name.keys[1]) not in seen}
        seen |= {(g, name.keys[1]) for g in groups}
        if groups:
            kept.append(entry | {"name": name, "groups": groups})
    return kept


def named_on_race_page(rows, missing, entries):
    """The missing racial traits whose name stands in the text of their race's page."""
    pages = {}
    for entry in entries["race"]:
        text = norm(LINK.sub(r"\1", entry["body"]))
        pages[norm(entry["name"].title)] = f" {text} "
    return [n for n in missing if any(f" {norm(BRACKET.sub('', rows[n]['name'].title))} "
                                      in pages.get(group, "") for group in rows[n]["groups"])]


def corpus_side(kind, entries):
    """The entries that a witness of this kind is compared with."""
    if kind == "affliction":
        return affliction_entries(entries)
    if kind == "racial_trait":
        return racial_trait_entries(entries)
    if kind == "creature":
        return [entry | {"groups": set(entry["source_ids"])} for entry in entries["creature"]]
    return entries[kind]


def read_sheet(path, kind, publications):
    """(rows, sha256). The sheet is untrusted: only its cells are read."""
    raw = path.read_bytes()
    csv.field_size_limit(10**8)
    reader = csv.DictReader(io.StringIO(raw.decode("utf-8-sig"), newline=""))
    by_title = {norm(title): key for key, title in publications.items()}
    rows = []
    for data in reader:
        data = {k: (v or "").strip() for k, v in data.items() if k is not None}
        title = data.get("Name" if kind == "item" else "name", "")
        if not title:
            continue
        source = norm(data.get("Source" if kind == "item" else "source", ""))
        mythic = kind == "feat" and "mythic" in data.get("type", "").lower()
        rows.append({"name": Name(title, mythic), "data": data,
                     "source": SOURCE_ALIASES.get(source, by_title.get(source))})
    return rows, hashlib.sha256(raw).hexdigest()


def read_open_reference(directory):
    """(creature rows, sha256 over the two files read, one after the other)."""
    meta = (directory / "docs/data/meta.json").read_bytes()
    books = json.loads(meta)
    path = directory / "docs/data" / books["version"] / "lists/creatures.json"
    raw = path.read_bytes()
    table = json.loads(raw)
    rows = []
    for values in table["rows"]:
        data = dict(zip(table["cols"], values))
        rows.append({"name": Name(DRAGON.sub(r"\2 \1 Dragon", data["name"])), "data": data,
                     "groups": {books["books"][data["book"]]["slug"]}})
    return rows, hashlib.sha256(meta + raw).hexdigest()


def read_foundry(directory, kind):
    """(rows, sha256 over the file names and file hashes). Only names and tags are read."""
    total, rows = hashlib.sha256(), []
    for path in sorted(directory.glob("*.json")):
        raw = path.read_bytes()
        total.update(f"{hashlib.sha256(raw).hexdigest()}  {path.name}\n".encode())
        data = json.loads(raw)
        row = {"name": Name(data["name"]), "data": {}}
        if kind == "racial_trait":
            tags = {norm(value) for tag in data["system"].get("tags", []) for value in tag}
            row["groups"] = tags - {"pfs"}
            row["name"] = racial_trait_name(data["name"], row["groups"])
        rows.append(row)
    return rows, total.hexdigest()


def read_witness(snapshots, kind, publications):
    path = snapshots / KINDS[kind]
    if kind == "creature":
        return read_open_reference(path)
    if kind in ("trait", "racial_trait"):
        return read_foundry(path, kind)
    rows, digest = read_sheet(path, kind, publications)
    if kind == "affliction":
        for row in rows:
            row["name"] = affliction_name(row["name"].title)
    return rows, digest


def tree_hash(directory):
    """The tree hash of sources/corpus.toml (`cargo xtask corpus-tree-hash`)."""
    files = sorted((p.relative_to(directory).as_posix().encode(), p)
                   for p in directory.rglob("*")
                   if p.is_file() and not p.is_symlink()
                   and ".git" not in p.relative_to(directory).parts)
    total = hashlib.sha256()
    for name, path in files:
        total.update(hashlib.sha256(path.read_bytes()).hexdigest().encode() + b"  " + name + b"\n")
    return total.hexdigest()


def corpus_commit(directory, tree):
    """The pinned commit when the tree is the pin, else the checkout's commit."""
    pin = ROOT / "sources/corpus.toml"
    if pin.is_file():
        with open(pin, "rb") as handle:
            data = tomllib.load(handle)
        if data.get("tree_sha256") == tree:
            return data["commit"]
    if (directory / ".git").exists():
        found = subprocess.run(["git", "-C", str(directory), "rev-parse", "HEAD"],
                               capture_output=True, text=True)
        if found.returncode == 0:
            return found.stdout.strip() + " (working tree may differ)"
    return "unknown"


def read_known(path):
    """{(id, field, corpus value)} of rows that print settled for the corpus."""
    known = set()
    if path and path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line or line.startswith("#") or line.startswith("id\t"):
                continue
            parts = line.split("\t")
            known.add((parts[0], parts[1], clean(parts[2])))
    return known


# --- run ------------------------------------------------------------------------------------

def vocabularies_of(entries, rows):
    """Word counts per field over both sides, to tell a typo from a rare word."""
    found = collections.defaultdict(collections.Counter)
    columns = {f: c for f, c, _ in ITEM_FIELDS}
    for field in ("school", "casting_time", "range", "saving_throw", "spell_resistance",
                  "components", "duration", "prerequisites", *columns):
        for entry in entries:
            found[field].update(squash(str(entry["fields"].get(field, ""))))
        for row in rows:
            found[field].update(squash(row["data"].get(columns.get(field, field), "")))
    return found


def title_conflicts(report, rows, entries, matched, ambiguous):
    """Near titles among the unmatched: a title conflict row. Returns the other unmatched rows."""
    taken = {entry for entry, _ in matched.values()}
    free = collections.defaultdict(list)
    for number, entry in enumerate(entries):
        if number not in taken:
            free[entry["name"].keys[0]].append(number)
    titles = collections.defaultdict(list)
    for mythic, key in sorted(free):
        titles[mythic].append(key)
    missing = []
    for number, row in enumerate(rows):
        if number in matched or number in ambiguous:
            continue
        mythic, key = row["name"].keys[0]
        near = difflib.get_close_matches(key, titles[mythic], 1, 0.9)
        # A different number or greater/lesser form is another entry, not a spelling.
        if near and marks(near[0]) == marks(key):
            entry = entries[free[mythic, near[0]][0]]
            report.add(entry, "title", entry["name"].title, row["name"].title, TITLE, "near title")
        else:
            missing.append(number)
    return missing


def marks(key):
    return sorted(w for w in key.split()
                  if w.isdigit() or w in ("greater", "lesser", "mass", "improved", "i", "ii", "iii",
                                          "iv", "v", "vi", "vii", "viii", "ix"))


def compare_names(report, rows, entries):
    """Match inside each group (a book, a race), or once when the kind has no groups.

    Returns ({row: (entry, pass)}, {row: [candidate ids]}, [missing rows]).
    """
    groups = sorted(set().union(*[row.get("groups", {None}) for row in rows], set()),
                    key=lambda group: group or "")
    matched, ambiguous = {}, {}
    # A row without a group (no race tag) has nowhere to match.
    missing = {n for n, row in enumerate(rows) if row.get("groups") == set()}
    for group in groups:
        my_rows = [n for n, row in enumerate(rows) if group in row.get("groups", {None})]
        my_entries = [n for n, entry in enumerate(entries)
                      if group is None or group in entry["groups"]]
        some_rows, some_entries = [rows[n] for n in my_rows], [entries[n] for n in my_entries]
        found, unclear = match(some_rows, some_entries)
        lost = title_conflicts(report, some_rows, some_entries, found, unclear)
        matched |= {my_rows[r]: (my_entries[e], how) for r, (e, how) in found.items()}
        ambiguous |= {my_rows[r]: ids for r, ids in unclear.items()}
        missing |= {my_rows[r] for r in lost}
    # A row in several groups is found when one group has it.
    missing -= matched.keys() | ambiguous.keys()
    return matched, ambiguous, sorted(missing)


def tsv(columns, rows):
    lines = ["\t".join(columns)]
    lines += ["\t".join(clean(row[c]) for c in columns) for row in rows]
    return "\n".join(lines) + "\n"


def write(path, text):
    path.write_text(text, encoding="utf-8", newline="\n")


def run(corpus, snapshots, output, kinds, known_path=KNOWN, absent=()):
    entries, publications = read_corpus(corpus)
    known = read_known(known_path)
    output.mkdir(parents=True, exist_ok=True)
    tree = tree_hash(corpus)
    inputs = [("corpus commit", corpus_commit(corpus, tree)), ("corpus tree sha256", tree)]
    summary, used = [], set()
    for kind in kinds:
        rows, digest = read_witness(snapshots, kind, publications)
        inputs.append((KINDS[kind] + " sha256", digest))
        report = Report(known, WITNESSES.get(kind, SHEETS))
        mine = corpus_side(kind, entries)
        matched, ambiguous, missing = compare_names(report, rows, mine)
        pairs = [(rows[r], mine[e], how) for r, (e, how) in sorted(matched.items())]
        # An entry that was imported from the PSRD data cannot be checked against it.
        compared = [p for p in pairs if not (kind == "creature" and p[1]["carried"])]
        mentioned = named_on_race_page(rows, missing, entries) if kind == "racial_trait" else []
        missing = [n for n in missing if n not in mentioned]
        COMPARE[kind](report, compared, vocabularies_of(mine, rows), {"feats": entries["feat"]})
        shown = lambda n: rows[n]["name"].title + (
            f" [{', '.join(sorted(rows[n]['groups']))}]" if rows[n].get("groups") else "")
        # The entries of the same base title help a reader: `Bastard (Kingmaker)`.
        bases = collections.defaultdict(set)
        for e in mine:
            bases[e["name"].keys[2]].add(e["id"])
        names = [{"name": shown(n), "class": "missing entry", "candidates": " ".join(sorted(
            bases.get(rows[n]["name"].keys[2], ())) if kind == "trait" else ())} for n in missing]
        names += [{"name": shown(n), "class": "ambiguous", "candidates": " ".join(ids)}
                  for n, ids in ambiguous.items()]
        names.sort(key=lambda r: (r["class"], r["name"], r["candidates"]))
        report.rows.sort(key=lambda r: (r["id"], r["field"], r["witness"]))
        write(output / f"{kind}.tsv", tsv(COLUMNS, report.rows))
        write(output / f"{kind}-names.tsv", tsv(("name", "class", "candidates"), names))
        used |= report.used
        passes = collections.Counter(how for _, how in matched.values())
        summary.append(f"\n[{kind}]")
        summary.append(f"witness rows\t{len(rows)}")
        summary.append(f"corpus entries\t{len(mine)}")
        summary += [f"matched by {name}\t{passes[name]}" for name in PASSES]
        if len(compared) < len(pairs):
            summary.append("not compared, imported from this witness\t"
                           f"{len(pairs) - len(compared)}")
        if mentioned:
            summary.append(f"named in the text of the race page\t{len(mentioned)}")
        summary.append(f"ambiguous\t{len(ambiguous)}")
        summary.append(f"missing entry\t{len(missing)}")
        summary.append(f"candidate rows\t{len(report.rows)}")
        summary.append("field\tclass\tcount")
        summary += [f"{f}\t{c}\t{n}" for (f, c), n in sorted(report.counts.items())]
    header = [f"{name}\t{value}" for name, value in inputs]
    header += [f"skipped, no snapshot\t{kind} ({KINDS[kind]})" for kind in absent]
    if set(kinds) == set(KINDS):
        stale = sorted(known - used)
        summary.append(f"\nknown differences that matched no row\t{len(stale)}")
        summary += ["\t".join(key) for key in stale]
    write(output / "summary.txt", "\n".join(header + summary) + "\n")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("corpus", type=Path, help="corpus directory")
    parser.add_argument("snapshots", type=Path, help="directory of the witness snapshots")
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "generated/cross-check")
    parser.add_argument("--kind", choices=sorted(KINDS), action="append",
                        help="compare only this kind (repeatable)")
    args = parser.parse_args(argv)
    kinds = [k for k in KINDS if k in (args.kind or KINDS)]
    absent = [k for k in kinds if not (args.snapshots / KINDS[k]).exists()]
    if args.kind and absent:
        parser.error(f"no snapshot {', '.join(KINDS[k] for k in absent)} in {args.snapshots}")
    run(args.corpus, args.snapshots, args.output, [k for k in kinds if k not in absent],
        absent=absent)
    print((args.output / "summary.txt").read_text(encoding="utf-8"))


if __name__ == "__main__":
    sys.exit(main())
