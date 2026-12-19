pub mod api;
pub mod bi;
pub mod catalog;
pub mod config;
pub mod embed;
pub mod seed;
pub mod store;
pub mod web;

use std::path::{Path, PathBuf};

use api::{router, AppState};
use config::Config;
use seed::seed_demo;
use store::Store;

pub fn boot(config_path: &Path, seed: bool) -> Result<(AppState, Config), String> {
    let mut cfg = Config::load(config_path)?;
    cfg.normalize();
    std::fs::create_dir_all(cfg.data_path()).map_err(|e| format!("data dir: {e}"))?;
    let mut store = Store::open(cfg.db_path())?;
    if seed {
        seed_demo(&mut store, false)?;
    }
    let state = AppState::new(config_path.to_path_buf(), cfg.clone(), store);
    Ok((state, cfg))
}

pub fn app(state: AppState) -> axum::Router {
    router(state)
}

pub fn default_config_path() -> PathBuf {
    PathBuf::from("bdn-suite.toml")
}
