use super::*;
use crate::EntryId;

fn row(label: &str, value: &str) -> StatRow {
    StatRow {
        label: label.into(),
        value: vec![Inline::text(value)],
    }
}

fn block(rows: &[(&str, &str)]) -> Block {
    Block::StatBlock {
        title: None,
        rows: rows
            .iter()
            .map(|(label, value)| row(label, value))
            .collect(),
    }
}

fn titled(title: &str, rows: &[(&str, &str)]) -> Block {
    match block(rows) {
        Block::StatBlock { rows, .. } => Block::StatBlock {
            title: Some(title.into()),
            rows,
        },
        other => other,
    }
}

fn heading(level: u8, title: &str) -> Block {
    Block::Heading {
        level,
        anchor: None,
        content: vec![Inline::text(title)],
    }
}

/// `Label value / under` for each pair; `;` joins a line and `|` starts a cell of the strip.
fn drawn(parts: &[Part]) -> Vec<String> {
    let pair = |pair: &Pair| {
        let under: String = pair
            .under
            .iter()
            .map(|under| {
                let label = under.label.as_str();
                let space = if label.is_empty() { "" } else { " " };
                format!(" / {label}{space}{}", plain_text(&under.value))
            })
            .collect();
        let label = if pair.hidden { "" } else { pair.label.as_str() };
        format!("{label} {}{under}", plain_text(&pair.value))
            .trim()
            .to_string()
    };
    let mut out = Vec::new();
    for part in parts {
        match part {
            Part::Section(name) => out.push(format!("== {name}")),
            Part::Lines(lines) => out.extend(lines.iter().map(|line| {
                let glue = if line.kind == LineKind::Run {
                    " "
                } else {
                    "; "
                };
                line.pairs.iter().map(pair).collect::<Vec<_>>().join(glue)
            })),
            Part::Strip(_, cells) => out.extend(cells.iter().map(|cell| {
                let mark = if cell.wide { "||" } else { "|" };
                format!("{mark} {}", pair(cell))
            })),
        }
    }
    out
}

fn sound(body: &[Block]) -> BTreeMap<usize, Layout> {
    assert_eq!(faults(body), Vec::<String>::new());
    layouts(body)
}

#[test]
fn a_spell_keeps_its_school_in_one_line_and_closes_with_the_strip() {
    let body = [titled(
        "Spell statistics",
        &[
            ("School", "enchantment"),
            ("Subschool", "compulsion"),
            ("Level", "0: Bard"),
            ("Casting time", "1 standard action"),
            ("Components", "V, S, M (a pinch of wool)"),
            ("Range", "close (25 ft. + 5 ft./2 levels)"),
            ("Duration", "1 round/level (D); see text"),
            ("Saving throw", "Will negates (harmless)"),
            ("Spell resistance", "yes"),
            ("Target", "one creature"),
            ("Descriptors", "mind-affecting"),
            ("Oddity", "kept"),
        ],
    )];
    let layout = &sound(&body)[&0];
    assert!(layout.framed);
    assert_eq!(layout.title, None);
    assert_eq!(
        drawn(&layout.parts),
        [
            "School enchantment (compulsion) [mind-affecting]",
            "Level 0: Bard",
            "Components V, S, M (a pinch of wool)",
            "Oddity kept",
            "| Casting time 1 standard action",
            "| Range close / 25 ft. + 5 ft./2 levels",
            "| Duration 1 round/level (D) / see text",
            "| Saving throw Will negates / harmless / Spell resistance yes",
            "|| Target one creature",
        ]
    );
}

#[test]
fn a_remark_inside_a_value_stays_in_it() {
    for text in [
        "none or Will negates (harmless) and Fortitude half",
        "see text",
        "(D)",
    ] {
        let pair = peeled(&Row::new("Saving throw", &[Inline::text(text)]), "x");
        assert_eq!(plain_text(&pair.value), text);
        assert!(pair.under.is_empty());
    }
}

#[test]
fn a_monster_takes_its_strip_from_the_defense_block() {
    let body = [
        block(&[
            ("Challenge rating", "4"),
            ("Initiative", "+5"),
            ("Size", "large"),
            ("Type", "Magical beast"),
            ("Subtype", "Aquatic, Great Old One"),
            ("Alignment", "neutral"),
            ("Perception", "+12"),
            ("aura", "stench"),
            ("Senses", "Scent"),
            ("tremorsense", "60"),
            ("Experience points", "1,200"),
        ]),
        heading(3, "Defense"),
        block(&[
            ("Armor class", "15"),
            ("Touch", "10"),
            ("Flat-footed", "14"),
            ("AC modifiers", "+1 Dex"),
            ("Hit points", "47 (5d10+20)"),
            ("Fort", "+10"),
            ("Ref", "+5 (+6 vs. traps)"),
            ("Will", "+2; +4 vs. fear"),
            ("Evasion", "present"),
            ("Dr", "5/magic"),
        ]),
        heading(3, "Offense"),
        block(&[
            ("Speed", "30 ft."),
            ("Constrict", "1d6"),
            ("Melee", "bite +8"),
            ("Reach", "5"),
            ("Reach P", "10 ft. with bite"),
            ("Space", "2-1/2"),
        ]),
    ];
    let layouts = sound(&body);
    assert_eq!(
        drawn(&layouts[&0].parts),
        [
            "CR 4; XP 1,200",
            "Neutral Large magical beast (aquatic, Great Old One)",
            "Senses Scent; Tremorsense 60 ft.; Perception +12",
            "Aura stench",
            "| AC 15 / touch 10 / flat-footed 14",
            "| hp 47 / 5d10+20",
            "| Init +5",
            "| Fort +10",
            "| Ref +5",
            "| Will +2",
            "||  / Ref (+6 vs. traps) / +4 vs. fear"
                .replace("||  /", "|| /")
                .as_str(),
        ]
    );
    assert!(layouts[&0].framed && !layouts[&2].framed);
    assert_eq!(
        drawn(&layouts[&2].parts),
        ["AC modifiers +1 Dex", "Evasion present", "DR 5/magic"]
    );
    assert_eq!(
        drawn(&layouts[&4].parts),
        [
            "Speed 30 ft.",
            "Melee bite +8",
            "Space 2-1/2 ft.; Reach 5 ft. (10 ft. with bite)",
            "Constrict 1d6",
        ]
    );
}

#[test]
fn an_npc_reads_the_paragraph_above_and_the_compound_armor_class() {
    let body = [
        Block::Paragraph {
            style: Default::default(),
            content: vec![
                Inline::text("Elf fighter 5"),
                Inline::Break,
                Inline::text("CN Medium humanoid (elf)"),
            ],
        },
        block(&[
            ("Challenge rating", "4"),
            ("XP", "1,200"),
            ("Init", "+4"),
            ("Senses", "low-light vision; Perception +6"),
        ]),
        heading(3, "Defense"),
        block(&[
            (
                "AC",
                "15, touch 12, flat-footed 14 (+3 armor, +1 Dex); +4 dodge vs. giants",
            ),
            ("hp", "113 (13d6+65); fast healing 14"),
            ("Fort", "+7"),
            ("Ref", "+6"),
            ("Will", "+1"),
        ]),
        heading(3, "Statistics"),
        block(&[
            ("Str", "14"),
            ("Dex", "18"),
            ("Con", "-"),
            ("Int", "15"),
            ("Wis", "8"),
            ("Cha", "10"),
            ("Base Atk", "+5"),
            ("CMB", "+7"),
        ]),
    ];
    let layouts = sound(&body);
    assert_eq!(
        layouts[&0],
        Layout::default(),
        "the paragraph moved into the block"
    );
    assert_eq!(
        drawn(&layouts[&1].parts),
        [
            "CR 4; XP 1,200",
            "Elf fighter 5",
            "CN Medium humanoid (elf)",
            "Senses low-light vision; Perception +6",
            "| AC 15 / touch 12 / flat-footed 14",
            "| hp 113 / 13d6+65 / fast healing 14",
            "| Init +4",
            "| Fort +7",
            "| Ref +6",
            "| Will +1",
        ]
    );
    assert_eq!(
        drawn(&layouts[&3].parts),
        ["AC modifiers +3 armor, +1 Dex; +4 dodge vs. giants"]
    );
    assert_eq!(
        drawn(&layouts[&5].parts),
        [
            "| Str 14",
            "| Dex 18",
            "| Con —",
            "| Int 15",
            "| Wis 8",
            "| Cha 10",
            "Base Atk +5; CMB +7"
        ]
    );
}

#[test]
fn a_creature_in_one_block_gets_the_printed_sections() {
    let body = [block(&[
        ("CR", "9"),
        ("AC", "25, touch 14, flat-footed 21 (+4 Dex, +11 natural)"),
        ("hp", "92 (8d10+48)"),
        ("Fort", "+14"),
        ("Speed", "30 ft."),
        (
            "Ability Scores",
            "Str - (22 while corporeal), Dex 19, Con 22, Int 18, Wis 16, Cha 17",
        ),
        ("Treasure", "standard"),
        ("Mystery row", "kept"),
    ])];
    let layout = &sound(&body)[&0];
    assert_eq!(
        drawn(&layout.parts),
        [
            "CR 9",
            "| AC 25 / touch 14 / flat-footed 21",
            "| hp 92 / 8d10+48",
            "| Fort +14",
        ]
    );
    assert_eq!(
        drawn(&layout.below),
        [
            "== Defense",
            "AC modifiers +4 Dex, +11 natural",
            "== Offense",
            "Speed 30 ft.",
            "== Statistics",
            "| Str — / 22 while corporeal",
            "| Dex 19",
            "| Con 22",
            "| Int 18",
            "| Wis 16",
            "| Cha 17",
            "== Ecology",
            "Treasure standard",
            "Mystery row kept",
        ]
    );
}

#[test]
fn each_stat_set_has_its_own_strip_and_an_overview_has_none() {
    let set = |ac: &str| {
        [
            block(&[("Challenge rating", "1"), ("Size", "small")]),
            heading(3, "Defense"),
            block(&[("Armor class", ac), ("Hit points", "9")]),
        ]
    };
    let mut body = vec![heading(2, "Small")];
    body.extend(set("17"));
    body.push(heading(2, "Large"));
    body.extend(set("21"));
    let layouts = sound(&body);
    assert!(drawn(&layouts[&1].parts).contains(&"| AC 17".to_string()));
    assert!(drawn(&layouts[&5].parts).contains(&"| AC 21".to_string()));

    let overview = [block(&[("CR", "varies"), ("Speed", "60 ft.")])];
    let layout = &sound(&overview)[&0];
    assert_eq!(drawn(&layout.parts), ["CR varies"]);
    assert_eq!(drawn(&layout.below), ["== Offense", "Speed 60 ft."]);
}

#[test]
fn a_spell_list_has_a_line_for_each_level_or_use() {
    let mut per_day = row("Per day", "3/day: dispel magic");
    per_day.value.push(Inline::Break);
    per_day.value.push(Inline::text("1/day: "));
    per_day.value.push(Inline::Link {
        target: EntryId::parse("ref/spell/web").unwrap(),
        anchor: None,
        c: vec![Inline::text("web")],
    });
    let list = Block::StatBlock {
        title: Some("Spell-Like Abilities".into()),
        rows: vec![
            row("Caster level", "13"),
            row("Concentration", "+17"),
            row("At will", "daze"),
            row("Constant", "fly"),
            per_day,
            row("Domains", "Air"),
        ],
    };
    let body = [block(&[("CR", "7"), ("XP", "3,200")]), list];
    let layout = &sound(&body)[&1];
    assert_eq!(layout.title.as_deref(), Some("Spell-Like Abilities"));
    assert_eq!(
        drawn(&layout.parts),
        [
            "Caster level 13; Concentration +17",
            "Constant fly",
            "At will daze",
            "3/day dispel magic",
            "1/day web",
            "Domains Air",
        ]
    );
}

#[test]
fn the_other_strips_follow_their_labels() {
    let layout = |rows: &[(&str, &str)]| sound(&[block(rows)])[&0].clone();
    let trap = layout(&[
        ("Type", "Mechanical"),
        ("CR", "2"),
        ("Perception", "DC 20"),
        ("Disable Device", "DC 20"),
        ("Trigger", "location"),
        ("Effect", "Atk +15 ranged (1d6+6)"),
        ("Reset", "none"),
    ]);
    assert_eq!(
        drawn(&trap.parts),
        [
            "Type Mechanical",
            "CR 2",
            "| Perception DC 20",
            "| Disable Device DC 20",
            "| Trigger location",
            "| Reset none"
        ]
    );
    assert_eq!(drawn(&trap.below), ["Effect Atk +15 ranged (1d6+6)"]);

    let haunt = layout(&[
        ("CR", "11"),
        ("XP", "12,800"),
        ("Notice", "Perception DC 25 (to notice a shimmer)"),
        ("hp", "49"),
        ("Trigger", "proximity"),
        ("Reset", "1 day"),
    ]);
    assert_eq!(
        drawn(&haunt.parts),
        [
            "CR 11; XP 12,800",
            "| hp 49",
            "| Trigger proximity",
            "| Reset 1 day",
            "|| Notice Perception DC 25 (to notice a shimmer)",
        ]
    );

    let drug = layout(&[
        ("Type", "injury"),
        ("Addiction", "minor"),
        ("Fortitude DC", "18"),
        ("Price", "50 gp"),
        ("Effect", "1 hour"),
        ("Damage", "Constitution 1d2"),
    ]);
    assert_eq!(
        drawn(&drug.parts),
        [
            "Type injury",
            "Price 50 gp",
            "| Fortitude DC 18",
            "| Damage Constitution 1d2",
            "| Addiction minor"
        ]
    );

    let weapon = layout(&[
        ("Cost", "15 gp"),
        ("Weight", "4 lbs."),
        ("Damage", "1d6 (small), 1d8 (medium)"),
        ("Critical", "19-20/×2"),
        ("Range", "-"),
    ]);
    assert_eq!(
        drawn(&weapon.parts),
        [
            "Cost 15 gp; Weight 4 lbs.",
            "Range -",
            "| Damage 1d6 (small), 1d8 (medium)",
            "| Critical 19-20/×2"
        ]
    );

    let cloak = layout(&[
        ("Aura", "faint abjuration"),
        ("CL", "5th"),
        ("Slot", "shoulders"),
    ]);
    assert_eq!(
        drawn(&cloak.parts),
        ["Aura faint abjuration; CL 5th", "Slot shoulders"]
    );
}

#[test]
fn a_value_that_is_only_a_dash_is_a_line_and_no_cell() {
    let parts = |rows: &[(&str, &str)]| drawn(&sound(&[block(rows)])[&0].parts);
    // Without a value there is no strip.
    assert_eq!(
        parts(&[("Damage", "-"), ("Critical", "—"), ("Range", "–")]),
        ["Damage -", "Critical —", "Range –"]
    );
    assert_eq!(
        parts(&[
            ("Casting time", "1 round"),
            ("Range", "-"),
            ("Saving throw", "-"),
            ("Spell resistance", "no"),
            ("Target", "-"),
        ]),
        [
            "Range -",
            "Saving throw -",
            "Target -",
            "| Casting time 1 round",
            "| Spell resistance no",
        ]
    );
    // The six scores and the vitals keep their places, as the books print them.
    assert_eq!(
        parts(&[
            ("CR", "1"),
            ("AC", "10"),
            ("hp", "9"),
            ("Fort", "-"),
            ("Ref", "+1"),
        ]),
        ["CR 1", "| AC 10", "| hp 9", "| Fort -", "| Ref +1"]
    );
}

#[test]
fn a_poison_sold_as_an_item_takes_its_paragraphs_into_the_block() {
    let line = |label: &str, value: &str| Block::Paragraph {
        style: Default::default(),
        content: vec![
            Inline::Strong {
                c: vec![Inline::text(label)],
            },
            Inline::text(value),
        ],
    };
    let body = [
        block(&[("Price", "120 gp"), ("Weight", "—")]),
        line("Type:", " Poison (Ingested)"),
        line("Save:", " Fortitude DC 13"),
        line("Effect:", " Constitution damage 1d2"),
        line("Cure:", " 1 save"),
        line("Note:", " prose stays"),
    ];
    let layouts = sound(&body);
    assert_eq!(
        drawn(&layouts[&0].parts),
        [
            "Price 120 gp; Weight —",
            "Type Poison (Ingested)",
            "| Save Fortitude DC 13",
            "| Cure 1 save"
        ]
    );
    assert_eq!(
        drawn(&layouts[&0].below),
        ["Effect Constitution damage 1d2"]
    );
    assert_eq!(layouts[&4], Layout::default());
    assert!(!layouts.contains_key(&5));
}

#[test]
fn a_later_block_under_a_heading_has_no_rules_of_its_own() {
    let body = [
        block(&[("Aura", "faint"), ("CL", "5th")]),
        heading(3, "Construction"),
        block(&[("Requirements", "Forge Ring"), ("Cost", "5 gp")]),
    ];
    let layouts = sound(&body);
    assert!(layouts[&0].framed && !layouts[&2].framed);
}

#[test]
fn a_part_of_a_value_keeps_its_links_and_marks() {
    let link = |text: &str| Inline::Link {
        target: EntryId::parse("ref/umr/grab").unwrap(),
        anchor: None,
        c: vec![Inline::text(text)],
    };
    let value = vec![Inline::text("one (two "), link("three"), Inline::text(")")];
    assert_eq!(
        cut(&value, 5, 14),
        vec![Inline::text("two "), link("three")]
    );
    assert_eq!(cut(&value, 0, 3), vec![Inline::text("one")]);
    assert_eq!(cut(&value, 9, 11), vec![link("th")]);
}

#[test]
fn a_heading_whose_rows_all_stand_in_the_strip_goes() {
    let body = [
        heading(2, "Shopkeep"),
        block(&[("CR", "1"), ("Init", "+0")]),
        heading(3, "Defense"),
        block(&[("AC", "10"), ("hp", "13 (3d8)"), ("Fort", "+1")]),
        heading(3, "Offense"),
        block(&[("Speed", "30 ft.")]),
    ];
    let layouts = sound(&body);
    assert!(layouts[&2].draws_nothing());
    assert!(layouts[&3].draws_nothing());
    assert!(!layouts.contains_key(&0) && !layouts.contains_key(&4));

    // A heading with one row left stays, and so does one that the corpus leaves empty.
    let body = [
        block(&[("CR", "1")]),
        heading(3, "Defense"),
        block(&[("AC", "10"), ("hp", "13"), ("DR", "5/magic")]),
        heading(3, "Habitat"),
    ];
    let layouts = sound(&body);
    assert!(!layouts.contains_key(&1) && !layouts.contains_key(&3));
    assert_eq!(bare_headings(&body), ["Habitat"]);
}

#[test]
fn an_unknown_row_stands_in_the_section_of_the_row_before_it() {
    let body = [
        heading(4, "Defense"),
        block(&[
            ("AC", "2"),
            ("Hardness", "20"),
            ("hp", "1,200 (599)"),
            ("Base Save", "+0"),
        ]),
    ];
    let layouts = sound(&body);
    // The heading above names the section, so the block does not repeat it.
    assert_eq!(drawn(&layouts[&1].parts), ["| AC 2", "| hp 1,200 / 599"]);
    assert_eq!(drawn(&layouts[&1].below), ["Hardness 20", "Base Save +0"]);

    let body = [block(&[
        ("CR", "1"),
        ("Acquired", "by a bite"),
        ("AC", "10"),
        ("hp", "9"),
        ("Speed", "30 ft."),
        ("Draft", "2 horses"),
    ])];
    let layouts = sound(&body);
    assert_eq!(
        drawn(&layouts[&0].parts),
        ["CR 1", "Acquired by a bite", "| AC 10", "| hp 9"]
    );
    assert_eq!(
        drawn(&layouts[&0].below),
        ["== Offense", "Speed 30 ft.", "Draft 2 horses"]
    );
}

#[test]
fn the_proof_counts_words_for_each_row_and_part_of_the_page() {
    let mut tally = Tally::default();
    tally.words(0, "Speed", "20 ft., fly", -1);
    tally.words(0, "speed", "20 ft.", 1);
    let count = |tally: &Tally, at: usize, row: &str, word: &str| {
        tally.counts[&(at, row.to_string(), word.to_string())]
    };
    assert_eq!(count(&tally, 0, "speed", "fly"), -1);
    assert_eq!(count(&tally, 0, "speed", "20"), 0);
    // The right value under another label, or in another stat set, is no match.
    tally.words(0, "Space", "10", -1);
    tally.words(0, "Reach", "10", 1);
    tally.words(1, "Space", "10", 1);
    assert_eq!(count(&tally, 0, "space", "10"), -1);
    assert_eq!(count(&tally, 0, "reach", "10"), 1);
    assert_eq!(count(&tally, 1, "space", "10"), 1);
}

#[test]
fn the_proof_takes_a_label_only_for_its_own_row() {
    let named = |label: &str, row: &str| {
        names_its_row(&Pair {
            label: label.into(),
            rows: vec![row.into()],
            ..Pair::default()
        })
    };
    assert!(named("Feats", "feats"));
    assert!(named("AC", "Armor class"));
    assert!(named("Dmg (M)", "Weapon: Dmg (M)"));
    assert!(!named("Ref", "Fort"));
    assert!(!named("Reach", "Space"));
}
