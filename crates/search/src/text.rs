//! Normalization and tokenization. A single scanner produces tokens together
//! with byte ranges into the original text, so highlights stay valid.

/// A normalized token and its byte range in the original text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tok {
    pub norm: String,
    pub start: usize,
    pub end: usize,
}

enum Class {
    /// Part of a word but contributes nothing (apostrophes, combining marks).
    Skip,
    Sep,
    Word,
}

fn fold_lower(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

fn classify(c: char, buf: &mut String) -> Class {
    // Nearly all of the text is ASCII, which needs no folding table and no Unicode lookup.
    if c.is_ascii() {
        return if c.is_ascii_alphanumeric() {
            buf.push(c.to_ascii_lowercase());
            Class::Word
        } else if matches!(c, '\'' | '`') {
            Class::Skip
        } else {
            Class::Sep
        };
    }
    match c {
        '\u{2019}' | '\u{2018}' | '\u{02BC}' | '\u{00B4}' => return Class::Skip,
        '\u{0300}'..='\u{036F}' => return Class::Skip,
        _ => {}
    }
    let mut any = false;
    for l in c.to_lowercase() {
        if let Some(s) = fold_lower(l) {
            buf.push_str(s);
            any = true;
        } else if l.is_alphanumeric() {
            buf.push(l);
            any = true;
        }
    }
    if any { Class::Word } else { Class::Sep }
}

pub(crate) fn scan(text: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    for_each_word(text, |norm, start, end| {
        out.push(Tok {
            norm: norm.to_owned(),
            start,
            end,
        });
    });
    out
}

/// Calls `word` with each normalized word of `text` and its byte range. All words share one
/// buffer, so a caller that only compares them allocates nothing per word.
pub fn for_each_word(text: &str, mut word: impl FnMut(&str, usize, usize)) {
    any_word(text, |norm, start, end| {
        word(norm, start, end);
        false
    });
}

/// Stops scanning as soon as the caller has its answer.
pub(crate) fn any_word(text: &str, mut found: impl FnMut(&str, usize, usize) -> bool) -> bool {
    let mut cur = String::new();
    let (mut start, mut end) = (0, 0);
    let mut in_word = false;
    for (i, c) in text.char_indices() {
        let before = cur.len();
        match classify(c, &mut cur) {
            Class::Word => {
                if !in_word {
                    in_word = true;
                    start = i;
                }
                end = i + c.len_utf8();
            }
            Class::Skip => {
                if in_word {
                    end = i + c.len_utf8();
                }
                cur.truncate(before);
            }
            Class::Sep => {
                cur.truncate(before);
                if in_word {
                    if found(&cur, start, end) {
                        return true;
                    }
                    cur.clear();
                    in_word = false;
                }
            }
        }
    }
    in_word && found(&cur, start, end)
}

/// Lowercase, fold diacritics and quotes, collapse punctuation to single spaces into `out` (#790).
pub fn normalize_into(text: &str, out: &mut String) {
    out.clear();
    let mut in_word = false;
    let mut need_space = false;
    for c in text.chars() {
        let before = out.len();
        if !in_word && need_space {
            // Reserve space only if the next character starts a word.
            match classify(c, out) {
                Class::Word => {
                    out.insert(before, ' ');
                    in_word = true;
                    need_space = false;
                }
                Class::Skip => {
                    out.truncate(before);
                }
                Class::Sep => {
                    out.truncate(before);
                }
            }
        } else {
            match classify(c, out) {
                Class::Word => {
                    in_word = true;
                }
                Class::Skip => {
                    out.truncate(before);
                }
                Class::Sep => {
                    out.truncate(before);
                    if in_word {
                        in_word = false;
                        need_space = true;
                    }
                }
            }
        }
    }
}

/// Lowercase, fold diacritics and quotes, collapse punctuation to single spaces.
pub fn normalize(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    normalize_into(text, &mut s);
    s
}

/// Tokens of [`normalize`].
pub fn tokenize(text: &str) -> Vec<String> {
    scan(text).into_iter().map(|t| t.norm).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ASCII shortcut of `classify` gives what the folding table and the Unicode lookup give.
    #[test]
    fn ascii_characters_need_no_folding() {
        for c in (0..128u8).map(char::from) {
            let word = c.to_lowercase().all(char::is_alphanumeric);
            let text = format!("x{c}y {c}");
            let want = match c {
                _ if word => format!("x{0}y {0}", c.to_lowercase()),
                '\'' | '`' => "xy".to_string(),
                _ => "x y".to_string(),
            };
            assert_eq!(normalize(&text), want, "{c:?}");
        }
    }
}
