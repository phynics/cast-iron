//! On-disk layout: header, then three independently decodable sections
//! (metadata, postings, stored text), each postcard-encoded.

pub(crate) use crate::metadata::DocMeta;
use crate::metadata::{
    MetaSection, decode_v2 as decode_legacy_meta, decode_v3 as decode_meta_v3,
    encode_v2 as encode_legacy_meta, encode_v3 as encode_meta_v3,
};
use serde::{Deserialize, Serialize};

pub(crate) const MAGIC: &[u8; 4] = b"CIDX";
pub(crate) const HEADER_LEN: usize = 4 + 4 + 3 * 4;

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
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct PostingsSection {
    pub terms: Vec<String>,
    pub dfs: Vec<u32>,
    /// `terms.len() + 1` offsets into `blob`.
    pub offsets: Vec<u32>,
    #[serde(deserialize_with = "read_blob")]
    pub blob: Vec<u8>,
    /// Runtime interpretation; omitted from the serialized section.
    #[serde(skip)]
    pub packed: bool,
}

// Postcard represents &[u8] and Vec<u8> identically. Copy the slice once
// instead of dispatching the deserializer once per byte of postings.
fn read_blob<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
    <&[u8]>::deserialize(d).map(<[u8]>::to_vec)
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
    let mut out = Vec::with_capacity(HEADER_LEN + m.len() + p.len() + t.len());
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

pub(crate) fn decode(
    version: u32,
    bytes: &[u8],
) -> Result<(MetaSection, PostingsSection, TextSection), IndexError> {
    if bytes.len() < 4 {
        return Err(IndexError::Truncated);
    }
    if &bytes[..4] != MAGIC {
        return Err(IndexError::BadMagic);
    }
    if bytes.len() < HEADER_LEN {
        return Err(IndexError::Truncated);
    }
    let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    if word(4) != version {
        return Err(IndexError::UnsupportedVersion(word(4)));
    }
    let lens = [word(8) as usize, word(12) as usize, word(16) as usize];
    let total = lens
        .iter()
        .try_fold(HEADER_LEN, |a, &l| a.checked_add(l))
        .ok_or(IndexError::Corrupt("section lengths overflow"))?;
    if bytes.len() < total {
        return Err(IndexError::Truncated);
    }
    if bytes.len() > total {
        return Err(IndexError::Corrupt("trailing bytes"));
    }
    let a = HEADER_LEN + lens[0];
    let b = a + lens[1];
    let bad = |_| IndexError::Corrupt("section decode failed");
    let meta = if version == 2 {
        decode_legacy_meta(&bytes[HEADER_LEN..a])?
    } else {
        decode_meta_v3(&bytes[HEADER_LEN..a])?
    };
    let mut post: PostingsSection = postcard::from_bytes(&bytes[a..b]).map_err(bad)?;
    post.packed = version >= 3;
    let text = TextSection::decode(&bytes[b..total], version)?;
    post.validate()?;
    if text.len() != meta.docs.len() {
        return Err(IndexError::Corrupt("text/doc count mismatch"));
    }
    Ok((meta, post, text))
}
