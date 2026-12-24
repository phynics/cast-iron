//! Lossless, random-access snippet and phrase text. Only the documents actually
//! inspected by a query are expanded. Splitting on a literal space preserves all
//! punctuation, tabs, line breaks and runs of spaces (including empty fields).
use crate::store::{IndexError, get_varint, put_varint, split_blob};
use crate::text::for_each_word;
use std::{borrow::Cow, collections::BTreeMap};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TextSection {
    Legacy(Vec<String>),
    Packed {
        dictionary: String,
        words: Vec<u32>,
        documents: Vec<u32>,
        codes: Vec<u8>,
    },
}

/// The words of one query, and what is known so far about which of them each stored word matches.
/// A stored word is read once for a query, however many texts hold it.
pub(crate) struct QueryWords<'q> {
    words: &'q [String],
    /// Whether the last query word also matches as the start of a word.
    last_is_prefix: bool,
    /// For each dictionary word: 0 when it is not read yet, [`SILENT`], [`SEVERAL`], or
    /// [`SINGLE`] with the matches of its one word.
    known: Vec<u32>,
}

/// A stored word with no letter or digit in it.
const SILENT: u32 = 1 << 30;
/// A stored word that holds one word.
const SINGLE: u32 = 1 << 31;
/// A stored word that holds several, such as `fire/cold`. They are read each time.
const SEVERAL: u32 = SINGLE | SILENT;
/// The query words that fit beside those marks. The words after them do not count.
pub(crate) const MAX_QUERY_WORDS: usize = 30;

impl QueryWords<'_> {
    /// How many query words count.
    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// The query words that `word` matches, as bits.
    fn hits(&self, word: &str) -> u32 {
        let mut hits = 0;
        for (i, query) in self.words.iter().enumerate() {
            let last = self.last_is_prefix && i + 1 == self.words.len();
            if word == query || (last && word.starts_with(query.as_str())) {
                hits |= 1 << i;
            }
        }
        hits
    }

    /// Hands on what each word of `text` matches, until `each` returns false.
    pub fn walk_text(&self, text: &str, each: &mut dyn FnMut(u32) -> bool) {
        let mut on = true;
        for_each_word(text, |word, _, _| on = on && each(self.hits(word)));
    }
}

fn end(len: usize) -> u32 {
    len.try_into().expect("index section exceeds 4 GiB")
}

impl TextSection {
    pub fn pack(texts: &[String]) -> Self {
        let mut counts = BTreeMap::new();
        for text in texts {
            for word in text.split(' ') {
                *counts.entry(word).or_insert(0usize) += 1;
            }
        }
        // The common words get one-byte codes. Break frequency ties by spelling.
        let mut ranked: Vec<_> = counts.into_iter().collect();
        cast_iron_sort::sort_by_key(&mut ranked, |&(word, n)| (std::cmp::Reverse(n), word));
        let mut ids = BTreeMap::new();
        let mut dictionary = String::new();
        let mut words = vec![0];
        for (word, _) in ranked {
            ids.insert(word, end(words.len() - 1));
            dictionary.push_str(word);
            words.push(end(dictionary.len()));
        }
        let mut documents = vec![0];
        let mut codes = Vec::new();
        for text in texts {
            for word in text.split(' ') {
                put_varint(&mut codes, ids[word]);
            }
            documents.push(end(codes.len()));
        }
        Self::Packed {
            dictionary,
            words,
            documents,
            codes,
        }
    }

    pub fn encode(&self, version: u32) -> Vec<u8> {
        if version == 2 {
            let texts: Vec<_> = (0..self.len()).map(|n| self.get(n)).collect();
            return postcard::to_allocvec(&texts).expect("legacy texts");
        }
        let Self::Packed {
            dictionary,
            words,
            documents,
            codes,
        } = self
        else {
            unreachable!("legacy text requires a v2 writer")
        };
        // Lengths are cheaper than absolute offsets, especially for the dictionary.
        let lengths = |v: &[u32]| v.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>();
        postcard::to_allocvec(&(dictionary, lengths(words), lengths(documents), codes))
            .expect("packed texts")
    }

    /// Reads the section, whose bytes it reuses for the codes. The codes are not checked yet: the
    /// caller runs [`Self::check`] over all of them before it uses the text.
    pub fn parse(bytes: Vec<u8>, version: u32) -> Result<Self, IndexError> {
        let bad = IndexError::Corrupt("invalid stored text");
        if version == 2 {
            return postcard::from_bytes(&bytes)
                .map(Self::Legacy)
                .map_err(|_| bad);
        }
        let ((dictionary, mut words, mut documents), codes): ((String, Vec<u32>, Vec<u32>), _) =
            split_blob(bytes).ok_or_else(|| bad.clone())?;
        let offsets = |lens: &mut Vec<u32>, len: usize| {
            let mut offset = 0u32;
            for n in lens.iter_mut() {
                let next = offset.checked_add(*n).ok_or_else(|| bad.clone())?;
                *n = offset;
                offset = next;
            }
            if offset as usize != len {
                return Err(bad.clone());
            }
            lens.push(offset);
            Ok(())
        };
        offsets(&mut words, dictionary.len())?;
        offsets(&mut documents, codes.len())?;
        if words
            .iter()
            .any(|&n| !dictionary.is_char_boundary(n as usize))
        {
            return Err(bad);
        }
        Ok(Self::Packed {
            dictionary,
            words,
            documents,
            codes,
        })
    }

    /// Checks the codes of the documents from `first` on, and stops after about `bytes` of them.
    /// Returns the document to go on with, or `None` when all are checked.
    pub fn check(&self, first: usize, bytes: usize) -> Result<Option<usize>, IndexError> {
        let bad = IndexError::Corrupt("invalid stored text");
        let Self::Packed {
            words,
            documents,
            codes,
            ..
        } = self
        else {
            return Ok(None);
        };
        let start = documents[first] as usize;
        // Validate without expanding or allocating a string per document.
        for (ord, range) in documents.windows(2).enumerate().skip(first) {
            if range[0] as usize - start >= bytes {
                return Ok(Some(ord));
            }
            let buf = &codes[range[0] as usize..range[1] as usize];
            let mut pos = 0;
            let mut remaining = crate::build::TEXT_CAP + 1;
            if buf.is_empty() {
                return Err(bad);
            }
            while pos < buf.len() {
                let id = get_varint(buf, &mut pos).ok_or_else(|| bad.clone())? as usize;
                if id >= words.len() - 1 {
                    return Err(bad);
                }
                let len = (words[id + 1] - words[id]) as usize;
                remaining = remaining.checked_sub(len + 1).ok_or_else(|| bad.clone())?;
            }
        }
        Ok(None)
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Legacy(v) => v.len(),
            Self::Packed { documents, .. } => documents.len() - 1,
        }
    }

    /// Prepares `words` for [`Self::walk`] over any number of documents.
    pub fn words_of<'q>(&self, words: &'q [String], last_is_prefix: bool) -> QueryWords<'q> {
        let stored = match self {
            Self::Legacy(_) => 0,
            Self::Packed { words, .. } => words.len() - 1,
        };
        QueryWords {
            last_is_prefix: last_is_prefix && words.len() <= MAX_QUERY_WORDS,
            words: &words[..words.len().min(MAX_QUERY_WORDS)],
            known: vec![0; stored],
        }
    }

    /// Hands on, for each word of a document, the query words it matches as bits, until `each`
    /// returns false. Equal to a walk over the words of [`Self::get`], which it does not build: the
    /// stored words are split at spaces, and no word spans a space.
    pub fn walk(&self, ord: usize, query: &mut QueryWords<'_>, each: &mut dyn FnMut(u32) -> bool) {
        let (dictionary, words, buf) = match self {
            Self::Legacy(texts) => return query.walk_text(&texts[ord], each),
            Self::Packed {
                dictionary,
                words,
                documents,
                codes,
            } => (
                dictionary,
                words,
                &codes[documents[ord] as usize..documents[ord + 1] as usize],
            ),
        };
        let mut pos = 0;
        let mut on = true;
        while on && pos < buf.len() {
            let Some(id) = get_varint(buf, &mut pos).map(|id| id as usize) else {
                return;
            };
            let Some(&known) = query.known.get(id) else {
                return;
            };
            let word = || &dictionary[words[id] as usize..words[id + 1] as usize];
            let mut state = known;
            if state == 0 {
                state = SILENT;
                for_each_word(word(), |word, _, _| {
                    state = if state == SILENT {
                        SINGLE | query.hits(word)
                    } else {
                        SEVERAL
                    };
                });
                query.known[id] = state;
            }
            match state {
                SILENT => {}
                SEVERAL => for_each_word(word(), |word, _, _| on = on && each(query.hits(word))),
                single => on = each(single & !SINGLE),
            }
        }
    }

    pub fn get(&self, ord: usize) -> Cow<'_, str> {
        match self {
            Self::Legacy(v) => Cow::Borrowed(&v[ord]),
            Self::Packed {
                dictionary,
                words,
                documents,
                codes,
            } => {
                let buf = &codes[documents[ord] as usize..documents[ord + 1] as usize];
                let mut out = String::with_capacity((buf.len() * 3).min(crate::build::TEXT_CAP));
                let mut pos = 0;
                while pos < buf.len() {
                    if pos != 0 {
                        out.push(' ');
                    }
                    let Some(id) = get_varint(buf, &mut pos) else {
                        return Cow::Borrowed("");
                    };
                    let id = id as usize;
                    if id >= words.len() - 1 {
                        return Cow::Borrowed("");
                    }
                    let word = &dictionary[words[id] as usize..words[id + 1] as usize];
                    if out.len() + word.len() > crate::build::TEXT_CAP {
                        return Cow::Borrowed("");
                    }
                    out.push_str(word);
                }
                Cow::Owned(out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8], version: u32) -> Result<TextSection, IndexError> {
        let text = TextSection::parse(bytes.to_vec(), version)?;
        text.check(0, usize::MAX)?;
        Ok(text)
    }

    #[test]
    fn intact_lengths_do_not_hide_invalid_document_codes() {
        let mut encoded = TextSection::pack(&["word".into()]).encode(3);
        for invalid in [0x80, 1] {
            *encoded.last_mut().unwrap() = invalid;
            assert!(decode(&encoded, 3).is_err());
        }
        let oversized = TextSection::pack(&["x".repeat(crate::build::TEXT_CAP + 1)]);
        assert!(decode(&oversized.encode(3), 3).is_err());
    }

    #[test]
    fn a_check_in_parts_covers_every_document() {
        let texts: Vec<String> = (0..9).map(|n| format!("word {n}")).collect();
        let mut encoded = TextSection::pack(&texts).encode(3);
        let walk = |bytes: &[u8], part: usize| {
            let text = TextSection::parse(bytes.to_vec(), 3).unwrap();
            let (mut next, mut parts) = (Some(0), 0);
            while let Some(first) = next {
                next = text.check(first, part)?;
                parts += 1;
            }
            Ok::<_, IndexError>(parts)
        };
        assert_eq!(walk(&encoded, usize::MAX), Ok(1));
        // Each document has two codes of one byte.
        assert_eq!(walk(&encoded, 1), Ok(9));
        assert_eq!(walk(&encoded, 4), Ok(5));
        *encoded.last_mut().unwrap() = 0x80;
        for part in [1, 4, usize::MAX] {
            assert!(walk(&encoded, part).is_err());
        }
    }

    #[test]
    fn packed_text_preserves_spacing_and_unicode() {
        let texts = vec!["".into(), "  café\t👋\n  café ".into(), "the end".into()];
        let packed = TextSection::pack(&texts);
        for version in [2, 3] {
            let restored = decode(&packed.encode(version), version).unwrap();
            for (i, text) in texts.iter().enumerate() {
                assert_eq!(restored.get(i), text.as_str());
            }
        }
    }
}
