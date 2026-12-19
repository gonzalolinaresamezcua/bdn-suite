//! Engine-managed ChaCha20-Poly1305 payload encryption.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;

use crate::error::{Error, Result};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

#[derive(Clone)]
pub struct EngineKey {
    bytes: [u8; KEY_LEN],
}

impl EngineKey {
    pub fn generate() -> Self {
        let mut bytes = [0u8; KEY_LEN];
        rand::rngs::OsRng.fill_bytes(&mut bytes);
        Self { bytes }
    }

    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.bytes
    }

    pub fn key_path(db_path: &Path) -> PathBuf {
        let mut p = db_path.as_os_str().to_os_string();
        p.push(".key");
        PathBuf::from(p)
    }

    pub fn save(&self, db_path: &Path) -> Result<()> {
        let path = Self::key_path(db_path);
        let mut f = File::create(&path)?;
        f.write_all(&self.bytes)?;
        f.sync_all()?;
        Ok(())
    }

    pub fn load(db_path: &Path) -> Result<Self> {
        let path = Self::key_path(db_path);
        if !path.exists() {
            return Err(Error::KeyMissing);
        }
        let mut f = File::open(&path)?;
        let mut bytes = [0u8; KEY_LEN];
        f.read_exact(&mut bytes)?;
        Ok(Self { bytes })
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<([u8; NONCE_LEN], Vec<u8>)> {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.bytes));
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext)
            .map_err(|_| Error::Crypto)?;
        Ok((nonce_bytes, ciphertext))
    }

    pub fn decrypt(&self, nonce_bytes: &[u8; NONCE_LEN], ciphertext: &[u8]) -> Result<Vec<u8>> {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.bytes));
        let nonce = Nonce::from_slice(nonce_bytes);
        cipher.decrypt(nonce, ciphertext).map_err(|_| Error::Crypto)
    }
}

pub fn remove_key(db_path: &Path) -> Result<()> {
    let path = EngineKey::key_path(db_path);
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_opacity() {
        let key = EngineKey::generate();
        let plain = b"HUMAN_READABLE_SECRET_PAYLOAD";
        let (nonce, ct) = key.encrypt(plain).unwrap();
        assert_ne!(
            &ct[..plain.len().min(ct.len())],
            &plain[..plain.len().min(ct.len())]
        );
        assert!(!contains_slice(&ct, plain));
        let out = key.decrypt(&nonce, &ct).unwrap();
        assert_eq!(out, plain);
    }

    fn contains_slice(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }
}
