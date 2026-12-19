//! Numeric opcode DSL.
//!
//! Two wire modes share the same opcodes:
//!
//! * **Text-numeric**: whitespace-separated unsigned decimal tokens. The token
//!   `0` terminates each instruction and never appears as an argument. Fields
//!   that may be zero or negative are offset / zigzag encoded so every argument
//!   is `>= 1`.
//! * **Binary**: each instruction is a COBS frame terminated by the byte `0x00`.
//!   Raw little-endian integers (including zeros) are legal *inside* the frame
//!   because COBS guarantees the encoded bytes contain no `0x00`.

use crate::cobs;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::record::{
    OP_COMPACT, OP_CREATE, OP_DELETE, OP_GET, OP_INSERT, OP_LINK, OP_LINKS, OP_SEARCH, OP_UPDATE,
};

/// Offset added to signed int8 vector components in text mode.
/// `i8` in `-128..=127` maps to tokens `1..=256`.
pub const I8_TEXT_BIAS: i32 = 129;

pub fn encode_u32_text(v: u32) -> u32 {
    v.saturating_add(1)
}

pub fn decode_u32_text(tok: u32) -> Result<u32> {
    tok.checked_sub(1)
        .ok_or(Error::Dsl("offset token must be >= 1"))
}

pub fn encode_i8_text(v: i8) -> u32 {
    (v as i32 + I8_TEXT_BIAS) as u32
}

pub fn decode_i8_text(tok: u32) -> Result<i8> {
    if tok < 1 || tok > 256 {
        return Err(Error::Dsl("int8 token out of range"));
    }
    Ok((tok as i32 - I8_TEXT_BIAS) as i8)
}

pub fn zigzag_encode(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

pub fn zigzag_decode(v: u32) -> i32 {
    ((v >> 1) as i32) ^ (-((v & 1) as i32))
}

pub fn encode_i32_text(v: i32) -> u32 {
    zigzag_encode(v).saturating_add(1)
}

pub fn decode_i32_text(tok: u32) -> Result<i32> {
    Ok(zigzag_decode(decode_u32_text(tok)?))
}

pub fn encode_score_text(score: f32) -> u32 {
    let micros = (score * 1_000_000.0).round() as i32;
    encode_i32_text(micros)
}

/// Tokenize a text-numeric stream into instructions (each ended by `0`).
pub fn split_text_commands(input: &str) -> Result<Vec<Vec<u32>>> {
    let mut cmds = Vec::new();
    let mut cur = Vec::new();
    for raw in input.split_whitespace() {
        let tok: u32 = raw
            .parse()
            .map_err(|_| Error::Dsl("text token is not an unsigned integer"))?;
        if tok == 0 {
            if cur.is_empty() {
                return Err(Error::Dsl("empty instruction"));
            }
            cmds.push(std::mem::take(&mut cur));
        } else {
            cur.push(tok);
        }
    }
    if !cur.is_empty() {
        return Err(Error::Dsl("unterminated instruction (missing 0)"));
    }
    Ok(cmds)
}

struct TextCursor<'a> {
    toks: &'a [u32],
    i: usize,
}

impl<'a> TextCursor<'a> {
    fn next(&mut self) -> Result<u32> {
        if self.i >= self.toks.len() {
            return Err(Error::Dsl("truncated instruction"));
        }
        let v = self.toks[self.i];
        self.i += 1;
        Ok(v)
    }
    fn finish(&self) -> Result<()> {
        if self.i != self.toks.len() {
            return Err(Error::Dsl("extra tokens in instruction"));
        }
        Ok(())
    }
}

fn require_raw_nonzero(tok: u32, what: &'static str) -> Result<u32> {
    if tok == 0 {
        return Err(Error::Dsl(what));
    }
    Ok(tok)
}

/// Execute one text-numeric instruction (tokens exclude the trailing `0`).
pub fn exec_text_command(engine: &mut Engine, toks: &[u32]) -> Result<Vec<u32>> {
    if toks.is_empty() {
        return Err(Error::Dsl("empty instruction"));
    }
    let mut c = TextCursor { toks, i: 0 };
    let op = c.next()?;
    let mut out = Vec::new();
    match op as u8 {
        OP_CREATE => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let dim = require_raw_nonzero(c.next()?, "dimension must be >= 1")?;
            if dim > u16::MAX as u32 {
                return Err(Error::Dsl("dimension too large"));
            }
            c.finish()?;
            engine.create_collection(col, dim as u16)?;
            out.extend_from_slice(&[OP_CREATE as u32, col, dim]);
        }
        OP_INSERT | OP_UPDATE => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let rec = decode_u32_text(c.next()?)?;
            let dim = engine.collection_dim(col)? as usize;
            let mut q = Vec::with_capacity(dim);
            for _ in 0..dim {
                q.push(decode_i8_text(c.next()?)?);
            }
            let payload_len = decode_u32_text(c.next()?)? as usize;
            let mut payload = Vec::with_capacity(payload_len.saturating_mul(4));
            for _ in 0..payload_len {
                let word = decode_u32_text(c.next()?)?;
                payload.extend_from_slice(&word.to_le_bytes());
            }
            c.finish()?;
            if op as u8 == OP_INSERT {
                engine.insert_i8(col, rec, &q, &payload)?;
            } else {
                engine.update_i8(col, rec, &q, &payload)?;
            }
            out.extend_from_slice(&[op, col, encode_u32_text(rec)]);
        }
        OP_DELETE => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let rec = decode_u32_text(c.next()?)?;
            c.finish()?;
            engine.delete(col, rec)?;
            out.extend_from_slice(&[OP_DELETE as u32, col, encode_u32_text(rec)]);
        }
        OP_SEARCH => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let k = require_raw_nonzero(c.next()?, "k must be >= 1")?;
            let dim = engine.collection_dim(col)? as usize;
            let mut q = Vec::with_capacity(dim);
            for _ in 0..dim {
                q.push(decode_i8_text(c.next()?)?);
            }
            c.finish()?;
            let hits = engine.search_i8(col, k, &q)?;
            out.push(OP_SEARCH as u32);
            out.push(encode_u32_text(hits.len() as u32));
            for h in hits {
                out.push(encode_u32_text(h.rec_id));
                out.push(encode_score_text(h.score));
            }
        }
        OP_LINK => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let a = decode_u32_text(c.next()?)?;
            let b = decode_u32_text(c.next()?)?;
            let w = decode_i32_text(c.next()?)?;
            c.finish()?;
            engine.link(col, a, b, w)?;
            out.extend_from_slice(&[OP_LINK as u32, col, encode_u32_text(a), encode_u32_text(b)]);
        }
        OP_COMPACT => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            c.finish()?;
            let _ = engine.collection_dim(col)?;
            let stats = engine.compact()?;
            out.extend_from_slice(&[
                OP_COMPACT as u32,
                encode_u32_text(stats.collections),
                encode_u32_text(stats.live_records),
                encode_u32_text(stats.frames),
                encode_u32_text((stats.bytes & 0xFFFF_FFFF) as u32),
                encode_u32_text((stats.bytes >> 32) as u32),
                encode_u32_text(stats.links),
            ]);
        }
        OP_LINKS => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let rec = decode_u32_text(c.next()?)?;
            c.finish()?;
            let links = engine.links(col, rec)?;
            out.push(OP_LINKS as u32);
            out.push(links.len() as u32 + 1); // count may be 0
            for (other, w) in links {
                out.push(encode_u32_text(other));
                out.push(encode_i32_text(w));
            }
        }
        OP_GET => {
            let col = require_raw_nonzero(c.next()?, "collection id must be >= 1")?;
            let rec = decode_u32_text(c.next()?)?;
            c.finish()?;
            let payload = engine.get_payload(col, rec)?;
            if payload.len() % 4 != 0 {
                return Err(Error::Dsl("payload is not a u32 sequence"));
            }
            out.push(OP_GET as u32);
            out.push(encode_u32_text((payload.len() / 4) as u32));
            for chunk in payload.chunks_exact(4) {
                let word = u32::from_le_bytes(chunk.try_into().unwrap());
                out.push(encode_u32_text(word));
            }
        }
        _ => return Err(Error::Dsl("unknown opcode")),
    }
    out.push(0);
    Ok(out)
}

pub fn exec_text(engine: &mut Engine, input: &str) -> Result<String> {
    let cmds = split_text_commands(input)?;
    let mut tokens = Vec::new();
    for cmd in cmds {
        match exec_text_command(engine, &cmd) {
            Ok(resp) => tokens.extend(resp),
            Err(e) => {
                tokens.extend_from_slice(&[255, e.code(), 0]);
            }
        }
    }
    Ok(tokens
        .iter()
        .map(|t| t.to_string())
        .collect::<Vec<_>>()
        .join(" "))
}

// ----- binary DSL -----

struct BinCursor<'a> {
    buf: &'a [u8],
    i: usize,
}

impl<'a> BinCursor<'a> {
    fn rest(&self) -> usize {
        self.buf.len().saturating_sub(self.i)
    }
    fn u8(&mut self) -> Result<u8> {
        if self.rest() < 1 {
            return Err(Error::Dsl("truncated binary instruction"));
        }
        let v = self.buf[self.i];
        self.i += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16> {
        if self.rest() < 2 {
            return Err(Error::Dsl("truncated binary instruction"));
        }
        let v = u16::from_le_bytes(self.buf[self.i..self.i + 2].try_into().unwrap());
        self.i += 2;
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32> {
        if self.rest() < 4 {
            return Err(Error::Dsl("truncated binary instruction"));
        }
        let v = u32::from_le_bytes(self.buf[self.i..self.i + 4].try_into().unwrap());
        self.i += 4;
        Ok(v)
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.rest() < n {
            return Err(Error::Dsl("truncated binary instruction"));
        }
        let s = &self.buf[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn finish(&self) -> Result<()> {
        if self.rest() != 0 {
            return Err(Error::Dsl("trailing bytes in binary instruction"));
        }
        Ok(())
    }
}

pub fn exec_binary_command(engine: &mut Engine, decoded: &[u8]) -> Result<Vec<u8>> {
    let mut c = BinCursor { buf: decoded, i: 0 };
    let op = c.u8()?;
    let mut out = Vec::new();
    match op {
        OP_CREATE => {
            let col = c.u32()?;
            let dim = c.u16()?;
            c.finish()?;
            engine.create_collection(col, dim)?;
            out.push(OP_CREATE);
            out.extend_from_slice(&col.to_le_bytes());
            out.extend_from_slice(&dim.to_le_bytes());
        }
        OP_INSERT | OP_UPDATE => {
            let col = c.u32()?;
            let rec = c.u32()?;
            let dim = c.u16()? as usize;
            let qbytes = c.take(dim)?;
            let q: Vec<i8> = qbytes.iter().map(|&b| b as i8).collect();
            let plen = c.u32()? as usize;
            let payload = c.take(plen)?.to_vec();
            c.finish()?;
            if op == OP_INSERT {
                engine.insert_i8(col, rec, &q, &payload)?;
            } else {
                engine.update_i8(col, rec, &q, &payload)?;
            }
            out.push(op);
            out.extend_from_slice(&col.to_le_bytes());
            out.extend_from_slice(&rec.to_le_bytes());
        }
        OP_DELETE => {
            let col = c.u32()?;
            let rec = c.u32()?;
            c.finish()?;
            engine.delete(col, rec)?;
            out.push(OP_DELETE);
            out.extend_from_slice(&col.to_le_bytes());
            out.extend_from_slice(&rec.to_le_bytes());
        }
        OP_SEARCH => {
            let col = c.u32()?;
            let k = c.u32()?;
            let dim = c.u16()? as usize;
            let qbytes = c.take(dim)?;
            let q: Vec<i8> = qbytes.iter().map(|&b| b as i8).collect();
            c.finish()?;
            let hits = engine.search_i8(col, k, &q)?;
            out.push(OP_SEARCH);
            out.extend_from_slice(&(hits.len() as u32).to_le_bytes());
            for h in hits {
                out.extend_from_slice(&h.rec_id.to_le_bytes());
                out.extend_from_slice(&h.score.to_le_bytes());
            }
        }
        OP_LINK => {
            let col = c.u32()?;
            let a = c.u32()?;
            let b = c.u32()?;
            let w = c.i32()?;
            c.finish()?;
            engine.link(col, a, b, w)?;
            out.push(OP_LINK);
            out.extend_from_slice(&col.to_le_bytes());
            out.extend_from_slice(&a.to_le_bytes());
            out.extend_from_slice(&b.to_le_bytes());
        }
        OP_COMPACT => {
            let col = c.u32()?;
            c.finish()?;
            let _ = engine.collection_dim(col)?;
            let stats = engine.compact()?;
            out.push(OP_COMPACT);
            out.extend_from_slice(&stats.collections.to_le_bytes());
            out.extend_from_slice(&stats.live_records.to_le_bytes());
            out.extend_from_slice(&stats.frames.to_le_bytes());
            out.extend_from_slice(&stats.bytes.to_le_bytes());
            out.extend_from_slice(&stats.links.to_le_bytes());
        }
        OP_LINKS => {
            let col = c.u32()?;
            let rec = c.u32()?;
            c.finish()?;
            let links = engine.links(col, rec)?;
            out.push(OP_LINKS);
            out.extend_from_slice(&(links.len() as u32).to_le_bytes());
            for (other, w) in links {
                out.extend_from_slice(&other.to_le_bytes());
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        OP_GET => {
            let col = c.u32()?;
            let rec = c.u32()?;
            c.finish()?;
            let payload = engine.get_payload(col, rec)?;
            out.push(OP_GET);
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&payload);
        }
        _ => return Err(Error::Dsl("unknown opcode")),
    }
    Ok(out)
}

/// Execute a binary stream of COBS frames delimited by `0x00`.
pub fn exec_binary(engine: &mut Engine, stream: &[u8]) -> Result<Vec<u8>> {
    let mut response = Vec::new();
    let mut i = 0usize;
    if stream.is_empty() {
        return Ok(response);
    }
    while i < stream.len() {
        let start = i;
        while i < stream.len() && stream[i] != 0 {
            i += 1;
        }
        if i == start {
            return Err(Error::Dsl("empty binary frame"));
        }
        if i >= stream.len() {
            return Err(Error::Dsl("binary instruction missing 0x00 delimiter"));
        }
        let decoded = cobs::decode(&stream[start..i])?;
        match exec_binary_command(engine, &decoded) {
            Ok(body) => cobs::encode_frame(&body, &mut response),
            Err(e) => {
                let mut err = vec![255u8];
                err.extend_from_slice(&e.code().to_le_bytes());
                cobs::encode_frame(&err, &mut response);
            }
        }
        i += 1;
    }
    Ok(response)
}

/// Helpers to build binary instructions (used by tests, CLI and benches).
pub mod bin {
    use super::*;

    pub fn frame(decoded: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        cobs::encode_frame(decoded, &mut out);
        out
    }

    pub fn create(col: u32, dim: u16) -> Vec<u8> {
        let mut d = vec![OP_CREATE];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&dim.to_le_bytes());
        frame(&d)
    }

    pub fn upsert(update: bool, col: u32, rec: u32, q: &[i8], payload: &[u8]) -> Vec<u8> {
        let mut d = vec![if update { OP_UPDATE } else { OP_INSERT }];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&rec.to_le_bytes());
        d.extend_from_slice(&(q.len() as u16).to_le_bytes());
        d.extend(q.iter().map(|&x| x as u8));
        d.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        d.extend_from_slice(payload);
        frame(&d)
    }

    pub fn delete(col: u32, rec: u32) -> Vec<u8> {
        let mut d = vec![OP_DELETE];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&rec.to_le_bytes());
        frame(&d)
    }

    pub fn search(col: u32, k: u32, q: &[i8]) -> Vec<u8> {
        let mut d = vec![OP_SEARCH];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&k.to_le_bytes());
        d.extend_from_slice(&(q.len() as u16).to_le_bytes());
        d.extend(q.iter().map(|&x| x as u8));
        frame(&d)
    }

    pub fn link(col: u32, a: u32, b: u32, w: i32) -> Vec<u8> {
        let mut d = vec![OP_LINK];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&a.to_le_bytes());
        d.extend_from_slice(&b.to_le_bytes());
        d.extend_from_slice(&w.to_le_bytes());
        frame(&d)
    }

    pub fn compact(col: u32) -> Vec<u8> {
        let mut d = vec![OP_COMPACT];
        d.extend_from_slice(&col.to_le_bytes());
        frame(&d)
    }

    pub fn links(col: u32, rec: u32) -> Vec<u8> {
        let mut d = vec![OP_LINKS];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&rec.to_le_bytes());
        frame(&d)
    }

    pub fn get(col: u32, rec: u32) -> Vec<u8> {
        let mut d = vec![OP_GET];
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&rec.to_le_bytes());
        frame(&d)
    }
}

/// Build a text-numeric insert/update/search fragment for tests and the CLI.
pub fn text_i8_vector(q: &[i8]) -> String {
    q.iter()
        .map(|&v| encode_i8_text(v).to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_never_encodes_as_argument() {
        assert_eq!(encode_u32_text(0), 1);
        assert_eq!(decode_u32_text(1).unwrap(), 0);
        assert_eq!(encode_i8_text(0), 129);
        assert_eq!(decode_i8_text(129).unwrap(), 0);
        assert_eq!(encode_i8_text(-128), 1);
        assert_eq!(encode_i8_text(127), 256);
        assert_ne!(encode_i32_text(0), 0);
        assert_eq!(decode_i32_text(encode_i32_text(-7)).unwrap(), -7);
    }

    #[test]
    fn split_requires_terminator() {
        assert!(split_text_commands("1 1 128").is_err());
        let cmds = split_text_commands("1 1 128 0 7 1 0").unwrap();
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0], vec![1, 1, 128]);
    }
}
