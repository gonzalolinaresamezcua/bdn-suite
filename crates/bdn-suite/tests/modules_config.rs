use bdn_suite::config::Config;
use tempfile::tempdir;

#[test]
fn module_toggle_persists_to_toml() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bdn-suite.toml");
    let mut cfg = Config::default();
    cfg.data_dir = dir.path().join("data").display().to_string();
    cfg.save(&path).unwrap();

    let mut loaded = Config::load(&path).unwrap();
    assert!(loaded.module_enabled("crm"));
    loaded.set_module("crm", false).unwrap();
    loaded.language = "en".into();
    loaded.company_name = "Acme Demo".into();
    loaded.save(&path).unwrap();

    let again = Config::load(&path).unwrap();
    assert!(!again.module_enabled("crm"));
    assert!(again.module_enabled("erp"));
    assert_eq!(again.language, "en");
    assert_eq!(again.company_name, "Acme Demo");

    let raw = std::fs::read_to_string(&path).unwrap();
    assert!(raw.contains("enabled_modules"));
    assert!(!raw.contains("\"crm\"") || raw.contains("erp"));
}

#[test]
fn unknown_modules_are_rejected() {
    let mut cfg = Config::default();
    assert!(cfg.set_module("nope", true).is_err());
}
