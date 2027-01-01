"""Local, resumable provisional German translation. No network or publication step."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import runpy
import sqlite3
import tempfile
import tomllib

BULK = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))
P = BULK["PILOT"]
REVIEW = runpy.run_path(str(Path(__file__).with_name("german-review-nested.py")))
Unsupported = BULK["Unsupported"]
MODEL_FILES = ("model/config.json", "model/model.bin", "model/shared_vocabulary.json",
               "sentencepiece.model")


def digest(value):
    return sha256(P["dump"](value).encode()).hexdigest()


def engine(path, workers=1):
    import ctranslate2
    import sentencepiece
    files = {name: sha256((path / name).read_bytes()).hexdigest() for name in MODEL_FILES}
    tokenizer = sentencepiece.SentencePieceProcessor(model_file=str(path / "sentencepiece.model"))
    translator = ctranslate2.Translator(str(path / "model"), device="cpu", intra_threads=1, inter_threads=workers,
                                       compute_type="float32")

    def translate(texts):
        tokens = tokenizer.encode(texts, out_type=str)
        usable = [i for i, row in enumerate(tokens) if 0 < len(row) <= 192]
        if not usable:
            return [None] * len(tokens)
        limit = min(256, 12 + 3 * max(len(tokens[i]) for i in usable))
        results = translator.translate_batch([tokens[i] for i in usable], beam_size=1,
                                             max_input_length=0, max_decoding_length=limit)
        output = [None] * len(tokens)
        for i, result in zip(usable, results, strict=True):
            pieces = result.hypotheses[0]
            if len(pieces) < min(256, 12 + 3 * len(tokens[i])) and "<unk>" not in pieces:
                output[i] = tokenizer.decode(pieces).strip()
        return output

    return {"files": files, "runtime": ctranslate2.__version__, "compute": translator.compute_type,
            "tokenizer": sentencepiece.__version__}, translate


# Keep literal signs, separators and percent suffixes even when a number
# starts with a decimal point or follows punctuation.
NUMERIC = re.compile(r"(?:[+−–-]\s*)?(?:[.,]\d+|\d+(?:[.,/]\d+)*)(?:\s*%)?")
DICE = re.compile(r"(?<!\w)\d*[dDwW](?:%|\d+)(?:\s*[+−-]\s*\d+)?(?!\w)")


def valid(source, result):
    return (result and any(c.isalpha() for c in result)
            and not re.search(r"[<>\x00-\x1f]|https?://|(\b\w+\s+)\1{4}", result)
            and NUMERIC.findall(source) == NUMERIC.findall(result)
            and DICE.findall(source) == DICE.findall(result)
            and P["number_tokens"](source) == P["number_tokens"](result)
            and P["NUMBER"].findall(source) == P["NUMBER"].findall(result))


class Cache:
    def __init__(self, db, model, glossary, required=None):
        self.db = db
        self.db.execute("CREATE TABLE IF NOT EXISTS segments (key TEXT PRIMARY KEY, result TEXT)")
        self.revision = digest({"model": model, "locale": "de", "terms": glossary,
                                "required": required or {}, "pipeline": 2})
        self.glossary = glossary
        self.required = [(re.compile(r"\b" + re.escape(term) + r"\b", re.I),
                          [option.casefold() for option in value.split("|")])
                         for term, value in (required or {}).items()]
        self.pending = {}

    def key(self, source):
        return sha256((self.revision + source).encode()).hexdigest()

    def generate(self, translate, dispatch=map):
        requests = sorted(self.pending.items(), key=lambda pair: len(pair[1]))
        batches = [requests[i:i + 64] for i in range(0, len(requests), 64)]
        inputs = ([source for _, source in batch] for batch in batches)
        # Only model inference runs concurrently. Commit each batch in source order.
        for batch, results in zip(batches, dispatch(translate, inputs), strict=True):
            with self.db:
                for (key, source), result in zip(batch, results, strict=True):
                    self.db.execute("INSERT OR REPLACE INTO segments VALUES (?, ?)",
                                    (key, result if valid(source, result) else None))
        self.pending.clear()

    def segment(self, source, collect):
        if not any(c.isalpha() for c in source):
            return source
        if source in self.glossary:
            result = self.glossary[source]
        else:
            key = self.key(source)
            row = self.db.execute("SELECT result FROM segments WHERE key=?", (key,)).fetchone()
            if collect:
                if row is None:
                    self.pending[key] = source
                return source
            result = row and row[0]
        if not valid(source, result):
            raise Unsupported("missing or invalid model output")
        for pattern, options in self.required:
            if pattern.search(source) and not any(term in result.casefold() for term in options):
                raise Unsupported("missing required terminology")
        return result

    def text(self, text, collect):
        # Keep inter-sentence and inline boundary whitespace verbatim.
        return re.sub(r"\S(?:.*?\S)?(?=\s*\Z|(?<=[.!?])\s+)",
                      lambda m: self.segment(m.group(), collect), text, flags=re.S)


def inline(nodes, translate):
    result = []
    for node in nodes:
        kind = node["t"]
        item = {"type": kind}
        if kind == "text":
            item["text"] = translate(node["v"])
        elif kind in ("strong", "em"):
            item["type"] = "emphasis" if kind == "em" else "strong"
            item["content"] = inline(node["c"], translate)
        elif kind == "link":
            if any(child["t"] != "text" for child in node["c"]):
                raise Unsupported("formatted link")
            item.update(target=node["target"], label=translate(P["packed_text"](node["c"])))
            if node.get("anchor"):
                item["anchor"] = node["anchor"]
        elif kind != "break":
            raise Unsupported("unsupported inline")
        result.append(item)
    return result


def blocks(source, translate):
    output = []
    for block in source:
        kind = block["t"]
        if kind == "paragraph":
            output.append(dict(type=kind, content=inline(block["content"], translate)))
        elif kind == "list":
            output.append(dict(type=kind, ordered=block["ordered"],
                               items=[blocks(item, translate) for item in block["items"]]))
        elif kind == "table":
            def cells(row):
                return [inline(cell["content"], translate) for cell in row["cells"]]
            output.append(dict(type=kind, headings=cells(block["head"][0]),
                               rows=[cells(row) for row in block["body"]]))
        else:
            raise Unsupported("protected block")
    return output


def fields(row, cache, collect, counts, scope):
    def translate(text):
        return cache.text(text, collect)

    result = {}
    if scope != "bodies":
        title = row["entry"]["title"]
        try:
            value = translate(title)
            if P["normalized"](value) != P["normalized"](title):
                result["title"] = value
            elif not collect:
                counts["unchanged title"] += 1
        except Unsupported as error:
            counts[str(error)] += 1
    if scope != "titles":
        for index, paragraph in REVIEW["paragraph_slots"](row["entry"]["body"]):
            try:
                value = blocks(paragraph, translate)
                if not collect:
                    BULK["compare_span"](paragraph, value)
                    result.setdefault("paragraphs", {})[index] = value
            except Unsupported as error:
                counts[str(error)] += 1
        try:
            spans = P["spans"](row)
        except Unsupported as error:
            counts[str(error)] += 1
            return result
        for anchor, (_, source) in spans.items():
            while source and source[0]["t"] == "stat_block":
                source = source[1:]
            if not source:
                continue
            try:
                P["structure"](source, True)
                value = blocks(source, translate)
                if not collect:
                    BULK["compare_span"](source, value)
                    slot = result if anchor is None else result.setdefault("sections", {}).setdefault(anchor, {})
                    slot["body"] = value
            except Unsupported as error:
                counts[str(error)] += 1
    return result


def selection(contexts, kind, core, exclude_core, limit):
    ranked = []
    for key, row in contexts.items():
        entry = row["entry"]
        is_core = "core-rulebook" in entry["source_ids"]
        if (core and not is_core) or (exclude_core and is_core):
            continue
        if kind is None or entry["kind"] == kind:
            ranked.append((not is_core, len(str(entry["body"])), key))
    return [key for _, _, key in sorted(ranked)[:limit]]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("model", "cache", "context", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--glossary", type=Path, default=Path(__file__).with_name("german-terms.toml"))
    parser.add_argument("--library", type=Path, default=Path("generated/content"))
    parser.add_argument("--xtask", type=Path, default=Path("target/debug/xtask"))
    parser.add_argument("--limit", type=int)
    books = parser.add_mutually_exclusive_group()
    books.add_argument("--core", action="store_true")
    books.add_argument("--exclude-core", action="store_true")
    parser.add_argument("--kind", help="one English entry kind, such as spell")
    parser.add_argument("--workers", type=int, default=1, choices=range(1, 9))
    parser.add_argument("--scope", choices=["titles", "bodies", "all"], default="all")
    parser.add_argument("--cached-only", action="store_true")
    args = parser.parse_args()
    if args.out.exists() or (args.limit is not None and args.limit <= 0):
        parser.error("use a fresh output directory and a positive limit")
    with args.context.open() as stream:
        header = json.loads(next(stream))
    contexts = BULK["verified_context"](args, {"library": header["base"],
                                              "corpus": {"tag": header["corpus_tag"]}})

    keys = selection(contexts, args.kind, args.core, args.exclude_core, args.limit)
    if not keys:
        parser.error("selection is empty")
    model, translate = engine(args.model, args.workers)
    glossary = tomllib.loads(args.glossary.read_text())
    cache = Cache(sqlite3.connect(args.cache), model, glossary["terms"], glossary.get("required"))
    counts = Counter()
    failures = {}
    revision = "mt-" + cache.revision[:24]
    with (tempfile.TemporaryDirectory(dir=args.out.parent) as directory,
          ThreadPoolExecutor(max_workers=args.workers) as pool):
        output = Path(directory) / "run"
        records = output / "editable" / "records"
        records.mkdir(parents=True)
        toml = P["toml_lines"]
        (records.parent / "pack.toml").write_text(
            toml(dict(format_version=1, locale="de", revision=revision)) +
            '\n[notices]\nmachine = "Local provisional machine translation. Rights pending."\n')
        for start in range(0, len(keys), 64):
            batch = keys[start:start + 64]
            if not args.cached_only:
                for key in batch:
                    fields(contexts[key], cache, True, Counter(), args.scope)
                cache.generate(translate, pool.map if args.workers > 1 else map)
            for key in batch:
                row = contexts[key]
                rejected = Counter()
                content = fields(row, cache, False, rejected, args.scope)
                if rejected:
                    counts.update(rejected)
                    failures[key] = rejected
                if not content:
                    counts["no overlay"] += 1
                    continue
                counts.update(content.keys())
                meta = dict(target=key, source_locator="machine/" + key,
                            source_revision=cache.revision, edition="PF1 " + header["corpus_tag"],
                            rights_basis="pending source review", notice="machine",
                            review="provisional", english_sha256=row["english_sha256"])
                (records / (sha256(key.encode()).hexdigest() + ".translation")).write_text(
                    "+++\n" + toml(meta) + "+++\n" + P["dump"](content))
            print(min(start + 64, len(keys)), "/", len(keys), dict(counts), flush=True)
        (output / "report.json").write_text(P["dump"](dict(
            model=model, revision=cache.revision, glossary=digest(glossary), english=header,
            scope=args.scope, core=args.core, exclude_core=args.exclude_core, kind=args.kind,
            workers=args.workers, selected=len(keys), counts=counts, failures=failures)))
        output.rename(args.out)


if __name__ == "__main__":
    os.environ["OPENBLAS_NUM_THREADS"] = "1"
    main()
