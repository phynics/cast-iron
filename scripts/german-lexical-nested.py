"""Rank private PRD identity leads without translating text or changing overlays."""
import argparse
from collections import Counter, defaultdict
from contextlib import closing
from dataclasses import dataclass
import hashlib
from html import unescape
import json
import math
from pathlib import Path
import re
import runpy
import sqlite3

HERE = Path(__file__).resolve().parent
REVIEW = runpy.run_path(str(HERE / "german-review-nested.py"))
PRD = runpy.run_path(str(HERE / "german-prd-nested.py"))
require = REVIEW["require"]
MIN_SCORE = 0.32
MIN_GAP = 0.08


def words(text):
    return re.findall(r"[^\W\d_]{3,}", text.casefold().translate(str.maketrans("äöü", "aou")))


def prose(node):
    if isinstance(node, list):
        for child in node:
            yield from prose(child)
    elif isinstance(node, dict):
        if node.get("t") == "text":
            yield node["v"]
        else:
            for child in node.values():
                yield from prose(child)


@dataclass
class Document:
    kind: str
    books: set
    title: str
    body: str
    digest: str

    def compatible(self, other):
        return self.kind == other.kind and bool(self.books & other.books)


def read_inputs(db, context, books):
    german, english = {}, {}
    for kind, page, book, title, digest, raw in db.execute("SELECT * FROM catalogue ORDER BY kind,prd_id"):
        row = json.loads(raw)
        require(PRD["digest"](row) == digest and row["ID"] == page and row["Regelwerk"] == book
                and unescape(re.sub("<[^>]*>", "", row["Name"])).strip() == title, "changed catalogue")
        text = " ".join(row.get(k) or "" for k in (
            "Beschreibung", "Voraussetzung", "Art", "Unterart", "Gelande", "Platz", "Schule", "Unterschule"))
        german[kind, page] = Document(kind, {books[book]} if book in books else set(), title,
                                      unescape(re.sub("<[^>]*>", " ", text)), digest)
    kinds = {k for k, _ in german}
    for row in REVIEW["context_rows"](context):
        e = row["entry"]
        if e["kind"] in kinds:
            english[e["id"]] = Document(e["kind"], set(e["source_ids"]), e["title"],
                                        " ".join(prose(e["body"])), row["english_sha256"])
    pairs, reserved_en, reserved_de = [], set(), set()
    for target, digest, kind, page, status, _ in db.execute("SELECT * FROM identity_map ORDER BY target,prd_id"):
        key = (kind, page)
        require(key in german and target in english and english[target].kind == kind
                and english[target].digest == digest, "stale identity")
        reserved_en.add(target)
        reserved_de.add(key)
        if status == "confirmed" and english[target].compatible(german[key]):
            pairs.append((target, key))
    require(len({a for a, b in pairs}) == len({b for a, b in pairs}) == len(pairs) > 0,
            "need unique compatible confirmed pairs")
    return english, german, pairs, reserved_en, reserved_de


def split(pairs, en, de):
    # Keep connected groups of repeated titles on the same side in either language.
    groups = {}
    for a, b in pairs:
        names = {("en", tuple(words(en[a].title))), ("de", tuple(words(de[b].title)))}
        group = names.union(*(groups.get(n, set()) for n in names))
        for name in group:
            groups[name] = group
    train, test = [], []
    for a, b in pairs:
        key = sorted(groups["en", tuple(words(en[a].title))])
        (test if int(PRD["digest"](key), 16) % 5 == 0 else train).append((a, b))
    return train, test


def features(docs, german=False):
    vocab = {w for d in docs.values() for w in words(d.title + " " + d.body)} if german else set()

    def expand(w):
        yield w
        if german:
            for i in range(4, len(w) - 3):
                if w[:i] in vocab and w[i:] in vocab:
                    yield w[:i]
                    yield w[i:]
                    break
        suffix = r"(ern|en|er|es|em|e|n|s)$" if german else r"(ing|ed|es|s)$"
        stem = re.sub(suffix, "", w)
        if len(stem) >= 4 and stem != w:
            yield stem

    result, origins = {}, {}
    for key, doc in docs.items():
        terms = Counter()
        origins[key] = {}
        for weight, text in ((3, doc.title), (1, doc.body)):
            for word in words(text):
                for term in expand(word):
                    value = weight if word == term else weight * 0.5
                    if value > terms[term]:
                        terms[term] = value
                        origins[key][term] = word
            for token in REVIEW["PILOT"]["number_tokens"](text):
                if token.startswith("length:") or re.search(r"\d+d\d+", token):
                    terms["#" + token] = 2
        result[key] = terms
    return result, origins


def learn(train, left, right):
    # Document-level co-occurrence. A single bilingual example cannot teach a term.
    x, y, joint = Counter(), Counter(), defaultdict(Counter)
    for a, b in train:
        one = [t for t in left[a] if not t.startswith("#")]
        two = [t for t in right[b] if not t.startswith("#")]
        x.update(one)
        y.update(two)
        for t in two:
            joint[t].update(one)
    lexicon = {}
    for t, counts in joint.items():
        scores = [(n / math.sqrt(x[u] * y[t]), u) for u, n in counts.items()
                  if n >= 2 and max(x[u], y[t]) <= len(train) * .2]
        lexicon[t] = [(u, s) for s, u in sorted(scores, reverse=True)[:3] if s >= .35]
    return lexicon


def references(docs, seeds):
    # Explicit mentions of a confirmed title in another document's prose.
    names = defaultdict(list)
    for key, label in seeds:
        title = tuple(words(docs[key].title))
        if len(title) >= 2 or (title and len(title[0]) >= 8):
            names[title].append(label)
    lengths = sorted({len(n) for n in names})
    for key, doc in docs.items():
        text = words(doc.body)
        for size in lengths:
            for i in range(len(text) - size + 1):
                labels = names.get(tuple(text[i:i + size]))
                if labels and len(labels) == 1:
                    yield key, "@" + labels[0]


def vectors(raw, lexicon=None):
    df = Counter(t for terms in raw.values() for t in terms)
    for key, terms in raw.items():
        vec = {}
        for term, tf in sorted(terms.items()):
            if df[term] > .2 * len(raw):
                continue
            weight = tf * math.log(1 + len(raw) / df[term])
            options = [(term, 1)]
            if lexicon is not None:
                options.extend(lexicon.get(term, []))
            for target, strength in options:
                if target not in vec or strength * weight > vec[target][0]:
                    vec[target] = (strength * weight, term)
        norm = math.sqrt(sum(w*w for w, _ in vec.values()))
        yield key, {t: (w/norm, origin) for t, (w, origin) in vec.items()}


def rank(en, de, left, right, train):
    left, english_origins = left
    right, origins = right
    left = {k: v.copy() for k, v in left.items()}
    right = {k: v.copy() for k, v in right.items()}
    lexicon = learn(train, left, right)
    mentions = {"@" + a: (set(words(en[a].title)), set(words(de[b].title))) for a, b in train}
    for key, term in references(en, [(a, a) for a, b in train]):
        left[key][term] = 3
    for key, term in references(de, [(b, a) for a, b in train]):
        right[key][term] = 3
    postings = defaultdict(list)
    common = Counter(t for terms in left.values() for t in terms)
    for a, vec in vectors(left):
        for book in sorted(en[a].books):
            for t, (weight, _) in vec.items():
                postings[en[a].kind, book, t].append((a, weight))
    forward, reverse = {}, defaultdict(list)
    for b, vec in vectors(right, lexicon):
        scores = Counter()
        for book in de[b].books:  # one mapped book per catalogue row
            for t, (weight, _) in vec.items():
                for a, w in postings[de[b].kind, book, t]:
                    scores[a] += weight*w
        if not scores:
            continue
        top = scores.most_common(2)
        a, score = top[0]
        # Consume title mentions first, including their constituent words.
        # Neither side may reuse a word through a stem, split or projection.
        used_en, used_de, evidence = set(), set(), []
        for t, (_, origin) in sorted(vec.items()):
            if t not in left[a] or common[t] > .2 * len(left):
                continue
            x, y = english_origins[a].get(t, t), origins[b].get(origin, origin)
            xs, ys = mentions.get(t, ({x}, {y}))
            if xs.isdisjoint(used_en) and ys.isdisjoint(used_de):
                evidence.append([x, y])
                used_en.update(xs)
                used_de.update(ys)
        forward[b] = (a, score, top[1][1] if len(top) > 1 else 0, evidence)
        for target, value in scores.items():
            reverse[target].append((value, b))
    for a in reverse:
        reverse[a] = sorted(reverse[a], reverse=True)[:2]
    results = {}
    for b, (a, score, second, evidence) in forward.items():
        back = reverse[a]
        rival = next((s for s, key in back if key != b), 0)
        gap = min(score - second, score - rival)
        accepted = score >= MIN_SCORE and gap >= MIN_GAP and len(evidence) >= 2
        results[b] = dict(target=a, score=score, next_english=second, next_german=rival,
                          evidence=evidence, selected=accepted)
    return results


def benchmark(test, results):
    counts = defaultdict(Counter)
    for a, b in test:
        r = results.get(b, {})
        correct = r.get("target") == a and r["score"] > r["next_english"]
        for k in ("all", b[0]):
            counts[k].update(total=1, first=int(correct), selected=int(r.get("selected", False)),
                             correct=int(correct and r["selected"]))
    return counts


def file_hash(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def run(db, context, books, out):
    en, de, pairs, known_en, known_de = read_inputs(db, context, books)
    train, test = split(pairs, en, de)
    require(train and test, "empty benchmark split")
    left, right = features(en), features(de, True)
    report = dict(confirmed=len(pairs), training=len(train), catalogue=len(de),
                  unmapped_books=sum(not d.books for d in de.values()),
                  baseline=benchmark(test, rank(en, de, left, right, [])),
                  bilingual=benchmark(test, rank(en, de, left, right, train)))
    queue, blocked = [], 0
    for b, r in rank(en, de, left, right, pairs).items():
        if not r["selected"] or b in known_de:
            continue
        a = r["target"]
        if a in known_en:
            blocked += 1
            continue
        queue.append(dict(**r, kind=b[0], prd_id=b[1], row_sha256=de[b].digest,
                          english_sha256=en[a].digest, mechanics="unchecked", status="review"))
    report.update(blocked_targets=blocked, review=Counter(r["kind"] for r in queue),
                  books_sha256=PRD["digest"](books), context_sha256=file_hash(context),
                  identities_sha256=PRD["digest"](pairs))
    out = out.resolve()
    require(not out.is_relative_to(HERE.parent), "use a private location outside the checkout")
    out.mkdir(mode=0o700, exist_ok=False)
    for name, data in (("report", report), ("queue", queue)):
        (out / (name + ".json")).write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("database", "context", "books", "out"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        print(json.dumps(run(db, args.context, json.loads(args.books.read_text())["books"], args.out)))
