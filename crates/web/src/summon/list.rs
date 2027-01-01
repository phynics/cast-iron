//! The spell supplies the rows and their order. Only the spelling-to-id crosswalk
//! lives in the client. New wording stays visible for review until it has a match.

use super::Stats;
use cast_iron_schema::{Block, EntryId, Inline, RuleEntry, TypedFields, headings::plain_text};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spell {
    pub nature: bool,
    pub level: u8,
}

impl Spell {
    pub fn read(id: &EntryId) -> Option<Self> {
        let (stem, level) = id.as_str().rsplit_once('-')?;
        let nature = match stem {
            "ref/spell/summon-monster" => false,
            "ref/spell/summon-natures-ally" => true,
            _ => return None,
        };
        let level = level.parse().ok()?;
        (1..=9).contains(&level).then_some(Self { nature, level })
    }

    pub fn base(self) -> EntryId {
        EntryId::parse(if self.nature {
            "ref/spell/summon-natures-ally-1"
        } else {
            "ref/spell/summon-monster-1"
        })
        .expect("Core spell id")
    }

    pub fn slots(self, row: &Row) -> usize {
        if self.nature || !row.marked() {
            return 1;
        }
        match self.level - row.level {
            0 => 1,
            1 => 3,
            _ => 5,
        }
    }

    pub fn quantity(self, list: u8) -> &'static str {
        match self.level - list {
            0 => "One creature",
            1 => "1d3 of one kind",
            _ => "1d4+1 of one kind",
        }
    }

    pub fn rows(self, body: &[Block]) -> Option<Vec<Row>> {
        let table = body.iter().find_map(|b| match b {
            Block::Table(t)
                if t.head
                    .first()?
                    .cells
                    .iter()
                    .map(|c| plain_text(&c.content))
                    .eq(["Level", "Creature", "Subtype"]) =>
            {
                Some(t)
            }
            _ => None,
        })?;
        let mut rows = Vec::new();
        for r in &table.body {
            let [level, label, subtype] = r.cells.as_slice() else {
                return None;
            };
            let level = plain_text(&level.content).parse().ok()?;
            if !(1..=9).contains(&level) {
                return None;
            }
            if level <= self.level {
                let label = plain_text(&label.content);
                let key = label.trim_end_matches('*').to_ascii_lowercase();
                rows.push(Row {
                    level,
                    label,
                    subtype: plain_text(&subtype.content),
                    ids: targets(&key),
                    review: review(&key).into(),
                });
            }
        }
        if let Some(extra) = self.alternative(body) {
            rows.push(extra);
        }
        (1..=self.level)
            .all(|l| rows.iter().any(|r| r.level == l))
            .then_some(rows)
    }
    /// Some publications add an option in a quoted note after the table.
    /// Require its reviewed link and spell level in this installed library.
    fn alternative(self, body: &[Block]) -> Option<Row> {
        fn linked(items: &[Inline], id: &EntryId) -> bool {
            items.iter().any(|item| match item {
                Inline::Link { target, .. } => target == id,
                Inline::Em { c } | Inline::Strong { c } => linked(c, id),
                _ => false,
            })
        }
        let (level, label, spell, path) = if self.nature {
            (4, "Anhana", "summon nature's ally IV", "ref/monster/anhana")
        } else {
            (5, "Agrawgh", "summon monster V", "ref/monster/agrawgh")
        };
        if self.level < level {
            return None;
        }
        let id = EntryId::parse(path).ok()?;
        let mut review = body.iter().find_map(|block| {
            let Block::Quote { content } = block else {
                return None;
            };
            content.iter().find_map(|b| match b {
                Block::Paragraph { content, .. } if linked(content, &id) => {
                    Some(plain_text(content))
                }
                _ => None,
            })
        })?;
        if !review.contains(spell) {
            return None;
        }
        if self.level > level {
            review.push_str(" Check whether this alternative extends to higher-level castings.");
        }
        Some(Row {
            level,
            label: label.into(),
            subtype: "-".into(),
            ids: vec![id],
            review,
        })
    }
}

#[derive(Clone)]
pub(crate) struct Row {
    pub level: u8,
    pub label: String,
    pub subtype: String,
    pub ids: Vec<EntryId>,
    pub review: String,
}

impl Row {
    pub fn marked(&self) -> bool {
        self.label.ends_with('*')
    }
    pub fn note(&self) -> String {
        let mut notes = vec![];
        if self.subtype != "-" {
            notes.push(self.subtype.as_str());
        }
        if !self.review.is_empty() {
            notes.push(&self.review);
        }
        notes.join(" · ")
    }
}

fn review(key: &str) -> &'static str {
    match key {
        "ant, giant (worker)" => {
            "Worker variant of the printed soldier. CR −1, no grab or sting, single bite at 1½ Strength."
        }
        "ant, giant (drone)" => {
            "Drone variant of the printed soldier. Includes Advanced and flight. Check the poison DC by hand."
        }
        "viper (snake)" => "Two possible matches. Check which snake the spell means.",
        "mephit (any)" => "Choose a mephit type in the entry and check its abilities by hand.",
        "pixie (w/irresistible dance and sleep arrows)" => {
            "Check irresistible dance and sleep arrows against the standard pixie below."
        }
        k if k.starts_with("elemental (") => {
            "Choose an element. Check any additional kinds with your GM."
        }
        _ => "",
    }
}

fn targets(key: &str) -> Vec<EntryId> {
    if let Some(rank) = key
        .strip_prefix("elemental (")
        .and_then(|r| r.strip_suffix(')'))
        && matches!(
            rank,
            "small" | "medium" | "large" | "huge" | "greater" | "elder"
        )
    {
        return ["air", "earth", "fire", "water"]
            .into_iter()
            .filter_map(|element| {
                EntryId::parse(format!(
                    "ref/carried/bestiary/monsters/elemental/{element}/{rank}"
                ))
                .ok()
            })
            .collect();
    }
    let ids: &[&str] = match key {
        "ankylosaurus (dinosaur)" => &["dinosaur-ankylosaurus"],
        "ant, giant (drone)" => &["ant-giant-ant"],
        "ant, giant (soldier)" => &["ant-giant-ant"],
        "ant, giant (worker)" => &["ant-giant-ant"],
        "ape" => &["ape-gorilla"],
        "astral deva (angel)" => &["angel-astral-deva"],
        "aurochs (herd animal)" => &["herd-animal-aurochs"],
        "babau (demon)" => &["demon-babau"],
        "barbed devil" => &["devil-barbed-devil-hamatula"],
        "bearded devil" => &["devil-bearded-devil-barbazu"],
        "bebilith" => &["bebilith"],
        "bison (herd animal)" => &["herd-animal-bison"],
        "boar" => &["boar"],
        "bone devil" => &["devil-bone-devil-osyluth"],
        "brachiosaurus (dinosaur)" => &["dinosaur-brachiosaurus"],
        "bralani azata" => &["azata-bralani"],
        "bulette" => &["bulette"],
        "cheetah" => &["cat-cheetah"],
        "cloud giant" => &["giant-cloud-giant"],
        "constrictor snake" => &["snake-constrictor-snake"],
        "crocodile" => &["crocodile"],
        "cyclops" => &["cyclops"],
        "deinonychus (dinosaur)" => &["dinosaur-deinonychus"],
        "dire ape" => &["ape-dire-ape-gigantopithecus"],
        "dire bat" => &["bat-dire-bat"],
        "dire bear" => &["bear-dire-bear-cave-bear"],
        "dire boar" => &["boar-dire-boar-daeodon"],
        "dire crocodile" => &["crocodile-dire-crocodile"],
        "dire lion" => &["lion-dire-lion-spotted-lion"],
        "dire rat" => &["rat-dire-rat"],
        "dire shark" => &["shark-dire-shark-megalodon"],
        "dire tiger" => &["tiger-dire-tiger-smilodon"],
        "dire wolf" => &["wolf-dire-wolf"],
        "dog" => &["dog"],
        "dolphin" => &["dolphin"],
        "dolphin (orca)" => &["dolphin-orca"],
        "dretch (demon)" => &["demon-dretch"],
        "eagle" => &["eagle"],
        "elasmosaurus (dinosaur)" => &["dinosaur-elasmosaurus"],
        "electric eel" => &["eel-electric-eel"],
        "elephant" => &["elephant"],
        "erinyes (devil)" => &["devil-erinyes"],
        "ettin" => &["ettin"],
        "fire beetle" => &["beetle-fire-beetle"],
        "fire giant" => &["giant-fire-fire-giant"],
        "frog, poison" => &["frog-poison-frog"],
        "frost giant" => &["giant-frost-frost-giant"],
        "ghaele azata" => &["azata-ghaele"],
        "giant centipede" => &["centipede-giant-centipede"],
        "giant crab" => &["crab-giant-crab"],
        "giant frog" => &["frog-giant-frog"],
        "giant moray eel" => &["eel-giant-moray-eel"],
        "giant octopus" => &["octopus-giant-octopus"],
        "giant scorpion" => &["scorpion-giant-scorpion"],
        "giant spider" => &["spider-giant-spider"],
        "giant squid" => &["squid-giant-squid"],
        "giant stag beetle" => &["beetle-giant-stag-beetle"],
        "giant wasp" => &["wasp-giant-wasp"],
        "girallon" => &["girallon"],
        "glabrezu (demon)" => &["demon-glabrezu"],
        "goblin dog" => &["goblin-dog"],
        "griffon" => &["griffon"],
        "grizzly bear" => &["bear-grizzly-bear"],
        "hell hound" => &["hell-hound"],
        "hezrou (demon)" => &["demon-hezrou"],
        "hill giant" => &["giant-hill-giant"],
        "horse" => &["horse"],
        "hound archon" => &["archon-hound-archon"],
        "hyena" => &["hyena"],
        "ice devil" => &["devil-ice-devil-gelugon"],
        "invisible stalker" => &["invisible-stalker"],
        "kyton" => &["kyton"],
        "lantern archon" => &["archon-lantern-archon"],
        "lemure (devil)" => &["devil-lemure"],
        "leopard (cat)" => &["cat-leopard"],
        "lillend azata" => &["azata-lillend"],
        "lion" => &["lion"],
        "manticore" => &["manticore"],
        "mastodon (elephant)" => &["elephant-mastodon"],
        "mephit (any)" => &["mephit"],
        "mite (gremlin)" => &["mite"],
        "monitor lizard" => &["lizard-monitor-lizard"],
        "nalfeshnee (demon)" => &["demon-nalfeshnee"],
        "octopus" => &["octopus"],
        "orca (dolphin)" => &["dolphin-orca"],
        "owlbear" => &["owlbear"],
        "pixie (w/irresistible dance and sleep arrows)" => &["pixie"],
        "poisonous frog" => &["frog-poison-frog"],
        "pony (horse)" => &["horse-pony"],
        "pteranodon (dinosaur)" => &["dinosaur-pteranodon"],
        "purple worm" => &["purple-worm"],
        "rhinoceros" => &["rhinoceros"],
        "roc" => &["roc"],
        "salamander" => &["salamander"],
        "satyr" => &["satyr"],
        "shadow demon" => &["demon-shadow-demon"],
        "shark" => &["shark"],
        "squid" => &["squid"],
        "stegosaurus (dinosaur)" => &["dinosaur-stegosaurus"],
        "stirge" => &["stirge"],
        "stone giant" => &["giant-stone-giant"],
        "storm giant" => &["giant-storm-giant"],
        "succubus (demon)" => &["demon-succubus"],
        "tiger" => &["tiger"],
        "triceratops (dinosaur)" => &["dinosaur-triceratops"],
        "trumpet archon" => &["archon-trumpet-archon"],
        "tyrannosaurus (dinosaur)" => &["dinosaur-tyrannosaurus"],
        "viper (snake)" => &["familiar-viper", "snake-venomous-snake"],
        "vrock (demon)" => &["demon-vrock"],
        "wolf" => &["wolf"],
        "wolverine" => &["wolverine"],
        "woolly rhinoceros" => &["rhinoceros-woolly-rhinoceros"],
        "xill" => &["xill"],
        _ => &[],
    };
    ids.iter()
        .filter_map(|slug| EntryId::parse(format!("ref/monster/{slug}")).ok())
        .collect()
}

/// A group heading or a later stat set must never borrow the first set's fields.
pub(crate) fn sets(entry: &RuleEntry) -> Vec<Stats> {
    if !matches!(entry.fields, TypedFields::Creature(_)) {
        return vec![];
    }
    if entry.stat_sets.is_empty() {
        return Stats::read(entry.title.clone(), None, &entry.body)
            .into_iter()
            .collect();
    }
    let mut found = Vec::new();
    for (at, block) in entry.body.iter().enumerate() {
        if let Block::Heading {
            level: 2, content, ..
        } = block
        {
            let rest = &entry.body[at + 1..];
            let end = rest
                .iter()
                .position(|b| matches!(b, Block::Heading { level: 1 | 2, .. }))
                .unwrap_or(rest.len());
            if let Some(set) = entry.stat_sets.get(found.len())
                && set.title == plain_text(content).trim()
                && let Some(stats) =
                    Stats::read(set.title.clone(), Some(set.anchor.clone()), &rest[..end])
            {
                found.push(stats);
            }
        }
    }
    if found.len() != entry.stat_sets.len() {
        return vec![];
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_options_require_the_right_level_and_link() {
        for (nature, level, name, spell) in [
            (true, 4, "anhana", "summon nature's ally IV"),
            (false, 5, "agrawgh", "summon monster V"),
        ] {
            let body = [Block::Quote {
                content: vec![Block::Paragraph {
                    style: Default::default(),
                    content: vec![Inline::Em {
                        c: vec![
                            Inline::Link {
                                target: EntryId::parse(format!("ref/monster/{name}")).unwrap(),
                                anchor: None,
                                c: vec![Inline::text(name)],
                            },
                            Inline::text(spell),
                        ],
                    }],
                }],
            }];
            let at = Spell { nature, level };
            assert!(at.alternative(&[]).is_none());
            assert!(
                Spell {
                    level: level - 1,
                    ..at
                }
                .alternative(&body)
                .is_none()
            );
            assert!(
                Spell {
                    nature: !nature,
                    level: 9
                }
                .alternative(&body)
                .is_none()
            );
            let row = at.alternative(&body).unwrap();
            assert_eq!(row.level, level);
            assert!(!row.marked());
            assert!(row.note().contains(spell));
        }
    }
    #[test]
    fn number_of_template_choices_follows_the_spell() {
        let mut row = Row {
            level: 1,
            label: "Dog*".into(),
            subtype: "-".into(),
            ids: targets("dog"),
            review: String::new(),
        };
        for (level, count) in [(1, 1), (2, 3), (3, 5), (9, 5)] {
            assert_eq!(
                Spell {
                    nature: false,
                    level
                }
                .slots(&row),
                count
            );
            assert_eq!(
                Spell {
                    nature: true,
                    level
                }
                .slots(&row),
                1
            );
        }
        row.label.pop();
        assert_eq!(
            Spell {
                nature: false,
                level: 3
            }
            .slots(&row),
            1
        );
    }
    #[test]
    fn scope_and_unreviewed_names() {
        for nature in [false, true] {
            for level in 1..=9 {
                let spell = Spell { nature, level };
                let id = spell.base().as_str().replace("-1", &format!("-{level}"));
                assert_eq!(Spell::read(&EntryId::parse(id).unwrap()), Some(spell));
                assert_eq!(spell.quantity(level), "One creature");
                if level > 1 {
                    assert_eq!(spell.quantity(level - 1), "1d3 of one kind");
                }
                if level > 2 {
                    assert_eq!(spell.quantity(1), "1d4+1 of one kind");
                }
            }
        }
        assert!(targets("dog (unknown)").is_empty());
        assert_eq!(targets("viper (snake)").len(), 2);
        // Print names the poison frog in either order; both open the same creature.
        assert_eq!(targets("frog, poison"), targets("poisonous frog"));
        assert_eq!(targets("frog, poison").len(), 1);
        assert_eq!(targets("elemental (elder)").len(), 4);
    }
}
