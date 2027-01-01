"""Compare two private German trees against the same English snapshot."""
import argparse
from collections import Counter, defaultdict
from pathlib import Path
import runpy

R = runpy.run_path(str(Path(__file__).with_name("german-review-nested.py")))
require = R["require"]
has_machine = runpy.run_path(str(Path(__file__).with_name("german-compose-nested.py")))["has_machine"]
TARGETS = {"spell": 1600}


def current(row, records):
    target = row["entry"]["id"]
    if target not in records:
        return {}
    _, meta, content, provenance = records[target]
    require(not has_machine(provenance), f"machine translation on {target}")
    require(meta["english_sha256"] == row["english_sha256"], f"stale translation {target}")
    require(meta["review"] in ("reviewed", "provisional"), f"unexpected review state {target}")
    return R["german_fields"](content)


def tally(row, values, records, counts):
    counts["ids"] += 1
    if values:
        counts["any"] += 1
        meta = records[row["entry"]["id"]][1]
        counts[meta["review"]] += 1
        counts["title_only"] += int(set(values) == {("title",)})
    counts["titles"] += int(("title",) in values)
    counts["bodies"] += int(("body",) in values)
    counts["section_bodies"] += sum(k[0] == "sections" and k[-1] == "body" for k in values)
    counts["sections"] += len({k[1] for k in values if k[0] == "sections"})
    counts["display"] += sum(k[0] == "display" for k in values)
    counts["paragraphs"] += sum(k[0] == "paragraphs" for k in values)
    counts["any_prose"] += int(any(k[-1] == "body" or k[0] == "paragraphs" for k in values))


def progress(rows, baseline, candidate, lineage=None):
    groups = defaultdict(lambda: dict(before=Counter(), after=Counter(), eligible=Counter()))
    seen, changes, gaps, sources = set(), [], [], Counter()
    for row in rows:
        entry = row["entry"]
        key = entry["id"]
        require(key not in seen, f"duplicate ID {key}")
        seen.add(key)
        eligible = R["english_fields"](row)
        old, new = current(row, baseline), current(row, candidate)
        require((old.keys() | new.keys()) <= eligible.keys(), f"unknown field on {key}")
        core = "core-rulebook" in entry["source_ids"]
        books = sorted({"book/" + book for book in entry["source_ids"]})
        for name in ["all", "kind/" + entry["kind"], *books] + (["core"] if core else []):
            group = groups[name]
            tally(row, old, baseline, group["before"])
            tally(row, new, candidate, group["after"])
            group["eligible"]["initial_body"] += int(("body",) in eligible)
            group["eligible"]["mixed_entries"] += int(any(k[0] == "paragraphs" for k in eligible))
            group["eligible"]["any_prose"] += int(any(k[-1] == "body" or k[0] == "paragraphs" for k in eligible))
            group["eligible"]["all_supported_fields_present"] += int(new.keys() == eligible.keys())
        if core and eligible.keys() - new.keys():
            gaps.append(dict(target=key, missing=sorted(eligible.keys() - new.keys())))
        for path in sorted(old.keys() | new.keys()):
            if new.get(path) != old.get(path):
                status = "added" if path not in old else "lost" if path not in new else "changed"
                changes.append(dict(target=key, kind=entry["kind"], field=path, status=status))
        if lineage is not None:
            link = lineage.get(key)
            require(link and link["english_sha256"] == row["english_sha256"], f"missing lineage {key}")
            bound = {}
            for field in link["fields"]:
                path = tuple(field["field"])
                require(path not in bound, f"duplicate lineage path {key}")
                bound[path] = field["field_sha256"]
                if bound[path] is not None:
                    require(field["selection"] != "machine", f"machine field on {key}")
                    sources[field["selection"]] += 1
            require({k: v for k, v in bound.items() if v is not None} ==
                    {k: R["digest"](v) for k, v in new.items()}, f"lineage mismatch {key}")
    require(seen and baseline.keys() <= seen and candidate.keys() <= seen, "unknown tree target")
    require(lineage is None or lineage.keys() == seen, "lineage target mismatch")
    goals = {"titles": 9000, "bodies": 4000}
    remaining = {field: max(0, goal - groups["all"]["after"][field]) for field, goal in goals.items()}
    per_kind = {}
    for kind, goal in TARGETS.items():
        group = groups.get("kind/" + kind)
        if group:
            per_kind[kind] = dict(goal=goal, remaining=max(0, goal - group["after"]["bodies"]),
                                  beyond_format=max(0, goal - group["eligible"]["initial_body"]))
    return dict(groups=groups, goals=goals, remaining=remaining, body_goals=per_kind, core_gaps=gaps,
                source_fields=sources, changes=changes, change_counts=Counter(c["status"] for c in changes))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("context", "baseline", "candidate", "out"):
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--lineage", type=Path)
    args = parser.parse_args()
    with args.context.open("rb") as source:
        header = R["STAGE"]["decode"](next(source))
    lineage = None
    if args.lineage:
        data = R["read_json"](args.lineage)
        require(data["context"] == header and data["locale"] == "de" and data["format_version"] == 1,
                "lineage for another snapshot")
        lineage = {r["target"]: r for r in data["entries"]}
        require(len(lineage) == len(data["entries"]), "duplicate lineage entries")
    report = progress(R["context_rows"](args.context), R["read_tree"](args.baseline)[1],
                      R["read_tree"](args.candidate)[1], lineage)
    with args.out.open("x", encoding="utf-8") as target:
        target.write(R["PILOT"]["dump"]({"context": header, **report}))


if __name__ == "__main__":
    main()
