//! Binary on-disk / binary-DSL record codec. All integers are little-endian.

use crate::crypto::{NONCE_LEN, TAG_LEN};
use crate::error::{Error, Result};

pub const OP_HEADER: u8 = 0x10;
pub const OP_CREATE: u8 = 1;
pub const OP_INSERT: u8 = 2;
pub const OP_UPDATE: u8 = 3;
pub const OP_DELETE: u8 = 4;
pub const OP_SEARCH: u8 = 5;
pub const OP_LINK: u8 = 6;
pub const OP_COMPACT: u8 = 7;
pub const OP_LINKS: u8 = 8;
pub const OP_GET: u8 = 9;

pub const MAGIC: [u8; 4] = [0xBD, 0xDB, 0x01, 0x01];

#[derive(Clone, Debug)]
pub enum Record {
    Header,
    Create {
        col: u32,
        dim: u16,
    },
    Upsert {
        update: bool,
        col: u32,
        rec: u32,
        q: Vec<i8>,
        scale: f32,
        norm: f32,
        nonce: [u8; NONCE_LEN],
        ciphertext: Vec<u8>,
    },
    Delete {
        col: u32,
        rec: u32,
    },
    Link {
        col: u32,
        a: u32,
        b: u32,
        weight: i32,
    },
}

pub fn encode_header(out: &mut Vec<u8>) {
    out.clear();
    out.push(OP_HEADER);
    out.extend_from_slice(&MAGIC);
}

pub fn encode_create(col: u32, dim: u16, out: &mut Vec<u8>) {
    out.clear();
    out.push(OP_CREATE);
    out.extend_from_slice(&col.to_le_bytes());
    out.extend_from_slice(&dim.to_le_bytes());
}

pub fn encode_upsert(
    update: bool,
    col: u32,
    rec: u32,
    q: &[i8],
    scale: f32,
    norm: f32,
    nonce: &[u8; NONCE_LEN],
    ciphertext: &[u8],
    out: &mut Vec<u8>,
) {
    out.clear();
    out.push(if update { OP_UPDATE } else { OP_INSERT });
    out.extend_from_slice(&col.to_le_bytes());
    out.extend_from_slice(&rec.to_le_bytes());
    out.extend_from_slice(&(q.len() as u16).to_le_bytes());
    out.extend(q.iter().map(|&x| x as u8));
    out.extend_from_slice(&scale.to_le_bytes());
    out.extend_from_slice(&norm.to_le_bytes());
    out.extend_from_slice(&(ciphertext.len() as u32).to_le_bytes());
    out.extend_from_slice(nonce);
    out.extend_from_slice(ciphertext);
}

pub fn encode_delete(col: u32, rec: u32, out: &mut Vec<u8>) {
    out.clear();
    out.push(OP_DELETE);
    out.extend_from_slice(&col.to_le_bytes());
    out.extend_from_slice(&rec.to_le_bytes());
}

pub fn encode_link(col: u32, a: u32, b: u32, weight: i32, out: &mut Vec<u8>) {
    out.clear();
    out.push(OP_LINK);
    out.extend_from_slice(&col.to_le_bytes());
    out.extend_from_slice(&a.to_le_bytes());
    out.extend_from_slice(&b.to_le_bytes());
    out.extend_from_slice(&weight.to_le_bytes());
}

struct Cursor<'a> {
    buf: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, i: 0 }
    }
    fn rest(&self) -> usize {
        self.buf.len().saturating_sub(self.i)
    }
    fn u8(&mut self) -> Result<u8> {
        if self.rest() < 1 {
            return Err(Error::Corrupt("truncated u8"));
        }
        let v = self.buf[self.i];
        self.i += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16> {
        if self.rest() < 2 {
            return Err(Error::Corrupt("truncated u16"));
        }
        let v = u16::from_le_bytes(self.buf[self.i..self.i + 2].try_into().unwrap());
        self.i += 2;
        Ok(v)
    }
    fn u32(&mut self) -> Result<u32> {
        if self.rest() < 4 {
            return Err(Error::Corrupt("truncated u32"));
        }
        let v = u32::from_le_bytes(self.buf[self.i..self.i + 4].try_into().unwrap());
        self.i += 4;
        Ok(v)
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }
    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.rest() < n {
            return Err(Error::Corrupt("truncated bytes"));
        }
        let s = &self.buf[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn finish(self) -> Result<()> {
        if self.rest() != 0 {
            return Err(Error::Corrupt("trailing bytes"));
        }
        Ok(())
    }
}

pub fn decode(buf: &[u8]) -> Result<Record> {
    let mut c = Cursor::new(buf);
    let op = c.u8()?;
    let rec = match op {
        OP_HEADER => {
            let magic = c.take(4)?;
            if magic != MAGIC {
                return Err(Error::Corrupt("bad magic"));
            }
            Record::Header
        }
        OP_CREATE => Record::Create {
            col: c.u32()?,
            dim: c.u16()?,
        },
        OP_INSERT | OP_UPDATE => {
            let col = c.u32()?;
            let rec_id = c.u32()?;
            let dim = c.u16()? as usize;
            let qbytes = c.take(dim)?;
            let q = qbytes.iter().map(|&b| b as i8).collect();
            let scale = c.f32()?;
            let norm = c.f32()?;
            let ct_len = c.u32()? as usize;
            if ct_len < TAG_LEN {
                return Err(Error::Corrupt("ciphertext too short"));
            }
            let nonce_slice = c.take(NONCE_LEN)?;
            let mut nonce = [0u8; NONCE_LEN];
            nonce.copy_from_slice(nonce_slice);
            let ciphertext = c.take(ct_len)?.to_vec();
            Record::Upsert {
                update: op == OP_UPDATE,
                col,
                rec: rec_id,
                q,
                scale,
                norm,
                nonce,
                ciphertext,
            }
        }
        OP_DELETE => Record::Delete {
            col: c.u32()?,
            rec: c.u32()?,
        },
        OP_LINK => Record::Link {
            col: c.u32()?,
            a: c.u32()?,
            b: c.u32()?,
            weight: c.i32()?,
        },
        _ => return Err(Error::Corrupt("unknown opcode")),
    };
    c.finish()?;
    Ok(rec)
}

/// Payload location inside a decoded upsert record, used to decrypt from mmap
/// without keeping plaintext around. Offsets are into the *decoded* buffer.
pub fn upsert_cipher_view(decoded: &[u8]) -> Result<(&[u8; NONCE_LEN], &[u8])> {
    match decode(decoded)? {
        Record::Upsert { .. } => {}
        _ => return Err(Error::Corrupt("not an upsert")),
    }
    // Re-parse to borrow: header layout is fixed after dim.
    let mut c = Cursor::new(decoded);
    let _op = c.u8()?;
    let _col = c.u32()?;
    let _rec = c.u32()?;
    let dim = c.u16()? as usize;
    let _q = c.take(dim)?;
    let _scale = c.f32()?;
    let _norm = c.f32()?;
    let ct_len = c.u32()? as usize;
    let nonce_slice = c.take(NONCE_LEN)?;
    let nonce: &[u8; NONCE_LEN] = nonce_slice.try_into().unwrap();
    let ct = c.take(ct_len)?;
    Ok((nonce, ct))
}
