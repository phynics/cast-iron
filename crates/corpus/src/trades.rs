//! Typed trades of archetypes and class options.

use crate::error::{Error, Result};
use crate::tomlutil;
use cast_iron_schema::{EntryId, FeatureRef, Trade, TradeOp};
use std::path::Path;

pub fn read_trades(path: &Path, table: &toml::Table, line: usize) -> Result<Vec<Trade>> {
    let Some(value) = table.get("trades") else {
        return Ok(Vec::new());
    };
    let toml::Value::Array(rows) = value else {
        return Err(Error::new(
            path,
            line,
            "`trades` must be an array of tables, one per trade",
        ));
    };
    let mut out = Vec::new();
    for row in rows {
        let row = row
            .as_table()
            .ok_or_else(|| Error::new(path, line, "`trades` must hold tables"))?;
        out.push(read_trade(path, row, line)?);
    }
    Ok(out)
}

fn read_trade(path: &Path, row: &toml::Table, line: usize) -> Result<Trade> {
    const KEYS: [&str; 7] = [
        "replaces", "alters", "feature", "class", "levels", "power", "by",
    ];
    for key in row.keys() {
        if !KEYS.contains(&key.as_str()) {
            return Err(Error::new(
                path,
                line,
                format!(
                    "unexpected key `{key}` in a trade; a trade has `replaces` or `alters`, and optionally `feature`, `class`, `levels`, `power` and `by`"
                ),
            ));
        }
    }
    let string = |key: &str| -> Result<Option<String>> {
        match row.get(key) {
            None => Ok(None),
            Some(toml::Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(Error::new(
                path,
                line,
                format!("`{key}` in a trade must be a string"),
            )),
        }
    };
    let (op, printed) = match (string("replaces")?, string("alters")?) {
        (Some(printed), None) => (TradeOp::Replaces, printed),
        (None, Some(printed)) => (TradeOp::Alters, printed),
        _ => {
            return Err(Error::new(
                path,
                line,
                "a trade needs exactly one of `replaces` and `alters`, with the printed feature name",
            ));
        }
    };
    if printed.trim().is_empty() {
        return Err(Error::new(path, line, "a trade needs a printed name"));
    }
    let anchor = string("feature")?;
    let class = string("class")?;
    let power = string("power")?;
    let by = read_by(path, row, &printed, line)?;
    let levels = match row.get("levels") {
        None => Vec::new(),
        Some(toml::Value::Array(values)) => values
            .iter()
            .map(|value| {
                value
                    .as_integer()
                    .and_then(|level| u8::try_from(level).ok())
                    .filter(|level| *level >= 1)
                    .ok_or_else(|| {
                        Error::new(
                            path,
                            line,
                            "`levels` in a trade must hold whole numbers from 1 to 255",
                        )
                    })
            })
            .collect::<Result<Vec<u8>>>()?,
        Some(_) => {
            return Err(Error::new(
                path,
                line,
                "`levels` in a trade must be an array of numbers",
            ));
        }
    };
    let Some(anchor) = anchor else {
        if class.is_some() || power.is_some() || !levels.is_empty() {
            return Err(Error::new(
                path,
                line,
                format!(
                    "the trade `{printed}` has `class`, `levels` or `power` but no `feature`; they narrow a feature"
                ),
            ));
        }
        return Ok(Trade {
            by,
            ..Trade::unresolved(op, printed)
        });
    };
    let class = class
        .map(|value| EntryId::parse(value).map_err(|e| Error::new(path, line, e.to_string())))
        .transpose()?;
    Ok(Trade {
        by,
        op,
        printed,
        feature: Some(FeatureRef {
            anchor,
            class,
            levels,
            power,
        }),
    })
}

/// The `by` list of a trade: an array of feature anchors, each a non-blank string, none twice.
fn read_by(path: &Path, row: &toml::Table, printed: &str, line: usize) -> Result<Vec<String>> {
    let Some(value) = row.get("by") else {
        return Ok(Vec::new());
    };
    let problem =
        |why: &str| Error::new(path, line, format!("`by` in the trade `{printed}` {why}"));
    let toml::Value::Array(values) = value else {
        return Err(problem(
            "must be an array of feature anchors, even for one feature",
        ));
    };
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let anchor = value
            .as_str()
            .filter(|anchor| !anchor.trim().is_empty())
            .ok_or_else(|| problem("must hold non-blank strings only"))?;
        if out.iter().any(|seen| seen == anchor) {
            return Err(problem(&format!("names `{anchor}` twice")));
        }
        out.push(anchor.to_string());
    }
    if out.is_empty() {
        return Err(problem(
            "is empty; leave `by` out when no feature states the trade",
        ));
    }
    Ok(out)
}

pub fn write_trades(out: &mut String, trades: &[Trade]) {
    if trades.is_empty() {
        return;
    }
    out.push_str("trades = [\n");
    for trade in trades {
        out.push_str("  { ");
        out.push_str(trade.op.slug());
        out.push_str(" = ");
        out.push_str(&tomlutil::string(&trade.printed));
        if let Some(feature) = &trade.feature {
            out.push_str(", feature = ");
            out.push_str(&tomlutil::string(&feature.anchor));
            if let Some(class) = &feature.class {
                out.push_str(", class = ");
                out.push_str(&tomlutil::id(class));
            }
            if !feature.levels.is_empty() {
                out.push_str(", levels = [");
                let levels: Vec<String> = feature
                    .levels
                    .iter()
                    .map(|level| level.to_string())
                    .collect();
                out.push_str(&levels.join(", "));
                out.push(']');
            }
            if let Some(power) = &feature.power {
                out.push_str(", power = ");
                out.push_str(&tomlutil::string(power));
            }
        }
        if !trade.by.is_empty() {
            out.push_str(", by = ");
            out.push_str(&tomlutil::string_array(&trade.by));
        }
        out.push_str(" },\n");
    }
    out.push_str("]\n");
}
