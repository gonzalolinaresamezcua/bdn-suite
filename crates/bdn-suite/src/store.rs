use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use bdn::engine::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::catalog::{
    search_blob, title_of, validate_record, COL_META, COL_RECORDS, META_REC,
};
use crate::embed::{embed_text, EMBED_DIM};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredRecord {
    pub id: u32,
    pub module: String,
    pub entity: String,
    pub title: String,
    pub search_text: String,
    pub data: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MetaState {
    next_id: u32,
    seeded: bool,
}

impl Default for MetaState {
    fn default() -> Self {
        Self {
            next_id: 1,
            seeded: false,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchHit {
    pub id: u32,
    pub module: String,
    pub entity: String,
    pub title: String,
    pub score: f32,
    pub data: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub latency_us: u128,
    pub hits: Vec<SearchHit>,
}

pub struct Store {
    path: PathBuf,
    engine: Engine,
    meta: MetaState,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("data dir: {e}"))?;
        }
        let mut engine = Engine::open_or_create(&path).map_err(|e| e.to_string())?;
        if !engine.has_collection(COL_RECORDS) {
            engine
                .create_collection(COL_RECORDS, EMBED_DIM as u16)
                .map_err(|e| e.to_string())?;
        }
        if !engine.has_collection(COL_META) {
            engine
                .create_collection(COL_META, 4)
                .map_err(|e| e.to_string())?;
        }
        let mut store = Self {
            path,
            engine,
            meta: MetaState::default(),
        };
        store.load_or_init_meta()?;
        store.engine.flush().map_err(|e| e.to_string())?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn seeded(&self) -> bool {
        self.meta.seeded
    }

    pub fn mark_seeded(&mut self) -> Result<(), String> {
        self.meta.seeded = true;
        self.persist_meta()
    }

    fn load_or_init_meta(&mut self) -> Result<(), String> {
        if self.engine.record_exists(COL_META, META_REC) {
            let raw = self
                .engine
                .get_payload(COL_META, META_REC)
                .map_err(|e| e.to_string())?;
            self.meta = serde_json::from_slice(&raw).map_err(|e| format!("meta: {e}"))?;
        } else {
            self.meta = MetaState::default();
            self.persist_meta()?;
        }
        Ok(())
    }

    fn persist_meta(&mut self) -> Result<(), String> {
        let raw = serde_json::to_vec(&self.meta).map_err(|e| e.to_string())?;
        let vector = [1.0f32, 0.0, 0.0, 0.0];
        if self.engine.record_exists(COL_META, META_REC) {
            self.engine
                .update_f32(COL_META, META_REC, &vector, &raw)
                .map_err(|e| e.to_string())?;
        } else {
            self.engine
                .insert_f32(COL_META, META_REC, &vector, &raw)
                .map_err(|e| e.to_string())?;
        }
        self.engine.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn encode(rec: &StoredRecord) -> Result<Vec<u8>, String> {
        serde_json::to_vec(rec).map_err(|e| e.to_string())
    }

    fn decode(raw: &[u8]) -> Result<StoredRecord, String> {
        serde_json::from_slice(raw).map_err(|e| format!("payload: {e}"))
    }

    pub fn create(
        &mut self,
        module: &str,
        entity: &str,
        mut data: Map<String, Value>,
    ) -> Result<StoredRecord, String> {
        data.remove("id");
        validate_record(module, entity, &data)?;
        let id = self.meta.next_id;
        self.meta.next_id = self.meta.next_id.saturating_add(1);
        let rec = StoredRecord {
            id,
            module: module.to_string(),
            entity: entity.to_string(),
            title: title_of(module, entity, &data),
            search_text: search_blob(module, entity, &data),
            data,
        };
        let payload = Self::encode(&rec)?;
        let vector = embed_text(&rec.search_text);
        self.engine
            .insert_f32(COL_RECORDS, id, &vector, &payload)
            .map_err(|e| e.to_string())?;
        self.persist_meta()?;
        Ok(rec)
    }

    pub fn update(
        &mut self,
        module: &str,
        entity: &str,
        id: u32,
        mut data: Map<String, Value>,
    ) -> Result<StoredRecord, String> {
        let existing = self.get(id)?;
        if existing.module != module || existing.entity != entity {
            return Err("record belongs to another module".into());
        }
        data.remove("id");
        validate_record(module, entity, &data)?;
        let rec = StoredRecord {
            id,
            module: module.to_string(),
            entity: entity.to_string(),
            title: title_of(module, entity, &data),
            search_text: search_blob(module, entity, &data),
            data,
        };
        let payload = Self::encode(&rec)?;
        let vector = embed_text(&rec.search_text);
        self.engine
            .update_f32(COL_RECORDS, id, &vector, &payload)
            .map_err(|e| e.to_string())?;
        self.engine.flush().map_err(|e| e.to_string())?;
        Ok(rec)
    }

    pub fn delete(&mut self, module: &str, entity: &str, id: u32) -> Result<(), String> {
        let existing = self.get(id)?;
        if existing.module != module || existing.entity != entity {
            return Err("record belongs to another module".into());
        }
        self.engine
            .delete(COL_RECORDS, id)
            .map_err(|e| e.to_string())?;
        self.engine.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get(&mut self, id: u32) -> Result<StoredRecord, String> {
        let raw = self
            .engine
            .get_payload(COL_RECORDS, id)
            .map_err(|_| format!("record {id} not found"))?;
        Self::decode(&raw)
    }

    pub fn list(&mut self, module: &str, entity: &str) -> Result<Vec<StoredRecord>, String> {
        let ids = self
            .engine
            .list_record_ids(COL_RECORDS)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for id in ids {
            let rec = self.get(id)?;
            if rec.module == module && rec.entity == entity {
                out.push(rec);
            }
        }
        Ok(out)
    }

    pub fn list_module(&mut self, module: &str) -> Result<Vec<StoredRecord>, String> {
        let ids = self
            .engine
            .list_record_ids(COL_RECORDS)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for id in ids {
            let rec = self.get(id)?;
            if rec.module == module {
                out.push(rec);
            }
        }
        Ok(out)
    }

    pub fn all_records(&mut self) -> Result<Vec<StoredRecord>, String> {
        let ids = self
            .engine
            .list_record_ids(COL_RECORDS)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for id in ids {
            out.push(self.get(id)?);
        }
        Ok(out)
    }

    pub fn search(
        &mut self,
        query: &str,
        k: u32,
        module: Option<&str>,
        entity: Option<&str>,
        enabled: &[String],
    ) -> Result<SearchResponse, String> {
        let started = Instant::now();
        let vector = embed_text(query);
        let fetch = (k.saturating_mul(8)).clamp(k.max(1), 200);
        let hits = self
            .engine
            .search_f32(COL_RECORDS, fetch, &vector)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for hit in hits {
            let rec = match self.get(hit.rec_id) {
                Ok(r) => r,
                Err(_) => continue,
            };
            if !enabled.iter().any(|m| m == &rec.module) {
                continue;
            }
            if let Some(m) = module {
                if rec.module != m {
                    continue;
                }
            }
            if let Some(e) = entity {
                if rec.entity != e {
                    continue;
                }
            }
            out.push(SearchHit {
                id: rec.id,
                module: rec.module,
                entity: rec.entity,
                title: rec.title,
                score: hit.score,
                data: rec.data,
            });
        }
        out = filter_relevant(query, out, k);
        Ok(SearchResponse {
            query: query.to_string(),
            latency_us: started.elapsed().as_micros(),
            hits: out,
        })
    }

    pub fn similar_resolved_tickets(
        &mut self,
        ticket_id: u32,
        k: u32,
    ) -> Result<SearchResponse, String> {
        let ticket = self.get(ticket_id)?;
        if ticket.module != "itsm" || ticket.entity != "tickets" {
            return Err("not an ITSM ticket".into());
        }
        let started = Instant::now();
        let vector = embed_text(&ticket.search_text);
        let fetch = (k.saturating_mul(10)).clamp(8, 200);
        let hits = self
            .engine
            .search_f32(COL_RECORDS, fetch, &vector)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for hit in hits {
            if hit.rec_id == ticket_id {
                continue;
            }
            let rec = match self.get(hit.rec_id) {
                Ok(r) => r,
                Err(_) => continue,
            };
            if rec.module != "itsm" || rec.entity != "tickets" {
                continue;
            }
            let status = rec
                .data
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if status != "resolved" && status != "closed" {
                continue;
            }
            out.push(SearchHit {
                id: rec.id,
                module: rec.module,
                entity: rec.entity,
                title: rec.title,
                score: hit.score,
                data: rec.data,
            });
            if out.len() as u32 >= k {
                break;
            }
        }
        Ok(SearchResponse {
            query: ticket.title,
            latency_us: started.elapsed().as_micros(),
            hits: out,
        })
    }

    pub fn raw_db_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.engine.raw_bytes().map_err(|e| e.to_string())
    }

    pub fn stats_live(&self) -> u32 {
        self.engine.stats().live_records
    }
}

fn filter_relevant(query: &str, hits: Vec<SearchHit>, k: u32) -> Vec<SearchHit> {
    let tokens: Vec<String> = crate::embed::normalize_text(query)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 3)
        .map(|t| t.to_string())
        .collect();
    let mut kept = Vec::new();
    for (idx, hit) in hits.into_iter().enumerate() {
        let mut blob = hit.title.clone();
        for value in hit.data.values() {
            blob.push(' ');
            blob.push_str(&match value {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            });
        }
        let blob = crate::embed::normalize_text(&blob);
        let lexical = tokens.iter().any(|tok| blob.contains(tok));
        if idx == 0 || lexical || (tokens.is_empty() && hit.score >= 0.25) {
            kept.push(hit);
        }
        if kept.len() as u32 >= k {
            break;
        }
    }
    kept
}

pub fn field_str<'a>(data: &'a Map<String, Value>, key: &str) -> &'a str {
    data.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn field_f64(data: &Map<String, Value>, key: &str) -> f64 {
    match data.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.replace(',', ".").parse().unwrap_or(0.0),
        _ => 0.0,
    }
}
