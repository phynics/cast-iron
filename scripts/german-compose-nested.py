#!/usr/bin/env python3
"""Compose local German editable overlays against the native English context."""

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass
from hashlib import sha256
from pathlib import Path
import re
import runpy
import tomllib

WORKBENCH = runpy.run_path(str(Path(__file__).with_name("german-review-nested.py")))
PILOT, STAGE = WORKBENCH["PILOT"], WORKBENCH["STAGE"]
PROVENANCE = ("source_locator", "source_revision", "edition", "rights_basis", "notice")
HEX = r"[0-9a-f]{64}"
FOUNDRY_EDITION = "PF1; Foundry v11.11"
PRD_EDITIONS = {
    "PF1 Grundregelwerk",
    "PF1 Grundregelwerk / DPRD Core Rulebook chapter snapshot 2027-01-01, "
    "print number unavailable; compared with Core entry",
}
PRD_FEAT_TITLE_BOOKS = {
    "PF1 Expertenregeln": "advanced-players-guide",
    "PF1 Ausbauregeln: Magie": "ultimate-magic",
}
MACHINE_NOTICE = "Maschinell übersetzt (Machine translation). Englisch bleibt maßgeblich."
PRD_LOCATOR = re.compile(
    r"PRD page [1-9][0-9]* \((body|title|body,title)\)(?: https://prd\.5footstep\.de/\S+)?"
)
PRD_REVISION = re.compile(rf"{HEX}(?:/{HEX}){{0,2}}")
RANK = {"accepted": 0, "editorial": 1, "foundry": 2, "prd": 3, "machine": 4}



def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    return sha256(STAGE["canonical"](value)).hexdigest()


def decode(line):
    return STAGE["decode"](line)


@dataclass
class Candidate:
    source: str
    meta: dict
    provenance: dict
    origin: dict
    value: object
    needs_decision: bool = False

    def binding(self, target, field):
        return (
            target, field, self.meta["english_sha256"], digest(self.value), digest(self.provenance),
        )

    def identity(self):
        return digest(self.origin), digest(self.value)


def foundry_provenance(provenance):
    return (
        provenance["edition"] == FOUNDRY_EDITION
        and provenance["source_revision"] == "11.5.2"
        and all(locator.startswith("translations/") and "#/entries/" in locator
                for locator in provenance["source_locator"].split(" | "))
    )


def machine_locators(provenance):
    return [locator for locator in provenance["source_locator"].split(" | ")
            if locator.startswith("machine/")]


def has_machine(provenance):
    return provenance["notice"] == "machine" or bool(machine_locators(provenance))


def has_prd(provenance):
    return (provenance["notice"] in {"prd", "mixed"}
            or any(locator.startswith("PRD page ") for locator in provenance["source_locator"].split(" | ")))


def prd_scope_issue(provenance, entry, field, core, all_books):
    editions = set(provenance["edition"].split(" | "))
    matched_editions = editions & PRD_FEAT_TITLE_BOOKS.keys()
    if matched_editions:
        locators = [locator for locator in provenance["source_locator"].split(" | ")
                    if locator.startswith("PRD page ")]
        if (all_books and entry.get("kind") == "feat" and field == ("title",)
                and len(matched_editions) == 1 and not editions & PRD_EDITIONS
                and any(PRD_FEAT_TITLE_BOOKS[edition] in entry["source_ids"]
                        for edition in matched_editions)
                and locators and all((match := PRD_LOCATOR.fullmatch(locator)) and match[1] == "title"
                                     for locator in locators)
                and any(map(PRD_REVISION.fullmatch, provenance["source_revision"].split(" | ")))):
            return None
        return "prd-feat-title-scope-mismatch"
    if not core and has_prd(provenance):
        return "prd-outside-core-rulebook"
    return None


def valid_composed_provenance(provenance, corpus_tag):
    if not re.fullmatch(rf"composed-{HEX}", provenance["notice"]):
        return False
    editions = set(provenance["edition"].split(" | "))
    revisions = set(provenance["source_revision"].split(" | "))
    locators = provenance["source_locator"].split(" | ")
    prd_editions = PRD_EDITIONS | PRD_FEAT_TITLE_BOOKS.keys()
    if not editions <= {f"PF1 {corpus_tag}", FOUNDRY_EDITION, *prd_editions}:
        return False
    if FOUNDRY_EDITION in editions and ("11.5.2" not in revisions or not any(
        locator.startswith("translations/") and "#/entries/" in locator for locator in locators
    )):
        return False
    prd_locators = [locator for locator in locators if locator.startswith("PRD page ")]
    if prd_locators:
        return (bool(editions & prd_editions) and all(map(PRD_LOCATOR.fullmatch, prd_locators))
                and any(map(PRD_REVISION.fullmatch, revisions)))
    return not (editions & prd_editions)


def source_fields(source, target, meta, provenance, notices, fields, corpus_tag):
    """Project PRD's appended fields and copied Foundry fields onto their actual sources."""
    notice = meta["notice"]
    editorial = source == "editorial"
    if source == "accepted":
        if (meta["review"] == "reviewed" and not has_machine(provenance)
                and all(edition.startswith("PF1 ") or edition == FOUNDRY_EDITION
                        for edition in meta["edition"].split(" | "))):
            yield from ((field, source, provenance, None) for field in fields)
        else:
            yield from ((field, source, provenance, "not-accepted") for field in fields)
        return
    if source == "editorial":
        if has_machine(provenance) and notice != "machine":
            # A composed record has one native provenance header. Keep the machine
            # restriction on every field when the workbench returns that record.
            valid = (valid_composed_provenance(provenance, corpus_tag)
                     and f"PF1 {corpus_tag}" in meta["edition"].split(" | ")
                     and set(machine_locators(provenance)) == {f"machine/{target}"}
                     and any(re.fullmatch(HEX, rev) for rev in meta["source_revision"].split(" | "))
                     and meta["review"] in {"draft", "provisional"})
            issue = None if valid else "edition-or-provenance-mismatch"
            yield from ((field, "machine", provenance, issue) for field in fields)
            return
        if notice in {"foundry", "prd", "mixed", "machine"}:
            source = "prd" if notice == "mixed" else notice
        else:
            # Editorial contributions must identify the exact English edition.
            if notice.startswith("composed-"):
                valid = valid_composed_provenance(provenance, corpus_tag)
            else:
                valid = meta["edition"] == f"PF1 {corpus_tag}"
            issue = None if valid else "edition-mismatch"
            yield from ((field, source, provenance, issue) for field in fields)
            return

    if source == "prd" and notice == "foundry":
        issue = None if foundry_provenance(provenance) else "edition-or-revision-mismatch"
        yield from ((field, "foundry-copy", provenance, issue) for field in fields)
        return

    if source == "prd" and notice in {"mixed", "prd"}:
        left = right = provenance
        if notice == "mixed":
            left = dict(provenance, notice="foundry", notice_text=notices["foundry"])
            right = dict(provenance, notice="prd", notice_text=notices["prd"])
            for key in ("source_locator", "source_revision", "edition"):
                if " | " not in provenance[key]:
                    yield from ((field, source, provenance, "invalid-mixed-provenance") for field in fields)
                    return
                left[key], right[key] = provenance[key].rsplit(" | ", 1)
        match = PRD_LOCATOR.fullmatch(right["source_locator"])
        added = {(key,) for key in match[1].split(",")} if match else set()
        if not added or not added <= fields.keys() or (notice == "prd" and added != fields.keys()):
            yield from ((field, source, provenance, "invalid-prd-field-attribution") for field in fields)
            return
        for field in fields:
            if field in added:
                valid = ((right["edition"] in PRD_EDITIONS or right["edition"] in PRD_FEAT_TITLE_BOOKS)
                         and PRD_REVISION.fullmatch(right["source_revision"]))
                yield field, "prd", right, None if valid else "edition-or-revision-mismatch"
            else:
                valid = foundry_provenance(left)
                # A workbench correction is a new editorial candidate, even when
                # the unchanged source attribution describes a copied Foundry field.
                origin_source = "foundry" if editorial else "foundry-copy"
                yield field, origin_source, left, None if valid else "edition-or-revision-mismatch"
        return

    if source == "foundry":
        valid = notice == source and foundry_provenance(provenance)
    else:
        valid = (source == notice == "machine" and meta["edition"] == f"PF1 {corpus_tag}"
                 and meta["source_locator"] == f"machine/{target}"
                 and re.fullmatch(HEX, meta["source_revision"]) and (meta["review"] == "provisional" or editorial and meta["review"] == "draft"))
    yield from ((field, source, provenance, None if valid else "edition-or-provenance-mismatch")
                for field in fields)


def read_tree(tree, source, corpus_tag, candidates, excluded):
    pack = tomllib.loads((tree / "pack.toml").read_text(encoding="utf-8"))
    require(pack["format_version"] == 1 and pack["locale"] == "de", "expected format 1 German tree")
    notices = pack["notices"]
    seen = set()
    for path in sorted((tree / "records").glob("*.translation")):
        prefix, raw, body = path.read_bytes().split(b"+++\n", 2)
        meta = tomllib.loads(raw.decode("utf-8"))
        target = meta["target"]
        require(not prefix and target.startswith("ref/") and target not in seen,
                f"invalid or duplicate target {target}")
        seen.add(target)
        require(meta["review"] in {"draft", "reviewed", "provisional"}
                and re.fullmatch(HEX, meta["english_sha256"]), f"invalid review metadata for {target}")
        provenance = {key: meta[key] for key in PROVENANCE}
        provenance["notice_text"] = notices[meta["notice"]]
        require(all(isinstance(value, str) and value.strip() for value in provenance.values()),
                f"invalid provenance for {target}")
        fields = WORKBENCH["german_fields"](decode(body))
        require(fields, f"empty overlay for {target}")
        for field, origin_source, origin, issue in source_fields(
            source, target, meta, provenance, notices, fields, corpus_tag
        ):
            candidate = Candidate(origin_source, meta, provenance, origin, fields[field], source == "editorial")
            if issue:
                excluded[target, field].append((candidate, issue))
            else:
                candidates[target, field].append(candidate)
    require(seen or (tree / "records").is_dir(), f"missing records directory in {tree}")


def decision_rows(paths):
    decisions = defaultdict(set)
    for path in paths:
        batch = decode(path.read_bytes())
        require(batch["format_version"] == 1 and batch["locale"] == "de", "unsupported decision batch")
        seen = set()
        for row in batch["decisions"]:
            target, field, action = row["target"], row["field"], row["decision"]
            hashes = tuple(row[key] for key in ("english_sha256", "field_sha256", "provenance_sha256"))
            require(target.startswith("ref/") and isinstance(field, list) and field
                    and all(isinstance(part, str) and part for part in field)
                    and all(re.fullmatch(HEX, value) for value in hashes)
                    and action in {"approve", "reject"} and row["note"].strip(), "invalid field decision")
            binding = (target, tuple(field), *hashes)
            require(binding[:2] not in seen, f"duplicate decision for {target} {field}")
            seen.add(binding[:2])
            decisions[binding].add(action)
    return decisions


def compatible(field, english, candidate):
    value = candidate.value
    if field[-1] == "body" or field[0] == "paragraphs":
        if not isinstance(value, list) or not value:
            return False
        try:
            if field[0] == "paragraphs" and (len(value) != 1 or value[0]["type"] != "paragraph"
                    or list(PILOT["links"](value)) != list(PILOT["links"](english))):
                return False
            source, translated = PILOT["body_text"](english, True), PILOT["body_text"](value)
            if candidate.source == "accepted":
                return bool(translated.strip())
            english_links = Counter(PILOT["links"](english))
            translated_links = Counter(PILOT["links"](value))
            links_match = (english_links == translated_links if candidate.source == "machine"
                           else english_links <= translated_links)
            return (PILOT["structure"](english, True) == PILOT["structure"](value)
                    and PILOT["paragraph_count"](english, "t") <= PILOT["paragraph_count"](value, "type")
                    and links_match
                    and PILOT["number_tokens"](source) == PILOT["number_tokens"](translated))
        except (KeyError, TypeError, ValueError):
            return False
    if not isinstance(value, str) or not value.strip():
        return False
    if candidate.source != "machine":
        return True
    if field == ("display", "saving_throw"):
        expected = PILOT["save_semantics"](english, False)
        if expected and expected != PILOT["save_semantics"](value, True):
            return False
    return PILOT["number_tokens"](english) == PILOT["number_tokens"](value)


def candidate_history(candidate, status):
    return dict(source=candidate.source, status=status, provenance=candidate.provenance,
                field_sha256=digest(candidate.value), english_sha256=candidate.meta["english_sha256"])


def select(target, field, english, english_sha, offered, rejected, decisions, matched):
    choices = defaultdict(list)
    history = [candidate_history(candidate, issue) for candidate, issue in rejected]

    def record(candidate, status):
        history.append(candidate_history(candidate, status))
    for candidate in offered:
        binding = candidate.binding(target, field)
        if candidate.meta["english_sha256"] != english_sha:
            record(candidate, "stale-english")
        elif not compatible(field, english, candidate):
            record(candidate, "incompatible-field")
        else:
            actions = decisions.get(binding, set())
            choices[candidate.identity()].append((candidate, actions))

    ranked = []
    for copies in choices.values():
        # The mixed PRD tree repeats Foundry fields. Carry decisions from that
        # exact snapshot only if an independent Foundry candidate confirms the copy.
        originals = [c for c, _ in copies if c.source != "foundry-copy"]
        if not originals:
            for candidate, _ in copies:
                record(candidate, "unconfirmed-foundry-copy")
            continue
        for candidate, actions in copies:
            if actions:
                matched.add(candidate.binding(target, field))
                history.append(candidate_history(candidate, "decision:" + "+".join(sorted(actions))))
        candidate = min(originals, key=lambda c: (
            c.needs_decision, RANK[c.source], c.meta["review"] == "draft", digest(c.provenance),
        ))
        actions = set().union(*(actions for _, actions in copies))
        approved = actions == {"approve"}
        if actions == {"reject"}:
            record(candidate, "editorial-reject")
        elif candidate.needs_decision and not actions:
            record(candidate, "awaiting-editorial-decision")
        elif candidate.meta["review"] == "draft" and not actions:
            record(candidate, "draft")
        else:
            rank = RANK[candidate.source] if not actions else RANK["editorial"]
            if candidate.source == "accepted":
                rank = RANK["accepted"]
            ranked.append((rank, candidate, approved, len(actions) > 1))
            record(candidate, "decision-conflict" if len(actions) > 1 else "eligible")
    if not ranked:
        return None, False, "english", history
    first = min(item[0] for item in ranked)
    top = [item for item in ranked if item[0] == first]
    if any(item[3] for item in top) or len({digest(item[1].value) for item in top}) > 1:
        return None, False, "conflict", history
    _, chosen, approved, _ = min(top, key=lambda item: item[1].identity())
    return chosen, approved or chosen.source == "accepted", RANK_NAME[first], history


RANK_NAME = {rank: name for name, rank in RANK.items()}


def put(content, field, value):
    for key in field[:-1]:
        content = content.setdefault(key, {})
    content[field[-1]] = value


def metadata(target, english_sha, chosen, reviewed, notices):
    origins = {digest(candidate.origin): candidate.origin for candidate in chosen}
    selected = [origins[key] for key in sorted(origins)]
    if len(selected) == 1:
        provenance = selected[0].copy()
    else:
        provenance = {key: " | ".join(sorted({origin[key] for origin in selected}))
                      for key in (*PROVENANCE[:-1], "notice_text")}
        provenance["notice"] = "composed-" + digest(selected)
    if any(map(has_machine, selected)) and MACHINE_NOTICE not in provenance["notice_text"]:
        provenance["notice_text"] = MACHINE_NOTICE + " " + provenance["notice_text"]
    notice, notice_text = provenance["notice"], provenance.pop("notice_text")
    if notice in notices and notices[notice] != notice_text:
        notice = "source-" + digest([notice, notice_text])
        provenance["notice"] = notice
    notices[notice] = notice_text
    return dict(target=target, english_sha256=english_sha,
                review="reviewed" if reviewed else "provisional", **provenance)


def compose(args):
    candidates, excluded = defaultdict(list), defaultdict(list)
    decisions, matched = decision_rows(args.decisions), set()
    records, notices, entries, outside = {}, {}, [], set()
    seen = set()
    with args.context.open("rb") as context:
        header = decode(next(context, b""))
        require(set(header) == {"base", "corpus_tag"}, "expected native conversion-context header")
        for source in RANK:
            for tree in getattr(args, source):
                require(not args.output.resolve().is_relative_to(tree.resolve()),
                        "output must be outside input trees")
                read_tree(tree, source, header["corpus_tag"], candidates, excluded)
        indexed = defaultdict(set)
        for target, field in candidates.keys() | excluded.keys():
            indexed[target].add(field)
        for line in context:
            row = decode(line)
            target, english_sha = row["entry"]["id"], row["english_sha256"]
            require(target.startswith("ref/") and target not in seen and re.fullmatch(HEX, english_sha),
                    f"invalid or duplicate English target {target}")
            seen.add(target)
            core = "core-rulebook" in row["entry"]["source_ids"]
            if not core and not args.all_books:
                outside.add(target)
                continue
            fields = WORKBENCH["english_fields"](row)
            results = {}
            for field in sorted(fields.keys() | indexed.get(target, set())):
                key = target, field
                offered, rejected = [], list(excluded.get(key, []))
                for candidate in candidates.get(key, []):
                    issue = prd_scope_issue(candidate.origin, row["entry"], field, core, args.all_books)
                    if issue:
                        rejected.append((candidate, issue))
                    else:
                        offered.append(candidate)
                if field in fields:
                    results[field] = select(target, field, fields[field], english_sha,
                                            offered, rejected, decisions, matched)
                else:
                    history = [candidate_history(c, "unsupported-field") for c in offered]
                    history.extend(candidate_history(c, issue) for c, issue in rejected)
                    results[field] = None, False, "unsupported-field", history

            content, selected, lineage = {}, [], []
            protected = any(choice and choice.source == "accepted" for choice, _, _, _ in results.values())
            reviewed = True
            for field, (choice, approved, status, history) in results.items():
                if choice and protected and (not approved or choice.source == "machine"):
                    status, choice = "withheld-to-preserve-reviewed-record", None
                if choice:
                    put(content, field, choice.value)
                    selected.append(choice)
                    reviewed &= approved and choice.source != "machine"
                lineage.append(dict(field=list(field), selection=status, approved=bool(choice and approved),
                                    source=choice.origin if choice else None,
                                    field_sha256=digest(choice.value) if choice else None,
                                    candidates=sorted(history, key=STAGE["canonical"])))
            if selected:
                records[target] = metadata(target, english_sha, selected, reviewed, notices), content
            entries.append(dict(target=target, english_sha256=english_sha, fields=lineage))
    require(seen, "empty English conversion context")
    unmatched = [dict(target=t, field=list(f), english_sha256=e, field_sha256=v, provenance_sha256=p)
                 for t, f, e, v, p in sorted(decisions.keys() - matched)]
    sidecar = dict(format_version=1, locale="de", context=header,
                   scope="all-books" if args.all_books else "core-rulebook",
                   entries=sorted(entries, key=lambda e: e["target"]),
                   unmatched_decisions=unmatched, unknown_targets=sorted(indexed.keys() - seen),
                   outside_core_rulebook=sorted(indexed.keys() & outside))
    write_output(args.output, records, notices, sidecar)


def write_output(output, records, notices, sidecar):
    header = dict(format_version=1, locale="de", revision="composed-" + digest([records, notices]))
    output.mkdir(mode=0o700)
    editable = output / "editable"
    (editable / "records").mkdir(parents=True)
    toml = PILOT["toml_lines"]
    (editable / "pack.toml").write_text(
        toml(header) + "\n[notices]\n" + toml(dict(sorted((notices or {"english": "English fallback."}).items()))),
        encoding="utf-8")
    for target, (meta, content) in sorted(records.items()):
        path = editable / "records" / (sha256(target.encode()).hexdigest() + ".translation")
        path.write_text("+++\n" + toml(meta) + "+++\n" + PILOT["dump"](content), encoding="utf-8")
    (output / "lineage.json").write_text(PILOT["dump"](sidecar), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("context", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--all-books", action="store_true", help="include entries outside Core Rulebook")
    for name in (*RANK, "decisions"):
        parser.add_argument("--" + name, type=Path, action="append", default=[])
    try:
        compose(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"composition failed: {error}\n")


if __name__ == "__main__":
    main()
