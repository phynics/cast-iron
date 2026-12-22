//! The price of an item as a number (#672): whole copper pieces, when the printed price is one
//! amount.
//!
//! Most printed prices have no single amount (`Varies`, `+1 bonus`, an amount for each size),
//! and they are correct text: they give no number and no report. Only a price that looks like a
//! badly written amount is reported. See `docs/corpus-format.md`, "Item price".

use crate::printed_rows::{Reader, Refusal, Row, value_text};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryKind, RuleEntry, TypedFields};

/// Copper pieces in one coin of each kind.
const COINS: [(&str, u64); 4] = [("cp", 1), ("sp", 10), ("gp", 100), ("pp", 1000)];

/// What a printed price says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Price {
    /// One amount, in copper pieces.
    Amount(u64),
    /// Correct text without a single amount.
    None,
    /// Something that was meant as one amount and is not written as one.
    Malformed,
    /// One amount that whole copper pieces cannot hold, such as `0.5 cp`.
    Fraction,
}

/// Sets [`RuleEntry::price_cp`] of an item from its `price` field and the price row of its
/// body, and adds what it refuses to `refused`.
pub fn read(entry: &mut RuleEntry, refused: &mut Vec<Refusal>) {
    if entry.kind != EntryKind::Item {
        return;
    }
    let field = match &entry.fields {
        TypedFields::Item(fields) => fields.price.as_deref(),
        _ => None,
    };
    let field = field.map(|printed| Row {
        label: "price".to_string(),
        value: printed
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches(['.', ',', ';'])
            .to_string(),
    });
    let rows = price_rows(&entry.body);
    let mut reader = Reader::new(&entry.id, Vec::new(), refused);
    let amount = match (&field, rows.first()) {
        (Some(field), row) => {
            let stated = amount(&field.value);
            match row {
                Some(row) if amount(&row.value) != stated => {
                    reader.refuse(row, "disagrees with the price field");
                    None
                }
                _ => report(&mut reader, field, stated),
            }
        }
        // Without a field, variants that print their own prices leave no one amount.
        (None, Some(first)) if rows.iter().all(|row| row.value == first.value) => {
            let stated = amount(&first.value);
            report(&mut reader, first, stated)
        }
        (None, _) => None,
    };
    entry.price_cp = amount;
}

fn report(reader: &mut Reader, row: &Row, price: Price) -> Option<u64> {
    match price {
        Price::Amount(copper) => Some(copper),
        Price::None => None,
        Price::Malformed => {
            reader.refuse(row, "not written as an amount of coins");
            None
        }
        Price::Fraction => {
            reader.refuse(row, "not a whole number of copper pieces");
            None
        }
    }
}

/// The `Price` rows of the stat blocks outside a construction section, where a `Price` or a
/// `Cost` is what it costs to make the item; without one, the `Cost` rows there.
fn price_rows(body: &[Block]) -> Vec<Row> {
    let mut prices = Vec::new();
    let mut costs = Vec::new();
    let mut construction = false;
    for block in body {
        match block {
            Block::Heading { content, .. } => {
                construction = plain_text(content).contains("Construction");
            }
            Block::StatBlock { title, rows }
                if !construction
                    && !title
                        .as_deref()
                        .is_some_and(|title| title.contains("Construction")) =>
            {
                for row in rows {
                    let label = row.label.trim();
                    let found = if label.eq_ignore_ascii_case("Price") {
                        &mut prices
                    } else if label.eq_ignore_ascii_case("Cost") {
                        &mut costs
                    } else {
                        continue;
                    };
                    found.push(Row {
                        label: label.to_string(),
                        value: value_text(&row.value),
                    });
                }
            }
            _ => {}
        }
    }
    if prices.is_empty() { costs } else { prices }
}

/// `8,000 gp`, `200gp`, `12.5 gp` or `3 cp` give an amount. Additions to another price
/// (`+50 gp`), rates (`5 cp/mug`), several amounts, amounts with a note, formulas and words
/// give none. A lone number, a lone coin and other single numbers are malformed.
fn amount(printed: &str) -> Price {
    let numbers = printed
        .split(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .filter(|part| part.contains(|c: char| c.is_ascii_digit()))
        .count();
    if numbers == 0 {
        let coin = COINS.iter().any(|(coin, _)| printed == *coin);
        return if coin { Price::Malformed } else { Price::None };
    }
    if numbers > 1
        || printed.starts_with('+')
        || printed.contains('/')
        || printed.contains(" per ")
        || printed.contains('×')
    {
        return Price::None;
    }
    let (text, note) = printed
        .split_once(" (")
        .map_or((printed, false), |(text, _)| (text, true));
    match copper(text) {
        Price::Amount(_) if note => Price::None,
        price => price,
    }
}

/// A number with well placed thousands commas, at most two decimals and a coin, as copper
/// pieces. Three decimals are a comma written as a point (`3.000 gp`).
fn copper(text: &str) -> Price {
    let Some((number, size)) = COINS
        .iter()
        .find_map(|(coin, size)| Some((text.strip_suffix(coin)?, *size)))
    else {
        return Price::Malformed;
    };
    let number = number.strip_suffix(' ').unwrap_or(number);
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if number.ends_with('.')
        || !grouped(whole)
        || fraction.len() > 2
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Price::Malformed;
    }
    // Hundredths of a coin, so that the sum is exact.
    let hundredths = format!("{}{fraction:0<2}", whole.replace(',', ""))
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(size));
    match hundredths {
        Some(n) if n % 100 == 0 => Price::Amount(n / 100),
        Some(_) => Price::Fraction,
        None => Price::Malformed,
    }
}

/// Digits, or groups of three digits after the first, divided by commas.
fn grouped(number: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let mut parts = number.split(',');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    digits(first)
        && (rest.is_empty() || first.len() <= 3)
        && rest.iter().all(|part| part.len() == 3 && digits(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_corpus::{Config, read_entry};
    use std::path::PathBuf;

    fn load(field: Option<&str>, body: &str) -> (Option<u64>, Vec<&'static str>) {
        let price = field.map_or(String::new(), |v| format!("price = \"{v}\"\n"));
        let text = format!(
            "+++\nid = \"ref/eq-misc/a\"\nkind = \"item\"\ntitle = \"A\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"item\"\n{price}+++\n\n{body}"
        );
        let path = PathBuf::from("entries/eq-misc/a.md");
        let mut entry = read_entry(&path, &text, &Config::default()).unwrap();
        let mut refused = Vec::new();
        read(&mut entry, &mut refused);
        (entry.price_cp, refused.iter().map(|r| r.reason).collect())
    }

    #[test]
    fn single_amounts_are_exact_in_copper() {
        for (printed, copper) in [
            ("8,000 gp", 800_000),
            ("200gp", 20_000),
            ("12.5 gp", 1_250),
            ("0.05 gp", 5),
            ("3 cp", 3),
            ("1 sp", 10),
            ("2 pp", 2_000),
            ("0 gp", 0),
        ] {
            assert_eq!(amount(printed), Price::Amount(copper), "{printed}");
        }
    }

    #[test]
    fn correct_text_without_one_amount_is_quiet() {
        for printed in [
            "-",
            "Varies",
            "+1 bonus",
            "+50 gp",
            "5 cp/mug",
            "3 sp per day",
            "2 gp (lesser), 8 gp (greater)",
            "1-20 gp",
            "500 gp (1st)",
            "caster level × spell level × 10 gp",
            "priceless",
        ] {
            assert_eq!(amount(printed), Price::None, "{printed}");
        }
    }

    #[test]
    fn badly_written_amounts_are_reported() {
        for printed in ["80,500", "gp", "2 cP", "(19,515 gp)", "1,00 gp", "3.000 gp"] {
            assert_eq!(amount(printed), Price::Malformed, "{printed}");
        }
        assert_eq!(amount("0.5 cp"), Price::Fraction);
    }

    #[test]
    fn the_field_and_the_price_row_must_agree() {
        let row = "::: statblock\nPrice: 500 gp\n:::\n";
        assert_eq!(load(Some("500 gp"), row), (Some(50_000), vec![]));
        assert_eq!(load(None, row), (Some(50_000), vec![]));
        assert_eq!(
            load(Some("400 gp"), row),
            (None, vec!["disagrees with the price field"])
        );
    }

    #[test]
    fn a_construction_cost_is_not_a_price() {
        for label in ["Cost", "Price"] {
            let body = format!("### Construction\n\n::: statblock\n{label}: 250 gp\n:::\n");
            assert_eq!(load(None, &body), (None, vec![]));
        }
        let several = "::: statblock\nCost: 1 gp\n:::\n\n::: statblock\nCost: 10 gp\n:::\n";
        assert_eq!(load(None, several), (None, vec![]));
    }
}
