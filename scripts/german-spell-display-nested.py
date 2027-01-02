"""Accept only complete PRD statistic values with matching English semantics."""
from collections import defaultdict
from html import unescape
import re

# These pairs validate text printed on the page. Never synthesize a missing value.
FIELDS = {
    "Zeitaufwand": ("casting_time", {
        "1 standard action": ("1 Standard-Aktion",),
        "1 swift action": ("1 Schnelle Aktion",),
        "1 immediate action": ("1 Augenblickliche Aktion",),
        "1 round": ("1 Runde",), "3 rounds": ("3 Runden",),
        "1 minute": ("1 Minute",), "10 minutes": ("10 Minuten",), "1 hour": ("1 Stunde",),
    }),
    "Komponenten": ("components", {
        "S": ("G",), "V, S": ("V, G",), "V, S, DF": ("V, G, GF",),
        "V, S, M": ("V, G, M",), "V, DF": ("V, GF",),
    }),
    "Reichweite": ("range", {
        "touch": ("Berührung",), "personal": ("Persönlich",), "unlimited": ("Unbegrenzt",),
        "close (25 ft. + 5 ft./2 levels)": ("Nah (7,50 m + 1,50 m/2 Stufen)",),
        "medium (100 ft. + 10 ft./level)": ("Mittel (30 m + 3 m/Stufe)",),
        "long (400 ft. + 40 ft./level)": ("Lang (120 m + 12 m/Stufe)",),
    }),
    "Wirkungsdauer": ("duration", {
        "instantaneous": ("Augenblicklich",), "permanent": ("Permanent",),
        "concentration": ("Konzentration",),
        "1 round/level": ("1 Runde/Stufe",), "1 round/level (D)": ("1 Runde/Stufe (A)",),
        "1 minute/level": ("1 Minute/Stufe", "1 Min./Stufe"),
        "1 minute/level (D)": ("1 Minute/Stufe (A)", "1 Min./Stufe (A)"),
        "10 minutes/level": ("10 Minuten/Stufe", "10 Min./Stufe"),
        "1 hour/level": ("1 Stunde/Stufe",), "1 hour/level (D)": ("1 Stunde/Stufe (A)",),
    }),
    "Zauberresistenz": ("spell_resistance", {
        "yes": ("Ja",), "no": ("Nein",), "yes (harmless)": ("Ja (harmlos)",),
        "yes (object)": ("Ja (Gegenstand)",), "see text": ("siehe Text",),
    }),
}


def additions(header, fields, existing):
    """Only read a previously identified spell's header, never its description."""
    found = defaultdict(list)
    lines = header.split("<br>")
    for i, line in enumerate(lines):
        # Resistance normally shares a line with the saving throw.
        line = re.sub(r"^\s*<strong>Rettungswurf:</strong>[^<>]*;\s*(?=<strong>Zauberresistenz:)", "", line)
        match = re.fullmatch(r"\s*<strong>([^<>]+):</strong>(.*)", line, re.S)
        if match and match[1] in FIELDS:
            # Unlabelled continuations may change the meaning of the apparent value.
            complete = i + 1 == len(lines) or re.match(r"\s*<strong>[^<>]+:</strong>", lines[i + 1])
            found[match[1]].append(" ".join(unescape(match[2]).split()) if complete else None)
    result = {}
    for label, values in found.items():
        key, pairs = FIELDS[label]
        if key not in existing and len(values) == 1 and values[0] in pairs.get(fields.get(key), ()):
            result[key] = values[0]
    return result
