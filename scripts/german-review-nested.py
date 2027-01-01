#!/usr/bin/env python3
"""Inspect and review a German editable translation tree locally."""

import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import shutil
import tomllib

PILOT = runpy.run_path(str(Path(__file__).with_name("convert-foundry-german-nested.py")))
STAGE = runpy.run_path(str(Path(__file__).with_name("german-stage-nested.py")))
DISPLAY = {
    "spell": ("casting_time", "components", "range", "duration", "saving_throw", "spell_resistance"),
    "feat": ("prerequisites", "benefit", "normal", "special"),
}
PROVENANCE = ("source_locator", "source_revision", "edition", "rights_basis", "notice")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    return sha256(STAGE["canonical"](value)).hexdigest()


def read_json(path):
    return STAGE["decode"](path.read_bytes())


def read_tree(tree):
    pack = tomllib.loads((tree / "pack.toml").read_text(encoding="utf-8"))
    require(pack["format_version"] == 1 and pack["locale"] == "de", "expected format 1 German tree")
    records = {}
    for path in sorted((tree / "records").glob("*.translation")):
        prefix, header, body = path.read_bytes().split(b"+++\n", 2)
        meta = tomllib.loads(header.decode("utf-8"))
        target = meta["target"]
        require(not prefix and target.startswith("ref/") and target not in records,
                "invalid or duplicate editable target")
        require(all(isinstance(meta[key], str) and meta[key].strip() for key in PROVENANCE),
                f"invalid provenance for {target}")
        provenance = {key: meta[key] for key in PROVENANCE}
        provenance["notice_text"] = pack["notices"][meta["notice"]]
        records[target] = (path, meta, STAGE["decode"](body), provenance)
    return pack, records


def headings(blocks):
    for block in blocks:
        if block["t"] == "heading":
            if block.get("anchor") or re.search(r"[A-Za-z0-9]", PILOT["packed_text"](block["content"])):
                yield block
        elif block["t"] == "list":
            for item in block["items"]:
                yield from headings(item)
        elif block["t"] == "quote":
            yield from headings(block["content"])


def replaceable(block):
    if block["t"] == "list":
        return all(replaceable(child) for item in block["items"] for child in item)
    return block["t"] in {"paragraph", "table"}


def add_span(fields, field, blocks, start):
    end = next((i for i in range(start, len(blocks)) if blocks[i]["t"] == "heading"), len(blocks))
    while start < end and blocks[start]["t"] == "stat_block":
        start += 1
    span = blocks[start:end]
    if span and all(map(replaceable, span)):
        fields[field] = span


def paragraph_slots(blocks):
    """Only ordinary paragraphs in spans that cannot have a whole-body overlay."""
    start = 0
    for end in range(len(blocks) + 1):
        if end < len(blocks) and blocks[end]["t"] != "heading":
            continue
        while start < end and blocks[start]["t"] == "stat_block":
            start += 1
        if not all(map(replaceable, blocks[start:end])):
            for i in range(start, end):
                if blocks[i]["t"] == "paragraph" and not blocks[i].get("style"):
                    yield str(i), [blocks[i]]
        start = end + 1


def english_fields(row):
    entry = row["entry"]
    fields = {("title",): entry["title"]}
    blocks = entry["body"]
    add_span(fields, ("body",), blocks, 0)
    fields.update({("paragraphs", i): value for i, value in paragraph_slots(blocks)})
    for (anchor, index), block in zip(row["headings"], headings(blocks), strict=True):
        fields["sections", anchor, "title"] = PILOT["packed_text"](block["content"])
        if index is not None:
            require(block is blocks[index], "inconsistent native heading index")
            add_span(fields, ("sections", anchor, "body"), blocks, index + 1)
    for key in DISPLAY.get(entry["fields"]["kind"], ()):
        value = entry["fields"].get(key)
        if value is not None:
            fields["display", key] = value
    return fields


def german_fields(content):
    fields = {(key,): value for key, value in content.items() if key in {"title", "body"} and value is not None}
    require(content.keys() <= {"title", "body", "sections", "display", "paragraphs"}, "unknown German field")
    fields.update({("paragraphs", i): value for i, value in content.get("paragraphs", {}).items()})
    fields.update({("display", key): value for key, value in content.get("display", {}).items()})
    for anchor, section in content.get("sections", {}).items():
        require(section and section.keys() <= {"title", "body"}, "invalid German section")
        fields.update({("sections", anchor, key): value for key, value in section.items()
                       if value is not None})
    return fields


def issue_rows(field, english, german, glossary):
    if isinstance(english, str):
        source, translated = english, german
        issues = []
    else:
        source, translated = PILOT["body_text"](english, True), PILOT["body_text"](german)
        issues = []
        try:
            if PILOT["structure"](english, True) != PILOT["structure"](german):
                issues.append("list or table structure differs")
        except PILOT["Unsupported"]:
            issues.append("structure needs manual comparison")
        if Counter(PILOT["links"](english)) != Counter(PILOT["links"](german)):
            issues.append("link destinations differ")
    if field == ("display", "saving_throw"):
        expected = PILOT["save_semantics"](source, False)
        if expected and expected != PILOT["save_semantics"](translated, True):
            issues.append("saving throw wording differs")
    if PILOT["number_tokens"](source) != PILOT["number_tokens"](translated):
        issues.append("numbers or dice differ")
    normalized = PILOT["normalized"]
    for term, expected in glossary.items():
        if (re.search(r"(?<!\w)" + re.escape(normalized(term)) + r"(?!\w)", normalized(source))
                and not re.search(r"(?<!\w)" + re.escape(normalized(expected)) + r"(?!\w)",
                                  normalized(translated))):
            issues.append(f"terminology: expected {expected!r} for {term!r}")
    return issues


def context_rows(path):
    with path.open("rb") as source:
        header = STAGE["decode"](next(source, b""))
        require(set(header) == {"base", "corpus_tag"}, "expected native conversion-context header")
        seen = set()
        for line in source:
            row = json.loads(line)
            target = row["entry"]["id"]
            require(target.startswith("ref/") and target not in seen
                    and re.fullmatch(r"[0-9a-f]{64}", row["english_sha256"]),
                    f"invalid or duplicate English context row {target}")
            seen.add(target)
            yield row


def field_rows(context, records, book=None, kind=None, targets=None):
    for row in context_rows(context):
        entry = row["entry"]
        target = entry["id"]
        books = sorted(set(entry["source_ids"])) or ["(unassigned)"]
        if ((book and book not in books) or (kind and entry["kind"] != kind)
                or (targets is not None and target not in targets)):
            continue
        _, meta, content, provenance = records.get(target, (None, {}, {}, None))
        english, german = english_fields(row), german_fields(content)
        for field in sorted(english.keys() | german.keys()):
            value = german.get(field)
            status = "ready"
            if field not in english:
                status = "unsupported"
            elif provenance and meta["english_sha256"] != row["english_sha256"]:
                status = "stale"
            elif field not in german:
                status = "missing"
            yield dict(target=target, field=list(field), english_sha256=row["english_sha256"],
                       field_sha256=digest(value), provenance_sha256=digest(provenance),
                       english=english.get(field), german=value, provenance=provenance, status=status,
                       books=books, kind=entry["kind"])


def report(rows):
    counts = Counter()
    queue = []
    for row in rows:
        for book in row["books"]:
            counts[book, row["kind"], "/".join(row["field"]), row["status"]] += 1
        if row["status"] != "ready":
            queue.append({key: row[key] for key in ("target", "field", "books", "kind", "status")})
    return dict(coverage=[dict(book=book, kind=kind, field=field, status=status, count=count)
                          for (book, kind, field, status), count in sorted(counts.items())],
                queue=queue)


def editor(batch):
    # Escape the payload for HTML's raw-text script parser. Text and typed JSON
    # are assigned through DOM text/value properties.
    payload = json.dumps(batch, ensure_ascii=False).replace("<", "\\u003c")
    return """<!doctype html>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">
<title>German translation review</title>
<style>
body { font: 1rem system-ui; margin: 2rem auto; max-width: 72rem; padding: 0 1rem; }
fieldset { margin: 1rem 0; }
.columns { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1rem; }
label { display: block; }
textarea { box-sizing: border-box; width: 100%; min-height: 10rem; }
input { width: 95%; }
</style>
<h1>German translation review</h1>
<p>Edit the German value to export corrections. Review a fresh export after importing corrections.</p>
<button id="decisions">Download decisions</button>
<button id="corrections">Download corrections</button>
<p id="status" role="status"></p>
<main></main>
<script type="application/json" id="batch">""" + payload + """</script>
<script>
const batch = JSON.parse(document.querySelector("#batch").textContent);
const main = document.querySelector("main");
const status = document.querySelector("#status");
function element(parent, tag, text) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  parent.append(node);
  return node;
}
function display(value) {
  return value === null ? "" : typeof value === "string" ? value : JSON.stringify(value, null, 2);
}
const controls = batch.rows.map(row => {
  const group = element(main, "fieldset");
  element(group, "legend", row.target + " · " + row.field.join(" / ") + " · " + row.status);
  if (row.provenance) {
    const p = row.provenance;
    element(group, "p", [p.source_locator, p.source_revision, p.edition, p.rights_basis,
                         p.notice_text].join(" · "));
  }
  for (const diagnostic of row.diagnostics) element(group, "p", diagnostic);
  const columns = element(group, "div");
  columns.className = "columns";
  const english = element(element(columns, "label", "English"), "textarea");
  english.value = display(row.english);
  english.readOnly = true;
  const german = element(element(columns, "label", "German"), "textarea");
  german.value = display(row.german);
  german.readOnly = !row.provenance || !["ready", "missing"].includes(row.status);
  const decision = element(element(group, "label", "Decision"), "select");
  decision.add(new Option("Leave pending", ""));
  decision.add(new Option("Approve", "approve"));
  decision.add(new Option("Reject", "reject"));
  decision.disabled = row.status !== "ready";
  const note = element(element(group, "label", "Review note"), "input");
  return {row, german, decision, note};
});
function download(corrections) {
  const rows = [];
  try {
    for (const {row, german, decision, note} of controls) {
      const changed = german.value !== display(row.german);
      if (corrections && changed) {
        const body = row.field.at(-1) === "body" || row.field[0] === "paragraphs";
        rows.push({...row, replacement: body ? JSON.parse(german.value) : german.value});
      }
      if (!corrections && decision.value) {
        if (changed || !note.value.trim()) {
          throw new Error("Review the original value and enter a note for " + row.target);
        }
        rows.push({...row, decision: decision.value, note: note.value});
      }
    }
    if (!rows.length) throw new Error("There are no selected actions to download.");
    const file = new Blob([JSON.stringify({...batch, rows}, null, 2)], {type: "application/json"});
    const link = document.createElement("a");
    link.href = URL.createObjectURL(file);
    link.download = corrections ? "corrections.json" : "review-batch.json";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    status.textContent = "Downloaded " + rows.length + " field actions.";
  } catch (error) {
    status.textContent = error.message;
  }
}
document.querySelector("#decisions").onclick = () => download(false);
document.querySelector("#corrections").onclick = () => download(true);
</script>
"""


BINDING = ("target", "field", "english_sha256", "field_sha256", "provenance_sha256")


def key(row):
    return row["target"], tuple(row["field"])


def validate_value(field, value):
    if field[0] == "paragraphs":
        require(isinstance(value, list) and len(value) == 1 and value[0]["type"] == "paragraph",
                "expected one localized paragraph")
    if field[-1] == "body" or field[0] == "paragraphs":
        require(isinstance(value, list) and value, "body correction requires a nonempty typed array")
        # The native compiler checks full node shape, per-entry link targets and anchors.
        PILOT["body_text"](value)
        PILOT["structure"](value)
    else:
        require(isinstance(value, str) and value.strip(), "text correction requires nonempty text")


def checked_actions(context, records, batch, action):
    require(batch["format_version"] == 1 and batch["locale"] == "de", "unsupported review batch")
    pending = {}
    for candidate in batch["rows"]:
        if candidate.get("decision") is None and "replacement" not in candidate:
            continue
        address = key(candidate)
        require(address not in pending, f"duplicate action for {address}")
        if action == "decide":
            require("replacement" not in candidate and candidate.get("decision") in {"approve", "reject"},
                    "decision batch requires approve or reject on existing content")
            require(isinstance(candidate.get("note"), str) and candidate["note"].strip(),
                    "decision requires a review note")
        else:
            require(candidate.get("decision") is None and "replacement" in candidate,
                    "correction batch requires replacement and a separate review")
        pending[address] = candidate
    require(pending, "no explicit actions")
    current = {key(row): row for row in
               field_rows(context, records, targets={target for target, _ in pending})
               if key(row) in pending}
    for address, candidate in pending.items():
        row = current.get(address)
        require(row and all(row[name] == candidate[name] for name in BINDING)
                and all(digest(row[name]) == digest(candidate[name])
                        for name in ("english", "german", "provenance")),
                f"stale or unknown review field {address}")
        if action == "decide":
            require(row["status"] == "ready" and row["german"] is not None,
                    f"no current German field for {address}")
            validate_value(row["field"], row["german"])
        else:
            require(row["status"] in {"ready", "missing"} and row["provenance"],
                    f"correction needs a current editable record for {address}")
            validate_value(row["field"], candidate["replacement"])
            require(digest(candidate["replacement"]) != row["field_sha256"],
                    f"unchanged correction for {address}")
    return pending


def write_corrections(tree, output, pack, records, pending):
    require(not output.resolve().is_relative_to(tree.resolve()), "output must be outside editable tree")
    corrected = {}
    for (target, field), row in pending.items():
        path, meta, content, _ = records[target]
        corrected[target] = path, meta, content
        parent = content
        for part in field[:-1]:
            parent = parent.setdefault(part, {})
        parent[field[-1]] = row["replacement"]
    output.mkdir()
    try:
        (output / "records").mkdir()
        pack["revision"] += "-edit-" + digest({target: values[2] for target, values in corrected.items()})[:16]
        (output / "pack.toml").write_text(
            PILOT["toml_lines"]({k: v for k, v in pack.items() if k != "notices"})
            + "\n[notices]\n"
            + PILOT["toml_lines"]({json.dumps(k, ensure_ascii=False): v for k, v in pack["notices"].items()}),
            encoding="utf-8")
        for target, (path, meta, content, _) in records.items():
            destination = output / "records" / path.name
            if target in corrected:
                destination.write_text("+++\n" + PILOT["toml_lines"](meta | {"review": "draft"})
                                       + "+++\n" + PILOT["dump"](content), encoding="utf-8")
            else:
                shutil.copyfile(path, destination)
    except BaseException:
        shutil.rmtree(output)
        raise


def write_new(path, data):
    with path.open("x", encoding="utf-8") as output:
        output.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--context", required=True, type=Path)
    parser.add_argument("--tree", required=True, type=Path)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("report", "export"):
        command = commands.add_parser(name)
        command.add_argument("--book", default="core-rulebook")
        command.add_argument("--kind")
        command.add_argument("--target", action="append")
        command.add_argument("--output", required=True, type=Path)
        if name == "export":
            command.add_argument("--glossary", type=Path)
            command.add_argument("--html", action="store_true")
    for name in ("decide", "correct"):
        command = commands.add_parser(name)
        command.add_argument("--batch", required=True, type=Path)
        command.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        pack, records = read_tree(args.tree)
        require(not args.output.resolve().is_relative_to(args.tree.resolve()),
                "output must be outside editable tree")
        if args.command in {"report", "export"}:
            rows = field_rows(args.context, records, None if args.book == "all" else args.book,
                              args.kind, set(args.target) if args.target else None)
            if args.command == "report":
                write_new(args.output, PILOT["dump"](report(rows)))
                return
            glossary = read_json(args.glossary) if args.glossary else {}
            require(all(k.strip() and isinstance(v, str) and v.strip() for k, v in glossary.items()),
                    "glossary must map nonempty English terms to German terms")
            batch = dict(format_version=1, locale="de", rows=[])
            for row in rows:
                row["diagnostics"] = (issue_rows(tuple(row["field"]), row["english"], row["german"], glossary)
                                      if row["status"] == "ready" else [])
                batch["rows"].append(row)
            write_new(args.output, editor(batch) if args.html else PILOT["dump"](batch))
        else:
            pending = checked_actions(args.context, records, read_json(args.batch), args.command)
            if args.command == "decide":
                decisions = [{name: row[name] for name in (*BINDING, "decision", "note")}
                             for _, row in sorted(pending.items())]
                write_new(args.output, PILOT["dump"](dict(format_version=1, locale="de", decisions=decisions)))
            else:
                write_corrections(args.tree, args.output, pack, records, pending)
    except (KeyError, TypeError, ValueError, OSError) as error:
        parser.exit(1, f"review workbench: {error}\n")


if __name__ == "__main__":
    main()
