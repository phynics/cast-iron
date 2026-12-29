"""Pure license-basis checks used by the publication screen."""

from pathlib import Path

COMMUNITY_USE = "legal#community-use"


def cup_publications(license_rows):
    """Return the publications whose reviewed legal basis names the Community Use Policy.

    `license_rows` are the `publication_licenses` rows of the corpus `legal.toml`.
    """
    return {
        row["publication_id"]
        for row in license_rows
        if COMMUNITY_USE in row["license_refs"]
    }


def has_license_basis(entry, cup_sources):
    """Return whether an entry carries a reviewed license basis.

    An entry with the OGL reference passes. A Community Use only entry (decision
    2026-11-18, Paizo Blog source bases) passes only when it carries the Community
    Use path, cites at least one source, and every source it cites is in
    `cup_sources`. Whether each source is reviewed at all is a separate check.
    """
    if "ogl-1.0a" in entry["license_refs"]:
        return True
    source_ids = entry["source_ids"]
    return (
        COMMUNITY_USE in entry["license_refs"]
        and bool(source_ids)
        and all(source in cup_sources for source in source_ids)
    )


def is_topic_page(entry):
    """Return whether an entry is a topic page, the only kind of entry without a source.

    A topic page is a rules page with the tag `topic-index` that only lists entries of
    several books (`crates/schema/src/topics.rs`; `corpus-check` holds the whole rule).
    """

    def lists_entries(value):
        if isinstance(value, dict):
            return value.get("t") == "entry_link" or any(map(lists_entries, value.values()))
        return isinstance(value, list) and any(map(lists_entries, value))

    return (
        entry.get("kind") == "rule"
        and "topic-index" in entry.get("tags", [])
        and not entry["source_ids"]
        and not entry.get("sources")
        and lists_entries(entry.get("body", []))
    )


def entry_issues(entry, known_sources, cup_sources):
    """Return the screen's source and license diagnostics for one entry.

    The two checks are independent: a source missing from the reviewed catalog
    reports only `Unreviewed source`, and a missing license basis reports only
    `Missing OGL reference`. A topic page has no source, and it still needs the
    license basis.
    """
    issues = []
    has_sources = bool(entry["source_ids"]) or is_topic_page(entry)
    if not has_sources or not set(entry["source_ids"]) <= known_sources:
        issues.append(f"Unreviewed source: {entry['id']}")
    if not has_license_basis(entry, cup_sources):
        issues.append(f"Missing OGL reference: {entry['id']}")
    return issues

def coverage_issues(report):
    """Check every published ledger reason, including prose without a URL."""
    table = Path(__file__).resolve().parents[1] / "sources/coverage-reasons.tsv"
    allowed = {row.split("\t")[1] for row in table.read_text(encoding="utf8").splitlines()[1:]}
    allowed.add("Other reasons")
    issues = []
    for name in ("excluded", "rejected", "resolved"):
        labels = {"Included in the library"} if name == "resolved" else allowed
        for row in report.get(name, []):
            if row.get("reason") not in labels:
                issues.append(f"Unreviewed coverage reason in {name} at {row.get('path')}")
    return issues
