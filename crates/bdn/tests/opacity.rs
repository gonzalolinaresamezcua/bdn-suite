use std::fs;

use bdn::engine::Engine;

const MARKER: &[u8] = b"HUMAN_READABLE_SECRET_MARKER_BDN_PAYLOAD_XYZ";

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bdn-test-opacity-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("db.bdn")
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn plaintext_payload_never_appears_on_disk() {
    let path = temp_db("plain");
    let mut eng = Engine::create(&path).unwrap();
    eng.create_collection(1, 8).unwrap();
    eng.insert_f32(1, 7, &[0.1, -0.2, 0.3, 0.0, 0.5, -0.4, 0.2, 0.1], MARKER)
        .unwrap();
    eng.flush().unwrap();
    drop(eng);

    let raw = fs::read(&path).unwrap();
    assert!(
        !contains(&raw, MARKER),
        "plaintext marker leaked into the database file"
    );
    assert!(
        !contains(&raw, b"HUMAN_READABLE"),
        "human-readable fragment leaked into the database file"
    );
    assert!(
        !contains(&raw, b"collection"),
        "schema words must not appear on disk"
    );

    let mut eng = Engine::open(&path).unwrap();
    let got = eng.get_payload(1, 7).unwrap();
    assert_eq!(got, MARKER);
}

#[test]
fn key_is_engine_managed_and_required() {
    let path = temp_db("key");
    {
        let mut eng = Engine::create(&path).unwrap();
        eng.create_collection(1, 2).unwrap();
        eng.insert_i8(1, 1, &[1, 2], MARKER).unwrap();
        eng.flush().unwrap();
    }
    let key_path = {
        let mut p = path.as_os_str().to_os_string();
        p.push(".key");
        std::path::PathBuf::from(p)
    };
    assert!(key_path.exists());
    let key = fs::read(&key_path).unwrap();
    assert_eq!(key.len(), 32);
    assert!(!contains(&fs::read(&path).unwrap(), &key));
}
