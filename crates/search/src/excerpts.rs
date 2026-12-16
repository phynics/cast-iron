//! Lossless, random-access snippet and phrase text. Only the documents actually
//! inspected by a query are expanded. Splitting on a literal space preserves all
//! punctuation, tabs, line breaks and runs of spaces (including empty fields).
use crate::store::{IndexError, get_varint, put_varint};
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
        ranked.sort_unstable_by_key(|&(word, n)| (std::cmp::Reverse(n), word));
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

    pub fn decode(bytes: &[u8], version: u32) -> Result<Self, IndexError> {
        let bad = IndexError::Corrupt("invalid stored text");
        if version == 2 {
            return postcard::from_bytes(bytes)
                .map(Self::Legacy)
                .map_err(|_| bad);
        }
        let (dictionary, mut words, mut documents, codes): (String, Vec<u32>, Vec<u32>, &[u8]) =
            postcard::from_bytes(bytes).map_err(|_| bad.clone())?;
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
            codes: codes.to_vec(),
        })
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Legacy(v) => v.len(),
            Self::Packed { documents, .. } => documents.len() - 1,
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
    #[test]
    fn packed_text_preserves_spacing_and_unicode() {
        let texts = vec!["".into(), "  café\t👋\n  café ".into(), "the end".into()];
        let packed = TextSection::pack(&texts);
        for version in [2, 3] {
            let restored = TextSection::decode(&packed.encode(version), version).unwrap();
            for (i, text) in texts.iter().enumerate() {
                assert_eq!(restored.get(i), text.as_str());
            }
        }
    }
}
