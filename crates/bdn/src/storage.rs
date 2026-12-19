//! Append-only COBS-framed log with mmap reads and compaction rewrite.

use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use memmap2::Mmap;

use crate::cobs;
use crate::error::{Error, Result};

pub struct Storage {
    path: PathBuf,
    file: File,
    mmap: Option<Mmap>,
    len: u64,
    map_stale: bool,
}

impl Storage {
    pub fn create(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
            mmap: None,
            len: 0,
            map_stale: true,
        })
    }

    pub fn open(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let len = file.metadata()?.len();
        let mut s = Self {
            path: path.to_path_buf(),
            file,
            mmap: None,
            len,
            map_stale: true,
        };
        s.remap()?;
        Ok(s)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn remap(&mut self) -> Result<()> {
        self.file.flush()?;
        if self.len == 0 {
            self.mmap = None;
            self.map_stale = false;
            return Ok(());
        }
        let mmap = unsafe { Mmap::map(&self.file)? };
        if mmap.len() as u64 != self.len {
            return Err(Error::Corrupt("mmap length mismatch"));
        }
        self.mmap = Some(mmap);
        self.map_stale = false;
        Ok(())
    }

    pub fn ensure_mapped(&mut self) -> Result<&[u8]> {
        if self.map_stale {
            self.remap()?;
        }
        match &self.mmap {
            Some(m) => Ok(&m[..]),
            None => Ok(&[]),
        }
    }

    pub fn append_encoded_frame(&mut self, decoded: &[u8]) -> Result<(u64, u32)> {
        let mut encoded = Vec::new();
        cobs::encode(decoded, &mut encoded);
        debug_assert!(!encoded.contains(&0));
        let off = self.len;
        self.file.seek(SeekFrom::Start(self.len))?;
        self.file.write_all(&encoded)?;
        self.file.write_all(&[0])?;
        self.len += encoded.len() as u64 + 1;
        self.map_stale = true;
        Ok((off, encoded.len() as u32))
    }

    pub fn sync(&mut self) -> Result<()> {
        self.file.sync_all()?;
        Ok(())
    }

    /// Iterate encoded frames: `(offset, encoded_bytes_without_delimiter)`.
    pub fn for_each_frame<F>(&mut self, mut f: F) -> Result<()>
    where
        F: FnMut(u64, &[u8]) -> Result<()>,
    {
        let data = self.ensure_mapped()?.to_vec();
        let mut i = 0usize;
        while i < data.len() {
            let start = i;
            while i < data.len() && data[i] != 0 {
                i += 1;
            }
            if i == start {
                return Err(Error::Corrupt("empty frame"));
            }
            if i >= data.len() {
                return Err(Error::Corrupt("missing delimiter"));
            }
            f(start as u64, &data[start..i])?;
            i += 1; // skip 0x00 delimiter
        }
        Ok(())
    }

    pub fn read_decoded_at(&mut self, offset: u64, encoded_len: u32) -> Result<Vec<u8>> {
        let data = self.ensure_mapped()?;
        let start = offset as usize;
        let end = start + encoded_len as usize;
        if end > data.len() {
            return Err(Error::Corrupt("frame out of range"));
        }
        cobs::decode(&data[start..end])
    }

    /// Rewrite the log to `tmp_path` using the provided decoded frames, then
    /// atomically replace the live file.
    pub fn rewrite_with_frames(&mut self, frames: &[Vec<u8>]) -> Result<()> {
        let tmp = {
            let mut p = self.path.as_os_str().to_os_string();
            p.push(".tmp");
            PathBuf::from(p)
        };
        {
            let mut out = File::create(&tmp)?;
            let mut encoded = Vec::new();
            for frame in frames {
                cobs::encode(frame, &mut encoded);
                debug_assert!(!encoded.contains(&0));
                out.write_all(&encoded)?;
                out.write_all(&[0])?;
            }
            out.sync_all()?;
        }
        // Drop mmap before replacing the file.
        self.mmap = None;
        fs::rename(&tmp, &self.path)?;
        self.file = OpenOptions::new().read(true).write(true).open(&self.path)?;
        self.len = self.file.metadata()?.len();
        self.map_stale = true;
        self.remap()?;
        Ok(())
    }
}

/// Verify that a raw database image is a strict sequence of COBS frames
/// separated by `0x00`, with no stray zeros inside frames.
pub fn verify_framing(bytes: &[u8]) -> Result<usize> {
    if bytes.is_empty() {
        return Ok(0);
    }
    if *bytes.last().unwrap() != 0 {
        return Err(Error::Corrupt("file must end with delimiter"));
    }
    let mut frames = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && bytes[i] != 0 {
            i += 1;
        }
        if i == start {
            return Err(Error::Corrupt("consecutive delimiters"));
        }
        if i >= bytes.len() {
            return Err(Error::Corrupt("unterminated frame"));
        }
        let frame = &bytes[start..i];
        if frame.contains(&0) {
            return Err(Error::Corrupt("stray zero inside frame"));
        }
        let _ = cobs::decode(frame)?;
        frames += 1;
        i += 1;
    }
    Ok(frames)
}
