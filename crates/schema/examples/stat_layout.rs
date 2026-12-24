//! Prints how the statistics of entries draw, to read a layout without a browser:
//!
//! ```sh
//! cargo run -p cast-iron-schema --example stat_layout -- <entries dir> ref/monster/owlbear …
//! ```

use cast_iron_schema::headings::plain_text;
use cast_iron_schema::stat_layout::{LineKind, Pair, Part, layouts};
use cast_iron_schema::{Block, RuleEntry};

fn pair(pair: &Pair) -> String {
    let label = match pair.hidden {
        true => format!("‹{}›", pair.label),
        false => pair.label.clone(),
    };
    let under: String = pair
        .under
        .iter()
        .map(|under| format!(" / {} {}", under.label, plain_text(&under.value)))
        .collect();
    format!("{label}: {}{under}", plain_text(&pair.value))
}

fn show(parts: &[Part]) {
    for part in parts {
        match part {
            Part::Section(name) => println!("  == {name}"),
            Part::Lines(lines) => {
                for line in lines {
                    let indent = if line.kind == LineKind::Sub {
                        "    "
                    } else {
                        "  "
                    };
                    let pairs: Vec<String> = line.pairs.iter().map(pair).collect();
                    println!("{indent}{}", pairs.join("; "));
                }
            }
            Part::Strip(kind, cells) => {
                for cell in cells {
                    let wide = if cell.wide { " (row)" } else { "" };
                    println!("  | {kind:?}{wide} {}", pair(cell));
                }
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("the entries directory");
    let ids: Vec<String> = args.collect();
    for file in std::fs::read_dir(dir).expect("the entries directory") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|end| end != "json") {
            continue;
        }
        let text = std::fs::read(&path).expect("a shard");
        let entries: Vec<RuleEntry> = serde_json::from_slice(&text).expect("entries");
        for entry in entries
            .iter()
            .filter(|entry| ids.contains(&entry.id.to_string()))
        {
            println!("\n##### {} ({})", entry.title, entry.id);
            let layouts = layouts(&entry.body);
            for (index, block) in entry.body.iter().enumerate() {
                match (layouts.get(&index), block) {
                    (Some(layout), _) => {
                        if let Some(title) = &layout.title {
                            println!("  title {title}");
                        }
                        println!("  ---- framed {}", layout.framed);
                        show(&layout.parts);
                        println!("  ----");
                        show(&layout.below);
                    }
                    (None, Block::Heading { content, .. }) => println!("# {}", plain_text(content)),
                    _ => {}
                }
            }
        }
    }
}
