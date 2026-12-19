use std::collections::BTreeSet;

use bdn_suite::web::{i18n_en_raw, i18n_es_raw};
use serde_json::Value;

fn keys(raw: &str) -> BTreeSet<String> {
    let v: Value = serde_json::from_str(raw).expect("i18n json");
    v.as_object()
        .expect("object")
        .keys()
        .cloned()
        .collect()
}

#[test]
fn spanish_and_english_dictionaries_match() {
    let es = keys(i18n_es_raw());
    let en = keys(i18n_en_raw());
    assert_eq!(es, en, "i18n key sets differ");
    assert!(es.len() > 80);
    for required in [
        "app.name",
        "login.title",
        "search.placeholder",
        "module.crm",
        "module.erp",
        "module.cpm",
        "module.hcm",
        "module.bi",
        "module.pm",
        "module.scm",
        "module.itsm",
        "settings.modules",
        "kpi.revenue",
        "action.seed",
        "search.module_placeholder",
        "chart.pipeline",
    ] {
        assert!(es.contains(required), "missing {required}");
    }
    let es_v: Value = serde_json::from_str(i18n_es_raw()).unwrap();
    let en_v: Value = serde_json::from_str(i18n_en_raw()).unwrap();
    for key in &es {
        let a = es_v[key].as_str().unwrap_or("");
        let b = en_v[key].as_str().unwrap_or("");
        assert!(!a.is_empty(), "empty es {key}");
        assert!(!b.is_empty(), "empty en {key}");
    }
}
