//! The text of a chapter page as one list of pieces in reading order (#1184), and which piece the
//! page draws next.
//!
//! A piece is one row of the book tree: its heading and the text of its entry. The corpus writes
//! the text of a section into the section's own entry and, now and then, once more into the entry
//! above it, as a list of links or as a copy. On an entry page that is the only text there is. On
//! the chapter page the section follows a few lines later, so [`own_text`] leaves the copy out.

use cast_iron_schema::books::{Hide, listed_children, section_anchors};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, BookNode, EntryId, TableRow};
use std::collections::BTreeSet;

/// A text of this many characters or fewer can stand twice in a chapter by chance.
const TOO_SHORT_TO_COMPARE: usize = 30;

/// An entry above others with less text than this holds no copy of theirs.
const MAY_REPEAT: usize = 1500;

/// One section of a chapter. The first piece is the chapter itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The DOM id of the heading: the stable anchor of the row.
    pub id: String,
    pub title: String,
    /// How deep the section is in the chapter, which is 0 itself.
    pub depth: usize,
    /// The entry whose text the section prints.
    pub entry: Option<EntryId>,
    pub anchor: Option<String>,
    /// The first piece after the ones under this one.
    pub end: usize,
}

/// The pieces of a chapter, without the kinds that have a list of their own (`hide`).
pub fn pieces(chapter: &BookNode, path: &[usize], hide: Hide<'_>) -> Vec<Piece> {
    let anchors = section_anchors(chapter, path);
    let mut out = Vec::new();
    walk(chapter, 0, hide, &mut path.to_vec(), &mut out, &|path| {
        anchors.get(path).cloned().unwrap_or_default()
    });
    out
}

fn walk(
    node: &BookNode,
    depth: usize,
    hide: Hide<'_>,
    path: &mut Vec<usize>,
    out: &mut Vec<Piece>,
    id_of: &dyn Fn(&[usize]) -> String,
) {
    let at = out.len();
    out.push(Piece {
        id: id_of(path),
        title: node.title.clone(),
        depth,
        entry: node.entry.clone().filter(|entry| !hide(entry)),
        anchor: node.anchor.clone(),
        end: 0,
    });
    for index in listed_children(node, hide) {
        path.push(index);
        walk(&node.children[index], depth + 1, hide, path, out, id_of);
        path.pop();
    }
    out[at].end = out.len();
}

/// The words of a block, to compare it with another one.
fn words(block: &Block, out: &mut String) {
    let rows = |rows: &[TableRow], out: &mut String| {
        for cell in rows.iter().flat_map(|row| &row.cells) {
            out.push_str(&plain_text(&cell.content));
            out.push(' ');
        }
    };
    match block {
        Block::Heading { content, .. } | Block::Paragraph { content, .. } => {
            out.push_str(&plain_text(content));
        }
        Block::List { items, .. } => {
            for block in items.iter().flatten() {
                words(block, out);
            }
        }
        Block::Table(table) => {
            rows(&table.head, out);
            rows(&table.body, out);
            rows(&table.foot, out);
        }
        Block::Quote { content } => {
            for block in content {
                words(block, out);
            }
        }
        Block::StatBlock { rows, .. } => {
            for row in rows {
                out.push_str(&row.label);
                out.push_str(&plain_text(&row.value));
            }
        }
        Block::EntryLink { .. } => {}
    }
    out.push(' ');
}

/// The words of a block without its spaces and signs, or `None` for a heading, a link and a text
/// that is too short to tell.
fn mark_of(block: &Block) -> Option<String> {
    if matches!(block, Block::Heading { .. } | Block::EntryLink { .. }) {
        return None;
    }
    let mut text = String::new();
    words(block, &mut text);
    text.retain(char::is_alphanumeric);
    (text.chars().count() > TOO_SHORT_TO_COMPARE).then(|| text.to_lowercase())
}

/// Whether the text of an entry is long enough to repeat the text of the sections under it.
pub fn may_repeat(body: &[Block]) -> bool {
    let mut length = 0;
    for block in body {
        let mut text = String::new();
        words(block, &mut text);
        length += text.len();
    }
    length > MAY_REPEAT
}

/// The words of every text of `body`, for [`own_text`] of the entries above it.
pub fn marks(body: &[Block]) -> impl Iterator<Item = String> + '_ {
    body.iter().filter_map(mark_of)
}

/// What a section prints of its entry: the body without the title again, without the links to
/// sections that the chapter prints itself, and without a copy of their texts (`below`). A heading
/// that loses all its text goes too.
pub fn own_text(
    body: &[Block],
    title: &str,
    is_printed: impl Fn(&EntryId) -> bool,
    below: &BTreeSet<String>,
) -> Vec<Block> {
    let is_title = |block: &Block| {
        matches!(block, Block::Heading { content, .. }
            if plain_text(content).trim().eq_ignore_ascii_case(title.trim()))
    };
    let body = match body {
        [first, rest @ ..] if is_title(first) => rest,
        _ => body,
    };
    // The blocks that stay, and where some went.
    let mut out: Vec<Block> = Vec::with_capacity(body.len());
    // For each heading that is still open: its level, its place in `out`, and whether it lost text.
    let mut open: Vec<(u8, usize, bool)> = Vec::new();
    let close = |level: u8, open: &mut Vec<(u8, usize, bool)>, out: &mut Vec<Block>| {
        while let Some(&(above, at, lost)) = open.last()
            && above >= level
        {
            open.pop();
            if lost && at + 1 == out.len() {
                out.pop();
                if let Some(outer) = open.last_mut() {
                    outer.2 = true;
                }
            }
        }
    };
    for block in body {
        if let Block::Heading { level, .. } = block {
            close(*level, &mut open, &mut out);
            open.push((*level, out.len(), false));
            out.push(block.clone());
            continue;
        }
        let goes = match block {
            Block::EntryLink { target, .. } => is_printed(target),
            _ => mark_of(block).is_some_and(|mark| below.contains(&mark)),
        };
        if !goes {
            out.push(block.clone());
        } else if let Some(heading) = open.last_mut() {
            heading.2 = true;
        }
    }
    close(0, &mut open, &mut out);
    out
}

/// Which of the pieces that are not drawn (`waits`) the page draws next, for a reader at the piece
/// `here`: the one that they read, then the ones that come near first. A reader goes on more often
/// than back, so a piece above counts as three below.
pub fn next_piece(waits: &[bool], here: usize) -> Option<usize> {
    let away = |at: usize| match at.checked_sub(here) {
        Some(below) => below,
        None => (here - at) * 3,
    };
    (0..waits.len())
        .filter(|&at| waits[at])
        .min_by_key(|&at| away(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::Inline;

    fn id(text: &str) -> EntryId {
        EntryId::parse(text).unwrap()
    }

    fn node(title: &str, entry: Option<&str>, children: Vec<BookNode>) -> BookNode {
        let mut node: BookNode = serde_json::from_value(serde_json::json!({"title": title}))
            .expect("a node needs a title only");
        node.entry = entry.map(id);
        node.children = children;
        node
    }

    fn heading(level: u8, text: &str) -> Block {
        Block::Heading {
            level,
            anchor: None,
            content: vec![Inline::text(text)],
        }
    }

    fn paragraph(text: &str) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content: vec![Inline::text(text)],
        }
    }

    const LONG: &str = "A mounted combatant makes a Ride check to guide the mount in battle.";

    #[test]
    fn a_chapter_is_one_list_in_reading_order_without_the_kinds_that_have_a_list() {
        let chapter = node(
            "Combat",
            Some("ref/rule/combat"),
            vec![
                node(
                    "Damage",
                    Some("ref/rule/damage"),
                    vec![node("Healing", Some("ref/rule/healing"), vec![])],
                ),
                node("Cleave", Some("ref/feat/cleave"), vec![]),
                node("Speed", None, vec![]),
            ],
        );
        let hide = |id: &EntryId| id.as_str().starts_with("ref/feat/");
        let pieces = pieces(&chapter, &[3], &hide);
        let seen: Vec<(&str, usize, usize)> = pieces
            .iter()
            .map(|piece| (piece.title.as_str(), piece.depth, piece.end))
            .collect();
        assert_eq!(
            seen,
            [
                ("Combat", 0, 4),
                ("Damage", 1, 3),
                ("Healing", 2, 3),
                ("Speed", 1, 4)
            ]
        );
        assert_eq!(pieces[2].entry, Some(id("ref/rule/healing")));
        assert_eq!(pieces[3].entry, None);
        let ids: BTreeSet<&str> = cast_iron_sort::set_of(pieces.iter().map(|p| p.id.as_str()));
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn a_section_does_not_repeat_its_title_or_the_sections_under_it() {
        let body = [
            heading(2, "Mounted combat"),
            paragraph("Short."),
            heading(3, "Riding"),
            paragraph(LONG),
            heading(3, "More"),
            Block::EntryLink {
                target: id("ref/rule/spurs"),
                title: "Spurs".into(),
            },
            Block::EntryLink {
                target: id("ref/rule/elsewhere"),
                title: "Elsewhere".into(),
            },
        ];
        let below = cast_iron_sort::set_of(marks(&[paragraph(&format!("{LONG} "))]));
        let own = own_text(
            &body,
            "Mounted Combat",
            |target| target.as_str() == "ref/rule/spurs",
            &below,
        );
        assert_eq!(own, [body[1].clone(), body[4].clone(), body[6].clone()]);
    }

    #[test]
    fn a_heading_that_never_had_text_stays_and_one_that_lost_it_takes_the_outer_one_along() {
        let below = cast_iron_sort::set_of(marks(&[paragraph(LONG)]));
        let empty = [heading(2, "Table 1"), heading(2, "Table 2")];
        assert_eq!(own_text(&empty, "x", |_| false, &below), empty);
        let nested = [heading(2, "Outer"), heading(3, "Inner"), paragraph(LONG)];
        assert_eq!(own_text(&nested, "x", |_| false, &below), []);
    }

    #[test]
    fn a_short_text_is_no_copy() {
        assert_eq!(marks(&[paragraph("See the table.")]).count(), 0);
        assert!(!may_repeat(&[paragraph(LONG)]));
        assert!(may_repeat(&[paragraph(&LONG.repeat(30))]));
    }

    #[test]
    fn the_page_draws_near_the_reader_first_and_down_before_up() {
        let mut waits = vec![true; 6];
        let mut order = Vec::new();
        while let Some(next) = next_piece(&waits, 3) {
            waits[next] = false;
            order.push(next);
        }
        assert_eq!(order, [3, 4, 5, 2, 1, 0]);
        assert_eq!(next_piece(&waits, 0), None);
    }
}
