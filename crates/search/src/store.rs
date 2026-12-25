//! On-disk layout: header, then three independently decodable sections
//! (metadata, postings, stored text), each postcard-encoded.

use crate::SearchIndex;
pub(crate) use crate::metadata::DocMeta;
use crate::metadata::{
    MetaSection, decode_v2 as decode_legacy_meta, decode_v3 as decode_meta_v3,
    encode_v2 as encode_legacy_meta, encode_v3 as encode_meta_v3,
};
use serde::Serialize;
use std::ops::Range;

pub(crate) const MAGIC: &[u8; 4] = b"CIDX";

/// Errors from decoding an index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    Corrupt(&'static str),
}

impl std::fmt::Display for IndexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic => write!(f, "not a search index (bad magic)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported index format version {v}"),
            Self::Truncated => write!(f, "index data is truncated"),
            Self::Corrupt(m) => write!(f, "corrupt index: {m}"),
        }
    }
}

impl std::error::Error for IndexError {}

/// Sorted term table plus delta/varint-coded postings.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct PostingsSection {
    pub terms: Vec<String>,
    pub dfs: Vec<u32>,
    /// `terms.len() + 1` offsets into `blob`.
    pub offsets: Vec<u32>,
    pub blob: Vec<u8>,
    /// Runtime interpretation; omitted from the serialized section.
    #[serde(skip)]
    pub packed: bool,
}

pub(crate) use crate::excerpts::TextSection;

/// One decoded posting: doc ordinal and per-field term frequencies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Posting {
    pub doc: u32,
    pub tf_title: u32,
    pub tf_alias: u32,
    pub tf_text: u32,
}

pub(crate) fn put_varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

#[inline]
pub(crate) fn get_varint(buf: &[u8], pos: &mut usize) -> Option<u32> {
    // One- and two-byte values dominate excerpt codes and posting deltas.
    let first = *buf.get(*pos)?;
    *pos += 1;
    if first < 128 {
        return Some(first.into());
    }
    let second = *buf.get(*pos)?;
    *pos += 1;
    let mut v = u32::from(first & 127) | (u32::from(second & 127) << 7);
    if second < 128 {
        return Some(v);
    }
    for shift in [14, 21, 28] {
        let b = *buf.get(*pos)?;
        *pos += 1;
        if shift == 28 && b > 15 {
            return None;
        }
        v |= u32::from(b & 0x7f).checked_shl(shift)?;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Zero-allocation iterator over the postings of one term (#790).
pub(crate) struct PostingsIter<'a> {
    buf: &'a [u8],
    pos: usize,
    doc: u32,
    packed: bool,
}

impl Iterator for PostingsIter<'_> {
    type Item = Posting;

    #[inline]
    fn next(&mut self) -> Option<Posting> {
        if self.pos >= self.buf.len() {
            return None;
        }
        let d = get_varint(self.buf, &mut self.pos)?;
        let (d, t, al, x) = if self.packed {
            let flags = d & 7;
            let delta = d >> 3;
            let t = if flags & 1 != 0 {
                get_varint(self.buf, &mut self.pos)?
            } else {
                0
            };
            let al = if flags & 2 != 0 {
                get_varint(self.buf, &mut self.pos)?
            } else {
                0
            };
            let x = if flags & 4 != 0 {
                get_varint(self.buf, &mut self.pos)?
            } else {
                0
            };
            (delta, t, al, x)
        } else {
            (
                d,
                get_varint(self.buf, &mut self.pos)?,
                get_varint(self.buf, &mut self.pos)?,
                get_varint(self.buf, &mut self.pos)?,
            )
        };
        self.doc = self.doc.checked_add(d)?;
        Some(Posting {
            doc: self.doc,
            tf_title: t,
            tf_alias: al,
            tf_text: x,
        })
    }
}

impl PostingsSection {
    /// Iterates the postings for a term without allocating (#790). Malformed data ends the list early.
    pub(crate) fn iter(&self, term: usize) -> PostingsIter<'_> {
        let buf = match (self.offsets.get(term), self.offsets.get(term + 1)) {
            (Some(&a), Some(&b)) => self.blob.get(a as usize..b as usize).unwrap_or(&[]),
            _ => &[],
        };
        PostingsIter {
            buf,
            pos: 0,
            doc: 0,
            packed: self.packed,
        }
    }

    pub fn validate(&self) -> Result<(), IndexError> {
        let n = self.terms.len();
        if self.dfs.len() != n || self.offsets.len() != n + 1 {
            return Err(IndexError::Corrupt("term table size mismatch"));
        }
        if self.offsets.windows(2).any(|w| w[0] > w[1])
            || self.offsets.last().copied().unwrap_or(0) as usize > self.blob.len()
            || self.offsets.first().copied().unwrap_or(0) != 0
        {
            return Err(IndexError::Corrupt("bad posting offsets"));
        }
        if self.terms.windows(2).any(|w| w[0] >= w[1]) {
            return Err(IndexError::Corrupt("terms not sorted"));
        }
        Ok(())
    }
}

pub(crate) fn encode(
    version: u32,
    m: &MetaSection,
    p: &PostingsSection,
    t: &TextSection,
) -> Vec<u8> {
    let enc = |r: Result<Vec<u8>, postcard::Error>| r.expect("postcard encoding of owned data");
    let m = if version == 2 {
        encode_legacy_meta(m)
    } else {
        encode_meta_v3(m)
    };
    let (p, t) = (enc(postcard::to_allocvec(p)), t.encode(version));
    let mut out = Vec::with_capacity(IndexLoader::HEADER_LEN + m.len() + p.len() + t.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&version.to_le_bytes());
    for s in [&m, &p, &t] {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    }
    out.extend_from_slice(&m);
    out.extend_from_slice(&p);
    out.extend_from_slice(&t);
    out
}

/// Splits a section that ends in a byte string: what comes before it, and those bytes. They keep the
/// buffer of the section, so the largest part of an index is never in memory twice.
pub(crate) fn split_blob<T: serde::de::DeserializeOwned>(
    mut section: Vec<u8>,
) -> Option<(T, Vec<u8>)> {
    // Postcard writes a byte string as its length and the bytes. The header holds the size of a
    // section in 32 bits, so the length fits too.
    let ((head, len), rest) = postcard::take_from_bytes::<(T, u32)>(&section).ok()?;
    let len = len as usize;
    let start = section.len() - rest.len();
    let end = start.checked_add(len).filter(|&end| end <= section.len())?;
    section.copy_within(start..end, 0);
    section.truncate(len);
    section.shrink_to_fit();
    Some((head, section))
}

/// How many bytes of stored text one step checks. The check is most of the work of a load.
const CHECK_BYTES: usize = 2 << 20;

/// Reads an index in steps, so that a caller can let the browser answer the reader between two of
/// them. It asks for one section at a time and never needs the whole file in this memory.
///
/// Never panics; corrupt or truncated input ends in an error, and only [`Self::finish`] gives an
/// index out.
pub struct IndexLoader {
    version: u32,
    /// Where each section ends in the file.
    ends: [usize; 3],
    meta: Option<MetaSection>,
    postings: Option<PostingsSection>,
    text: Option<TextSection>,
    /// The first document whose text is not checked yet; `None` when all are.
    unchecked: Option<usize>,
}

impl IndexLoader {
    /// The bytes that [`Self::new`] needs from the start of the file.
    pub const HEADER_LEN: usize = 4 + 4 + 3 * 4;

    /// Reads the `header` of a file of `len` bytes in format `version`. `header` is the first
    /// [`Self::HEADER_LEN`] bytes, or the whole file when it is shorter.
    pub(crate) fn new(version: u32, len: usize, header: &[u8]) -> Result<Self, IndexError> {
        if header.len() < 4 {
            return Err(IndexError::Truncated);
        }
        if &header[..4] != MAGIC {
            return Err(IndexError::BadMagic);
        }
        if header.len() < Self::HEADER_LEN {
            return Err(IndexError::Truncated);
        }
        let word =
            |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
        if word(4) != version {
            return Err(IndexError::UnsupportedVersion(word(4)));
        }
        let mut ends = [0; 3];
        let mut end = Self::HEADER_LEN;
        for (i, slot) in ends.iter_mut().enumerate() {
            end = end
                .checked_add(word(8 + 4 * i) as usize)
                .ok_or(IndexError::Corrupt("section lengths overflow"))?;
            *slot = end;
        }
        if len < end {
            return Err(IndexError::Truncated);
        }
        if len > end {
            return Err(IndexError::Corrupt("trailing bytes"));
        }
        Ok(Self {
            version,
            ends,
            meta: None,
            postings: None,
            text: None,
            unchecked: Some(0),
        })
    }

    /// The range of the file that the next step reads, empty when it reads nothing. The ranges
    /// follow each other from [`Self::HEADER_LEN`] to the end, so a caller can read a stream.
    pub fn wants(&self) -> Range<usize> {
        let [meta_end, postings_end, text_end] = self.ends;
        match (&self.meta, &self.postings, &self.text) {
            (None, _, _) => Self::HEADER_LEN..meta_end,
            (_, None, _) => meta_end..postings_end,
            (_, _, None) => postings_end..text_end,
            _ => text_end..text_end,
        }
    }

    /// Does the next step. `read` gives the bytes of a range of the file, which is
    /// [`Self::wants`]. False when the index is complete.
    pub fn step(&mut self, read: impl FnOnce(Range<usize>) -> Vec<u8>) -> Result<bool, IndexError> {
        let range = self.wants();
        let Some(meta) = &self.meta else {
            let bytes = read(range);
            self.meta = Some(if self.version == 2 {
                decode_legacy_meta(&bytes)?
            } else {
                decode_meta_v3(&bytes)?
            });
            return Ok(true);
        };
        if self.postings.is_none() {
            let ((terms, dfs, offsets), blob) =
                split_blob(read(range)).ok_or(IndexError::Corrupt("section decode failed"))?;
            let postings = PostingsSection {
                terms,
                dfs,
                offsets,
                blob,
                packed: self.version >= 3,
            };
            postings.validate()?;
            self.postings = Some(postings);
            return Ok(true);
        }
        let Some(text) = &self.text else {
            let text = TextSection::parse(read(range), self.version)?;
            if text.len() != meta.docs.len() {
                return Err(IndexError::Corrupt("text/doc count mismatch"));
            }
            self.text = Some(text);
            return Ok(true);
        };
        if let Some(first) = self.unchecked {
            self.unchecked = text.check(first, CHECK_BYTES)?;
        }
        Ok(self.unchecked.is_some())
    }

    /// The index, once [`Self::step`] has returned false.
    pub fn finish(self) -> Result<SearchIndex, IndexError> {
        match (self.meta, self.postings, self.text, self.unchecked) {
            (Some(meta), Some(postings), Some(text), None) => {
                Ok(SearchIndex::from_parts(meta, postings, text, self.version))
            }
            _ => Err(IndexError::Truncated),
        }
    }
}

pub(crate) fn decode(version: u32, bytes: &[u8]) -> Result<SearchIndex, IndexError> {
    let header = &bytes[..bytes.len().min(IndexLoader::HEADER_LEN)];
    let mut loader = IndexLoader::new(version, bytes.len(), header)?;
    while loader.step(|range| bytes[range].to_vec())? {}
    loader.finish()
}
