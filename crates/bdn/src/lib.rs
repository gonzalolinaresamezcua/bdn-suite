//! BDN (Base de Datos numérica): mmap vector store with COBS `0x00` framing,
//! int8 search, encrypted payloads, and a numeric opcode DSL.

pub mod cobs;
pub mod crypto;
pub mod dsl;
pub mod engine;
pub mod error;
pub mod quant;
pub mod record;
pub mod search;
pub mod storage;

pub use engine::{Engine, Stats};
pub use error::{Error, Result};
pub use search::Hit;
