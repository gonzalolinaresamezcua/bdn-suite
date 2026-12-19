use std::fs;

use bdn_suite::store::Store;
use serde_json::json;
use tempfile::tempdir;

fn marker_map(marker: &str) -> serde_json::Map<String, serde_json::Value> {
    json!({
        "name": marker,
        "company": "Opacity Labs",
        "email": "secret@example.test",
        "status": "active",
        "notes": marker
    })
    .as_object()
    .cloned()
    .unwrap()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn bdn_payloads_stay_opaque_on_disk() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("suite.bdn");
    let marker = "HUMAN_READABLE_SECRET_MARKER_BDN_SUITE_XYZ";
    {
        let mut store = Store::open(&path).unwrap();
        store
            .create("crm", "customers", marker_map(marker))
            .unwrap();
    }
    let raw = fs::read(&path).unwrap();
    assert!(
        !contains(&raw, marker.as_bytes()),
        "plaintext marker leaked into suite.bdn"
    );
    assert!(!contains(&raw, b"Opacity Labs"));
    assert!(!contains(&raw, b"customers"));
    let key = dir.path().join("suite.bdn.key");
    assert!(key.exists());
    assert_eq!(fs::read(&key).unwrap().len(), 32);

    let mut store = Store::open(&path).unwrap();
    let list = store.list("crm", "customers").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].data["name"], marker);
}

#[test]
fn records_survive_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("suite.bdn");
    let id;
    {
        let mut store = Store::open(&path).unwrap();
        let rec = store
            .create(
                "erp",
                "invoices",
                json!({
                    "number": "F-PERSIST-1",
                    "client": "Restart SL",
                    "subtotal": 100.0,
                    "vat": 21.0,
                    "total": 121.0,
                    "status": "paid"
                })
                .as_object()
                .cloned()
                .unwrap(),
            )
            .unwrap();
        id = rec.id;
    }
    let mut store = Store::open(&path).unwrap();
    let rec = store.get(id).unwrap();
    assert_eq!(rec.data["number"], "F-PERSIST-1");
    let hits = store
        .search(
            "Restart SL factura",
            5,
            Some("erp"),
            Some("invoices"),
            &["erp".into()],
        )
        .unwrap();
    assert!(hits.hits.iter().any(|h| h.id == id));
}
