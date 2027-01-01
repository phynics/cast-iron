"""Strict HTML subset for local Foundry language-pack conversion."""

from dataclasses import dataclass, field
from html.parser import HTMLParser
import re
from urllib.parse import unquote


REFERENCE = re.compile(r"@(UUID|Compendium)\[([^\]\n]+)\](?:\{([^{}\n]+)\})?")
DICE = re.compile(r"\[\[(?:/r(?:oll)?\s+)?(\d{0,3}[dDwW](?:\d{1,4}|%)(?:\s*[+−-]\s*\d{1,4})?)\]\]")
SPECIAL = re.compile(r"@[A-Za-z]+(?:\[|\.[A-Za-z])|\[\[|\]\]|\]\{")
HEADINGS = {f"h{level}" for level in range(2, 7)}
INLINE = {"b": "strong", "strong": "strong", "i": "emphasis", "em": "emphasis"}
TAGS = set(INLINE) | HEADINGS | {"p", "br", "ul", "ol", "li", "table", "thead",
                                "tbody", "tr", "th", "td"}
PARAGRAPH_BOUNDARY = HEADINGS | {"p", "ul", "ol", "table"}


class Unsupported(ValueError):
    pass


@dataclass
class Node:
    tag: str
    at: str
    attrs: dict = field(default_factory=dict)
    children: list = field(default_factory=list)


class Tree(HTMLParser):
    def __init__(self, source):
        super().__init__(convert_charrefs=True)
        self.stack = [Node("document", "1:1")]
        self.feed(source)
        self.close()
        self.close_optional_paragraph({"document"})
        if len(self.stack) != 1:
            raise Unsupported(f"{self.stack[-1].at}: unclosed <{self.stack[-1].tag}>")

    def at(self):
        line, offset = self.getpos()
        return f"{line}:{offset + 1}"

    def close_optional_paragraph(self, parents):
        if len(self.stack) > 1 and self.stack[-1].tag == "p" and self.stack[-2].tag in parents:
            self.stack.pop()

    def handle_starttag(self, tag, attrs):
        allowed = {"id"} if tag in HEADINGS else set()
        if tag == "table" and attrs == [("border", "1")]:
            # This legacy appearance hint carries no table data.
            attrs = []
        if tag not in TAGS or any(name not in allowed or not value for name, value in attrs):
            raise Unsupported(f"{self.at()}: unsupported tag or attributes on <{tag}>")
        if len(dict(attrs)) != len(attrs) or len(self.stack) >= 64:
            raise Unsupported(f"{self.at()}: duplicate attributes or nesting limit")
        if tag in PARAGRAPH_BOUNDARY:
            self.close_optional_paragraph({"document", "li"})
        node = Node(tag, self.at(), dict(attrs))
        self.stack[-1].children.append(node)
        if tag != "br":
            self.stack.append(node)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag != "br":
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if tag == "li":
            self.close_optional_paragraph({"li"})
        # HTML treats a stray closing p in these positions as an empty p.
        if tag == "p" and self.stack[-1].tag in {"document", "li"}:
            return
        if len(self.stack) == 1 or self.stack[-1].tag != tag:
            raise Unsupported(f"{self.at()}: unexpected </{tag}>")
        self.stack.pop()

    def handle_data(self, data):
        self.stack[-1].children.append(data)

    def handle_decl(self, decl):
        raise Unsupported(f"{self.at()}: unsupported declaration")

    def unknown_decl(self, data):
        self.handle_decl(data)

    def handle_pi(self, data):
        self.handle_decl(data)


def text_nodes(text, resolve, at):
    result = []
    cursor = 0
    tokens = sorted([*REFERENCE.finditer(text), *DICE.finditer(text)], key=lambda m: m.start())
    for token in tokens:
        if token.start() < cursor:
            raise Unsupported(f"{at}: overlapping Foundry expressions")
        plain = text[cursor:token.start()]
        result.extend(literal(plain, at))
        if token.re is DICE:
            if text[token.end():token.end() + 1] == "{":
                raise Unsupported(f"{at}: labeled inline roll")
            result.append({"type": "text", "text": token[1]})
        else:
            form, address, label = token.groups()
            if token.end() < len(text) and text[token.end()] == "{":
                raise Unsupported(f"{at}: malformed label for {address}")
            if label is not None:
                link_label(label, at)
            result.append(resolve(form, address, label, at))
        cursor = token.end()
    result.extend(literal(text[cursor:], at))
    return result


def link_label(label, at):
    if not label.strip():
        raise Unsupported(f"{at}: blank link label")
    literal(label, at)
    return label


def literal(text, at):
    if SPECIAL.search(text) or any(ord(c) < 32 and c not in "\t\n\r" for c in text):
        raise Unsupported(f"{at}: unsupported Foundry expression or control character")
    return [{"type": "text", "text": text}] if text else []


def inlines(children, resolve, at):
    result = []
    for child in children:
        if isinstance(child, str):
            result.extend(text_nodes(child, resolve, at))
        elif child.tag == "br":
            result.append({"type": "break"})
        elif child.tag in INLINE:
            content = inlines(child.children, resolve, child.at)
            if content:
                result.append({"type": INLINE[child.tag], "content": content})
        else:
            raise Unsupported(f"{child.at}: unexpected <{child.tag}> in inline content")
    return result


def plain(nodes):
    output = []
    for node in nodes:
        match node["type"]:
            case "text":
                output.append(node["text"])
            case "link":
                output.append(node["label"])
            case "break":
                output.append(" ")
            case _:
                output.append(plain(node["content"]))
    return "".join(output)


def significant(children):
    return [child for child in children if not isinstance(child, str) or child.strip()]


def contains_tag(nodes, allowed, parent):
    children = significant(nodes)
    if any(isinstance(child, str) or child.tag not in allowed for child in children):
        raise Unsupported(f"{parent.at}: unexpected content in <{parent.tag}>")
    return children


def table(node, resolve):
    rows = []
    for child in contains_tag(node.children, {"thead", "tbody", "tr"}, node):
        if child.tag == "tr":
            rows.append(child)
        else:
            rows.extend(contains_tag(child.children, {"tr"}, child))
    result = []
    for index, row in enumerate(rows):
        cells = contains_tag(row.children, {"th"} if index == 0 else {"td"}, row)
        contents = []
        for cell in cells:
            children = significant(cell.children)
            if len(children) == 1 and isinstance(children[0], Node) and children[0].tag == "p":
                children = children[0].children
            contents.append(inlines(children, resolve, cell.at))
        result.append(contents)
    if len(result) < 2 or not result[0] or any(len(row) != len(result[0]) for row in result):
        raise Unsupported(f"{node.at}: table requires one header row and rectangular data")
    return {"type": "table", "headings": result[0], "rows": result[1:]}


def blocks(children, resolve, parent, *, sections=False):
    result, pending = [], []

    def flush():
        content = inlines(pending, resolve, parent.at)
        if plain(content).strip():
            result.append({"type": "paragraph", "content": content})
        pending.clear()

    for node in children:
        if isinstance(node, str) or node.tag in {*INLINE, "br"}:
            pending.append(node)
            continue
        flush()
        if node.tag == "p":
            content = inlines(node.children, resolve, node.at)
            if plain(content).strip():
                result.append({"type": "paragraph", "content": content})
        elif node.tag in {"ul", "ol"}:
            items = [blocks(item.children, resolve, item)
                     for item in contains_tag(node.children, {"li"}, node)]
            if not items or not all(items):
                raise Unsupported(f"{node.at}: empty list or item")
            result.append({"type": "list", "ordered": node.tag == "ol", "items": items})
        elif node.tag == "table":
            result.append(table(node, resolve))
        elif sections and node.tag in HEADINGS and "id" in node.attrs:
            def no_heading_link(form, address, label, at):
                raise Unsupported(f"{at}: section title cannot retain @{form}[{address}]")

            title = plain(inlines(node.children, no_heading_link, node.at)).strip()
            if not title:
                raise Unsupported(f"{node.at}: empty section title")
            result.append({"type": "section", "key": node.attrs["id"],
                           "level": int(node.tag[1]), "title": title})
        else:
            raise Unsupported(f"{node.at}: unrepresentable <{node.tag}>")
    flush()
    return result


def parse(source, resolve):
    root = Tree(source).stack[0]
    return blocks(root.children, resolve, root, sections=True)


def reference_record(form, address, records):
    base, separator, fragment = address.partition("#")
    if form == "UUID" and not base.startswith("Compendium."):
        return None, None
    parts = base.removeprefix("Compendium.").split(".")
    if len(parts) == 4 and parts[2] in {"Item", "Actor", "JournalEntry", "RollTable"}:
        parts.pop(2)
    # IDs take precedence over exact pack-local names. Embedded documents need
    # their own inventory entries, so never discard the tail of an address.
    record = ".".join(parts)
    if record not in records:
        if len(parts) != 3:
            return None, None
        matches = [key for key, row in records.items()
                   if row["pack"] == ".".join(parts[:2]) and row["title"] == parts[2]
                   and row["category"] != "folders"]
        if len(matches) != 1:
            return None, None
        record = matches[0]
    if separator and not fragment:
        return None, None
    return record, unquote(fragment) if separator else None


def journal_page_record(form, address, records):
    base, separator, fragment = address.partition("#")
    if separator and not fragment:
        return None, None
    if form == "UUID" and not base.startswith("Compendium."):
        return None, None
    match = re.fullmatch(
        r"([^.]+\.[^.]+)\.(?:JournalEntry\.)?([^.]+)\.JournalEntryPage\.([^.]+)",
        base.removeprefix("Compendium."))
    if not match:
        return None, None
    pack, journal, page = match.groups()
    # The pinned German module uses the runtime rules pack name. The pinned
    # export stores those journals under rules, with the same document/page IDs.
    if pack == "pf1.pf1e-rules" and f"{pack}.{journal}" not in records:
        pack = "pf1.rules"
    parent = f"{pack}.{journal}"
    if page not in records.get(parent, {}).get("pages", {}):
        return None, None
    return f"{parent}.{page}", unquote(fragment) if separator else None
