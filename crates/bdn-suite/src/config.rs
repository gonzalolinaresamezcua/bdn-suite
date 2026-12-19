use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::ALL_MODULES;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_bind")]
    pub bind_host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_data_dir")]
    pub data_dir: String,
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default = "default_company")]
    pub company_name: String,
    #[serde(default = "default_modules")]
    pub enabled_modules: Vec<String>,
    #[serde(default = "default_token")]
    pub auth_token: String,
    #[serde(default = "default_admin")]
    pub admin_user: String,
}

fn default_bind() -> String {
    "127.0.0.1".into()
}
fn default_port() -> u16 {
    8090
}
fn default_data_dir() -> String {
    "./data".into()
}
fn default_lang() -> String {
    "es".into()
}
fn default_company() -> String {
    "BDN Suite".into()
}
fn default_modules() -> Vec<String> {
    ALL_MODULES.iter().map(|s| s.to_string()).collect()
}
fn default_token() -> String {
    "bdn-suite-dev-token".into()
}
fn default_admin() -> String {
    "admin".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bind_host: default_bind(),
            port: default_port(),
            data_dir: default_data_dir(),
            language: default_lang(),
            company_name: default_company(),
            enabled_modules: default_modules(),
            auth_token: default_token(),
            admin_user: default_admin(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            let cfg = Config::default();
            cfg.save(path)?;
            return Ok(cfg);
        }
        let raw = fs::read_to_string(path).map_err(|e| format!("read config: {e}"))?;
        let mut cfg: Config = toml::from_str(&raw).map_err(|e| format!("parse config: {e}"))?;
        cfg.normalize();
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("create config dir: {e}"))?;
            }
        }
        let raw = toml::to_string_pretty(self).map_err(|e| format!("serialize config: {e}"))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, raw).map_err(|e| format!("write config: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("replace config: {e}"))?;
        Ok(())
    }

    pub fn normalize(&mut self) {
        if self.language != "en" {
            self.language = "es".into();
        }
        self.enabled_modules.retain(|m| ALL_MODULES.contains(&m.as_str()));
        self.enabled_modules.sort();
        self.enabled_modules.dedup();
        if self.port == 0 {
            self.port = 8090;
        }
        if self.bind_host.trim().is_empty() {
            self.bind_host = default_bind();
        }
        if self.admin_user.trim().is_empty() {
            self.admin_user = default_admin();
        }
        if self.auth_token.trim().is_empty() {
            self.auth_token = default_token();
        }
        if self.company_name.trim().is_empty() {
            self.company_name = default_company();
        }
        if self.data_dir.trim().is_empty() {
            self.data_dir = default_data_dir();
        }
    }

    pub fn module_enabled(&self, module: &str) -> bool {
        self.enabled_modules.iter().any(|m| m == module)
    }

    pub fn set_module(&mut self, module: &str, enabled: bool) -> Result<(), String> {
        if !ALL_MODULES.contains(&module) {
            return Err(format!("unknown module: {module}"));
        }
        if enabled {
            if !self.module_enabled(module) {
                self.enabled_modules.push(module.to_string());
            }
        } else {
            self.enabled_modules.retain(|m| m != module);
        }
        self.normalize();
        Ok(())
    }

    pub fn data_path(&self) -> PathBuf {
        PathBuf::from(&self.data_dir)
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_path().join("suite.bdn")
    }
}
