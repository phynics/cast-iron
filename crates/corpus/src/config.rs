//! `corpus.toml`: the corpus format version and the defaults entries omit.

use crate::error::{Error, Result};
use serde::Deserialize;
use std::path::Path;

/// Format version of the plain-text corpus. Independent of the serialized
/// content schema: a schema change adds fields here rather than changing this
/// number. A change to what the files mean (a renamed key, a new default, a
/// different escape) increases it, ships a migration, and is applied to a
/// corpus as one mechanical change. See `docs/corpus-format.md`.
pub const CORPUS_FORMAT: u32 = 4;

/// The last release with converters for all earlier formats.
pub const OLD_FORMAT_ADVICE: &str =
    "use Cast Iron v1.4.0 and run `cargo xtask corpus-migrate <dir>` to convert formats 1 to 3";

/// The command that converts a corpus from an older format.
pub const MIGRATE_COMMAND: &str = "cast-iron-corpus migrate";

/// The `license_refs` almost every entry carries.
pub const DEFAULT_LICENSE_REFS: [&str; 2] = ["ogl-1.0a", "legal#community-use"];

/// What `corpus.toml` declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub format: u32,
    /// The `license_refs` of an entry that does not write the key.
    pub license_refs: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            format: CORPUS_FORMAT,
            license_refs: DEFAULT_LICENSE_REFS
                .iter()
                .map(|value| value.to_string())
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    format: u32,
    defaults: RawDefaults,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDefaults {
    license_refs: Vec<String>,
}

pub fn write_config(config: &Config) -> String {
    format!(
        "format = {}\n\n[defaults]\nlicense_refs = {}\n",
        config.format,
        crate::tomlutil::string_array(&config.license_refs)
    )
}

/// Read the current format only.
pub fn read_config(path: &Path, text: &str) -> Result<Config> {
    let line_of = |needle: &str| {
        text.lines()
            .position(|line| line.trim_start().starts_with(needle))
            .map_or(1, |index| index + 1)
    };
    let raw: RawConfig = toml::from_str(text).map_err(|error| {
        let line = error.span().map_or(1, |span| {
            1 + text[..span.start.min(text.len())]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count()
        });
        Error::new(path, line, format!("corpus.toml: {error}"))
    })?;
    if raw.format != CORPUS_FORMAT {
        let advice = match raw.format {
            1..=3 => OLD_FORMAT_ADVICE,
            0 => "use a positive format number",
            _ => "this tool is older than the corpus; update it",
        };
        return Err(Error::new(
            path,
            line_of("format"),
            format!(
                "the corpus is format {}, and this tool reads format {CORPUS_FORMAT}; {advice}",
                raw.format
            ),
        ));
    }
    Ok(Config {
        format: raw.format,
        license_refs: raw.defaults.license_refs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_config_round_trips() {
        let config = Config::default();
        let text = write_config(&config);
        assert_eq!(
            text,
            "format = 4\n\n[defaults]\nlicense_refs = [\"ogl-1.0a\", \"legal#community-use\"]\n"
        );
        assert_eq!(
            read_config(Path::new("corpus.toml"), &text).unwrap(),
            config
        );
    }

    #[test]
    fn unsupported_formats_name_the_next_step() {
        for (format, fragment) in [
            (0, "positive"),
            (1, "v1.4.0"),
            (2, "v1.4.0"),
            (3, "v1.4.0"),
            (5, "older than the corpus"),
        ] {
            let text = format!("format = {format}\n\n[defaults]\nlicense_refs = []\n");
            let error = read_config(Path::new("corpus.toml"), &text).unwrap_err();
            assert_eq!(error.line, 1);
            assert!(error.message.contains(fragment), "{error}");
        }
    }

    #[test]
    fn unknown_keys_and_missing_defaults_are_errors() {
        let path = Path::new("corpus.toml");
        assert!(
            read_config(
                path,
                "format = 4\n[defaults]\nlicense_refs = []\nextra = 1\n"
            )
            .is_err()
        );
        assert!(read_config(path, "format = 4\n").is_err());
        assert!(read_config(path, "[defaults]\nlicense_refs = []\n").is_err());
    }
}
