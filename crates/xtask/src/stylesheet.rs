//! Publishes the stylesheet without its comments and indents.
//!
//! `web/styles.css` is written for people: comments and indents are over a quarter of it, and nearly
//! half of its compressed size. This step drops both and changes nothing else. A real minifier also
//! rewrites the rules, and Trunk's writes range media queries (`width>=48rem`), which Safari before
//! 16.4 cannot read; the app supports those versions
//! (`docs/decisions/2026-12-24-the-published-stylesheet-has-no-comments.md`).

use crate::{Result, hex};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

/// `css` without comments, blank lines, and white space at either end of a line. Strings stay as
/// they are.
///
/// White space inside a line stays too, so every selector and value keeps its tokens. A comment
/// separates tokens, as in `a/**/b`: where only a comment does that, an empty one takes its place.
///
/// What this reader could misread is an error: a comment, string or `url()` without an end, an
/// unquoted `url()` that holds a quote or `/*`, and an escaped space outside a string.
fn strip(css: &str) -> Result<String> {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(c) = rest.chars().next() {
        let len = match c {
            '/' if rest.starts_with("/*") => {
                let end = rest[2..]
                    .find("*/")
                    .ok_or("the stylesheet has a comment without an end")?;
                let len = end + 4;
                let touches = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
                if touches(out.chars().next_back()) && touches(rest[len..].chars().next()) {
                    out.push_str("/**/");
                }
                len
            }
            '"' | '\'' => {
                let len = string_len(rest)?;
                out.push_str(&rest[..len]);
                len
            }
            'u' | 'U' if is_bare_url(rest) => {
                let end = rest
                    .find(')')
                    .ok_or("the stylesheet has a url() without an end")?;
                let url = &rest[..=end];
                if url.contains(['"', '\'', '\\']) || url.contains("/*") {
                    return Err(format!("quote the address in the stylesheet: {url}"));
                }
                out.push_str(url);
                url.len()
            }
            // Outside a string, a backslash takes the next character with it. White space there
            // could be the end of a line, which is trimmed.
            '\\' => {
                let next = rest[1..].chars().next();
                if next.is_none_or(char::is_whitespace) {
                    return Err("the stylesheet has a backslash before white space".into());
                }
                let len = 1 + next.map_or(0, char::len_utf8);
                out.push_str(&rest[..len]);
                len
            }
            '\n' => {
                // White space before a line break, and the break after a line that is now empty.
                let line = out.trim_end_matches([' ', '\t', '\r']).len();
                out.truncate(line);
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                1
            }
            ' ' | '\t' | '\r' if out.is_empty() || out.ends_with('\n') => 1,
            _ => {
                out.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[len..];
    }
    Ok(out)
}

/// The length of the string that `text` starts with, with its quotes.
fn string_len(text: &str) -> Result<usize> {
    let mut chars = text.char_indices();
    let quote = chars.next().map(|(_, c)| c);
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' => break,
            _ if Some(c) == quote => return Ok(at + c.len_utf8()),
            _ => {}
        }
    }
    let line = text.lines().next().unwrap_or_default();
    Err(format!(
        "the stylesheet has a string without an end: {line}"
    ))
}

/// Whether `text` starts with `url(` and an address without quotes.
fn is_bare_url(text: &str) -> bool {
    text.get(..4)
        .is_some_and(|word| word.eq_ignore_ascii_case("url("))
        && !text[4..].trim_start().starts_with(['"', '\''])
}

/// Strips the one stylesheet of `dist` and gives it the name of its new bytes, also in `index.html`.
/// Run it before the shell is stamped.
pub(crate) fn publish(dist: &Path) -> Result {
    let mut found = Vec::new();
    for item in fs::read_dir(dist).map_err(|e| format!("{}: {e}", dist.display()))? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "css") {
            found.push(path);
        }
    }
    let [path] = found.as_slice() else {
        return Err(format!(
            "expected one stylesheet in {}, found {}",
            dist.display(),
            found.len()
        ));
    };
    let old = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("non-UTF-8 stylesheet name")?;
    let css = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let stripped = strip(&css)?;
    let new = format!(
        "styles-{}.css",
        &hex(&Sha256::digest(stripped.as_bytes()))[..16]
    );
    let index = dist.join("index.html");
    let html = fs::read_to_string(&index).map_err(|e| format!("{}: {e}", index.display()))?;
    if !html.contains(old) {
        return Err(format!("index.html does not reference {old}"));
    }
    fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    fs::write(dist.join(&new), &stripped).map_err(|e| format!("{new}: {e}"))?;
    fs::write(&index, html.replace(old, &new)).map_err(|e| e.to_string())?;
    println!(
        "stylesheet {new}: {} bytes, {} as written",
        stripped.len(),
        css.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_indents_and_blank_lines_go() {
        let css = "/* Head. */\n\n:root {\n  --a: 1px; /* why */\n\n  /* two\n     lines */\n  --b: calc(1px + 2px);\r\n}\n\n@media (min-width: 48rem) {\n\t.a .b,\n\t.c {\n    margin: 0 auto;\n  }\n}\n";
        assert_eq!(
            strip(css).unwrap(),
            ":root {\n--a: 1px;\n--b: calc(1px + 2px);\n}\n@media (min-width: 48rem) {\n.a .b,\n.c {\nmargin: 0 auto;\n}\n}\n"
        );
    }

    #[test]
    fn a_comment_still_separates_what_it_stood_between() {
        assert_eq!(strip("a/* x */b { }").unwrap(), "a/**/b { }");
        assert_eq!(strip("a /* x */b { }").unwrap(), "a b { }");
        assert_eq!(strip("a/* x */ b { }").unwrap(), "a b { }");
        assert_eq!(strip("a/* x */\nb { }").unwrap(), "a\nb { }");
        assert_eq!(strip("a/*x*//*y*/b").unwrap(), "a/**//**/b");
    }

    #[test]
    fn strings_and_addresses_keep_every_character() {
        for css in [
            r#"content: "/* not  a comment */";"#,
            r#"content: "a \" /* b";"#,
            r"content: 'it is \'  /*';",
            "content: \"a \\\n   b\";",
            r#"mask: url("icons/a  b.svg") left;"#,
            "mask: url(data:image/svg+xml;base64,AA//BB==) left;",
            r"a\/\*b { }",
            "content: \"·\" / \"\";",
        ] {
            assert_eq!(strip(css).unwrap(), css);
        }
    }

    #[test]
    fn what_the_reader_would_misread_is_an_error() {
        for css in [
            "a { } /* open",
            "content: \"open\n;",
            "content: 'open",
            "mask: url(a/*b.svg);",
            "mask: url(it's.svg);",
            "mask: url(open",
            "a\\ \nb { }",
        ] {
            assert!(strip(css).is_err(), "{css}");
        }
    }

    #[test]
    fn the_stylesheet_of_the_app_loses_only_white_space_and_comments() {
        let css = fs::read_to_string(crate::root().join("web/styles.css")).unwrap();
        let stripped = strip(&css).unwrap();
        assert_eq!(strip(&stripped).unwrap(), stripped, "a second pass is idle");
        assert!(!stripped.contains("/*"));
        for (sign, name) in [('{', "blocks"), (';', "declarations"), ('"', "quotes")] {
            let outside = css
                .split("*/")
                .map(|part| part.split("/*").next().unwrap_or_default())
                .map(|part| part.matches(sign).count())
                .sum::<usize>();
            assert_eq!(stripped.matches(sign).count(), outside, "{name}");
        }
    }

    #[test]
    fn the_published_stylesheet_is_named_after_its_bytes() {
        let dir = std::env::temp_dir().join(format!("xtask-css-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("styles-0ld.css"), "/* a */\nb { }\n").unwrap();
        fs::write(
            dir.join("index.html"),
            r#"<link rel="stylesheet" href="/x/styles-0ld.css">"#,
        )
        .unwrap();
        publish(&dir).unwrap();
        let name = format!("styles-{}.css", &hex(&Sha256::digest("b { }\n"))[..16]);
        assert_eq!(fs::read_to_string(dir.join(&name)).unwrap(), "b { }\n");
        assert!(!dir.join("styles-0ld.css").exists());
        assert_eq!(
            fs::read_to_string(dir.join("index.html")).unwrap(),
            format!(r#"<link rel="stylesheet" href="/x/{name}">"#)
        );
        fs::write(dir.join("second.css"), "").unwrap();
        assert!(publish(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
