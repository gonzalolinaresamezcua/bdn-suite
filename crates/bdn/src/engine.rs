//! BDN engine: collections, quantized vectors, encrypted payloads, links.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::cobs;
use crate::crypto::EngineKey;
use crate::error::{Error, Result};
use crate::quant::{self, Quantized};
use crate::record::{self, Record};
use crate::search::{score_against, Hit, TopK};
use crate::storage::{self, Storage};

#[derive(Clone, Debug)]
pub struct LiveRecord {
    pub rec_id: u32,
    pub q: Vec<i8>,
    pub scale: f32,
    pub norm: f32,
    pub frame_off: u64,
    pub frame_len: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Collection {
    pub dim: u16,
    pub records: HashMap<u32, LiveRecord>,
    pub links: HashMap<u32, Vec<(u32, i32)>>,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub collections: u32,
    pub live_records: u32,
    pub frames: u32,
    pub bytes: u64,
    pub links: u32,
}

pub struct Engine {
    path: PathBuf,
    storage: Storage,
    key: EngineKey,
    collections: HashMap<u32, Collection>,
    frames: u32,
}

impl Engine {
    pub fn create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if path.exists() {
            fs::remove_file(&path)?;
        }
        let _ = crate::crypto::remove_key(&path);
        let key = EngineKey::generate();
        key.save(&path)?;
        let mut storage = Storage::create(&path)?;
        let mut header = Vec::new();
        record::encode_header(&mut header);
        storage.append_encoded_frame(&header)?;
        storage.sync()?;
        storage.remap()?;
        Ok(Self {
            path,
            storage,
            key,
            collections: HashMap::new(),
            frames: 1,
        })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let key = EngineKey::load(&path)?;
        let storage = Storage::open(&path)?;
        let mut engine = Self {
            path,
            storage,
            key,
            collections: HashMap::new(),
            frames: 0,
        };
        engine.replay()?;
        Ok(engine)
    }

    pub fn open_or_create(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if path.exists() {
            Self::open(path)
        } else {
            Self::create(path)
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn stats(&self) -> Stats {
        let mut live = 0u32;
        let mut links = 0u32;
        for col in self.collections.values() {
            live += col.records.len() as u32;
            for v in col.links.values() {
                links += v.len() as u32;
            }
        }
        Stats {
            collections: self.collections.len() as u32,
            live_records: live,
            frames: self.frames,
            bytes: self.storage.len(),
            links,
        }
    }

    pub fn collection_dim(&self, col: u32) -> Result<u16> {
        self.collections
            .get(&col)
            .map(|c| c.dim)
            .ok_or(Error::CollectionMissing(col))
    }

    pub fn has_collection(&self, col: u32) -> bool {
        self.collections.contains_key(&col)
    }

    pub fn list_record_ids(&self, col: u32) -> Result<Vec<u32>> {
        let c = self
            .collections
            .get(&col)
            .ok_or(Error::CollectionMissing(col))?;
        let mut ids: Vec<u32> = c.records.keys().copied().collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn record_exists(&self, col: u32, rec: u32) -> bool {
        self.collections
            .get(&col)
            .map(|c| c.records.contains_key(&rec))
            .unwrap_or(false)
    }

    pub fn create_collection(&mut self, col: u32, dim: u16) -> Result<()> {
        if col == 0 {
            return Err(Error::InvalidArgument("collection id must be >= 1"));
        }
        quant::check_dim(dim as usize)?;
        if self.collections.contains_key(&col) {
            return Err(Error::CollectionExists(col));
        }
        let mut buf = Vec::new();
        record::encode_create(col, dim, &mut buf);
        self.storage.append_encoded_frame(&buf)?;
        self.frames += 1;
        self.collections.insert(
            col,
            Collection {
                dim,
                records: HashMap::new(),
                links: HashMap::new(),
            },
        );
        Ok(())
    }

    pub fn insert_f32(&mut self, col: u32, rec: u32, vector: &[f32], payload: &[u8]) -> Result<()> {
        let q = quant::quantize_f32(vector)?;
        self.insert_quant(col, rec, &q, payload, false)
    }

    pub fn update_f32(&mut self, col: u32, rec: u32, vector: &[f32], payload: &[u8]) -> Result<()> {
        let q = quant::quantize_f32(vector)?;
        self.insert_quant(col, rec, &q, payload, true)
    }

    pub fn insert_i8(&mut self, col: u32, rec: u32, vector: &[i8], payload: &[u8]) -> Result<()> {
        let q = quant::from_i8(vector)?;
        self.insert_quant(col, rec, &q, payload, false)
    }

    pub fn update_i8(&mut self, col: u32, rec: u32, vector: &[i8], payload: &[u8]) -> Result<()> {
        let q = quant::from_i8(vector)?;
        self.insert_quant(col, rec, &q, payload, true)
    }

    fn insert_quant(
        &mut self,
        col: u32,
        rec: u32,
        q: &Quantized,
        payload: &[u8],
        update: bool,
    ) -> Result<()> {
        let dim = self.collection_dim(col)?;
        if q.q.len() != dim as usize {
            return Err(Error::DimMismatch {
                expected: dim,
                got: q.q.len(),
            });
        }
        let exists = self
            .collections
            .get(&col)
            .map(|c| c.records.contains_key(&rec))
            .unwrap_or(false);
        if update && !exists {
            return Err(Error::RecordMissing { col, rec });
        }
        if !update && exists {
            return Err(Error::RecordExists { col, rec });
        }

        let (nonce, ciphertext) = self.key.encrypt(payload)?;
        let mut buf = Vec::new();
        record::encode_upsert(
            update,
            col,
            rec,
            &q.q,
            q.scale,
            q.norm,
            &nonce,
            &ciphertext,
            &mut buf,
        );
        let (off, len) = self.storage.append_encoded_frame(&buf)?;
        self.frames += 1;
        let live = LiveRecord {
            rec_id: rec,
            q: q.q.clone(),
            scale: q.scale,
            norm: q.norm,
            frame_off: off,
            frame_len: len,
        };
        self.collections
            .get_mut(&col)
            .unwrap()
            .records
            .insert(rec, live);
        Ok(())
    }

    pub fn delete(&mut self, col: u32, rec: u32) -> Result<()> {
        {
            let c = self
                .collections
                .get(&col)
                .ok_or(Error::CollectionMissing(col))?;
            if !c.records.contains_key(&rec) {
                return Err(Error::RecordMissing { col, rec });
            }
        }
        let mut buf = Vec::new();
        record::encode_delete(col, rec, &mut buf);
        self.storage.append_encoded_frame(&buf)?;
        self.frames += 1;
        let c = self.collections.get_mut(&col).unwrap();
        c.records.remove(&rec);
        c.links.remove(&rec);
        for neighbors in c.links.values_mut() {
            neighbors.retain(|(other, _)| *other != rec);
        }
        Ok(())
    }

    pub fn search_f32(&mut self, col: u32, k: u32, query: &[f32]) -> Result<Vec<Hit>> {
        let q = quant::quantize_f32(query)?;
        self.search_quant(col, k, &q)
    }

    pub fn search_i8(&mut self, col: u32, k: u32, query: &[i8]) -> Result<Vec<Hit>> {
        let q = quant::from_i8(query)?;
        self.search_quant(col, k, &q)
    }

    fn search_quant(&mut self, col: u32, k: u32, query: &Quantized) -> Result<Vec<Hit>> {
        let dim = self.collection_dim(col)?;
        if query.q.len() != dim as usize {
            return Err(Error::DimMismatch {
                expected: dim,
                got: query.q.len(),
            });
        }
        if k == 0 {
            return Err(Error::InvalidArgument("k must be >= 1"));
        }
        let collection = self.collections.get(&col).unwrap();
        let mut top = TopK::new(k as usize);
        for rec in collection.records.values() {
            let score = score_against(query, &rec.q, rec.scale, rec.norm);
            top.push(rec.rec_id, score);
        }
        Ok(top.into_sorted())
    }

    pub fn link(&mut self, col: u32, a: u32, b: u32, weight: i32) -> Result<()> {
        {
            let c = self
                .collections
                .get(&col)
                .ok_or(Error::CollectionMissing(col))?;
            if !c.records.contains_key(&a) {
                return Err(Error::RecordMissing { col, rec: a });
            }
            if !c.records.contains_key(&b) {
                return Err(Error::RecordMissing { col, rec: b });
            }
        }
        let mut buf = Vec::new();
        record::encode_link(col, a, b, weight, &mut buf);
        self.storage.append_encoded_frame(&buf)?;
        self.frames += 1;
        self.apply_link(col, a, b, weight);
        Ok(())
    }

    fn apply_link(&mut self, col: u32, a: u32, b: u32, weight: i32) {
        let c = self.collections.get_mut(&col).unwrap();
        upsert_neighbor(c.links.entry(a).or_default(), b, weight);
        if a != b {
            upsert_neighbor(c.links.entry(b).or_default(), a, weight);
        }
    }

    pub fn links(&self, col: u32, rec: u32) -> Result<Vec<(u32, i32)>> {
        let c = self
            .collections
            .get(&col)
            .ok_or(Error::CollectionMissing(col))?;
        if !c.records.contains_key(&rec) {
            return Err(Error::RecordMissing { col, rec });
        }
        Ok(c.links.get(&rec).cloned().unwrap_or_default())
    }

    pub fn get_payload(&mut self, col: u32, rec: u32) -> Result<Vec<u8>> {
        let (off, len) = {
            let c = self
                .collections
                .get(&col)
                .ok_or(Error::CollectionMissing(col))?;
            let live = c
                .records
                .get(&rec)
                .ok_or(Error::RecordMissing { col, rec })?;
            (live.frame_off, live.frame_len)
        };
        let decoded = self.storage.read_decoded_at(off, len)?;
        let (nonce, ct) = record::upsert_cipher_view(&decoded)?;
        self.key.decrypt(nonce, ct)
    }

    pub fn compact(&mut self) -> Result<Stats> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut header = Vec::new();
        record::encode_header(&mut header);
        frames.push(header);

        let mut col_ids: Vec<u32> = self.collections.keys().copied().collect();
        col_ids.sort_unstable();
        for col_id in col_ids {
            let col = self.collections.get(&col_id).unwrap();
            let mut buf = Vec::new();
            record::encode_create(col_id, col.dim, &mut buf);
            frames.push(buf);

            let mut rec_ids: Vec<u32> = col.records.keys().copied().collect();
            rec_ids.sort_unstable();
            for rec_id in rec_ids {
                let live = col.records.get(&rec_id).unwrap();
                let decoded = self
                    .storage
                    .read_decoded_at(live.frame_off, live.frame_len)?;
                match record::decode(&decoded)? {
                    Record::Upsert {
                        col,
                        rec,
                        q,
                        scale,
                        norm,
                        nonce,
                        ciphertext,
                        ..
                    } => {
                        let mut out = Vec::new();
                        record::encode_upsert(
                            false,
                            col,
                            rec,
                            &q,
                            scale,
                            norm,
                            &nonce,
                            &ciphertext,
                            &mut out,
                        );
                        frames.push(out);
                    }
                    _ => return Err(Error::Corrupt("live record is not upsert")),
                }
            }

            // Emit each undirected link once (a <= b).
            let mut emitted = Vec::new();
            for (&a, neighbors) in &col.links {
                for &(b, w) in neighbors {
                    if a <= b {
                        emitted.push((a, b, w));
                    }
                }
            }
            emitted.sort_unstable();
            emitted.dedup();
            for (a, b, w) in emitted {
                if col.records.contains_key(&a) && col.records.contains_key(&b) {
                    let mut buf = Vec::new();
                    record::encode_link(col_id, a, b, w, &mut buf);
                    frames.push(buf);
                }
            }
        }

        self.storage.rewrite_with_frames(&frames)?;
        self.collections.clear();
        self.frames = 0;
        self.replay()?;
        Ok(self.stats())
    }

    pub fn flush(&mut self) -> Result<()> {
        self.storage.sync()?;
        self.storage.remap()?;
        Ok(())
    }

    pub fn raw_bytes(&mut self) -> Result<Vec<u8>> {
        Ok(self.storage.ensure_mapped()?.to_vec())
    }

    fn replay(&mut self) -> Result<()> {
        self.collections.clear();
        self.frames = 0;
        let mut seen_header = false;
        let mut pending: Vec<(u64, u32, Vec<u8>)> = Vec::new();
        self.storage.for_each_frame(|off, encoded| {
            let decoded = cobs::decode(encoded)?;
            pending.push((off, encoded.len() as u32, decoded));
            Ok(())
        })?;

        for (off, len, decoded) in pending {
            self.frames += 1;
            match record::decode(&decoded)? {
                Record::Header => {
                    if seen_header {
                        return Err(Error::Corrupt("duplicate header"));
                    }
                    seen_header = true;
                }
                Record::Create { col, dim } => {
                    if !seen_header {
                        return Err(Error::Corrupt("missing header"));
                    }
                    self.collections.entry(col).or_insert(Collection {
                        dim,
                        records: HashMap::new(),
                        links: HashMap::new(),
                    });
                }
                Record::Upsert {
                    col,
                    rec,
                    q,
                    scale,
                    norm,
                    ..
                } => {
                    let c = self
                        .collections
                        .get_mut(&col)
                        .ok_or(Error::Corrupt("upsert before create"))?;
                    if q.len() != c.dim as usize {
                        return Err(Error::Corrupt("stored dim mismatch"));
                    }
                    c.records.insert(
                        rec,
                        LiveRecord {
                            rec_id: rec,
                            q,
                            scale,
                            norm,
                            frame_off: off,
                            frame_len: len,
                        },
                    );
                }
                Record::Delete { col, rec } => {
                    if let Some(c) = self.collections.get_mut(&col) {
                        c.records.remove(&rec);
                        c.links.remove(&rec);
                        for neighbors in c.links.values_mut() {
                            neighbors.retain(|(other, _)| *other != rec);
                        }
                    }
                }
                Record::Link { col, a, b, weight } => {
                    if self.collections.contains_key(&col) {
                        self.apply_link(col, a, b, weight);
                    }
                }
            }
        }
        if !seen_header {
            return Err(Error::Corrupt("missing header"));
        }
        Ok(())
    }
}

fn upsert_neighbor(list: &mut Vec<(u32, i32)>, other: u32, weight: i32) {
    if let Some(slot) = list.iter_mut().find(|(id, _)| *id == other) {
        slot.1 = weight;
    } else {
        list.push((other, weight));
    }
}

pub fn verify_db_file(path: &Path) -> Result<usize> {
    let bytes = fs::read(path)?;
    storage::verify_framing(&bytes)
}
