use std::fs;

use bdn::engine::{verify_db_file, Engine};
use bdn::storage::verify_framing;

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bdn-test-cobs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("db.bdn")
}

#[test]
fn on_disk_records_have_no_stray_zeros_and_are_delimited() {
    let path = temp_db("framing");
    let mut eng = Engine::create(&path).unwrap();
    eng.create_collection(1, 4).unwrap();
    // Vectors and payloads deliberately contain 0x00 bytes.
    eng.insert_i8(1, 0, &[0, 1, 0, -1], &[0, 0, 0, 0]).unwrap();
    eng.insert_i8(1, 1, &[0, 0, 0, 0], b"abc\0def").unwrap();
    eng.update_i8(1, 0, &[2, 0, 3, 0], &[9, 0, 8, 0]).unwrap();
    eng.link(1, 0, 1, 0).unwrap();
    eng.flush().unwrap();

    let raw = fs::read(&path).unwrap();
    assert!(!raw.is_empty());
    assert_eq!(*raw.last().unwrap(), 0, "file must end with delimiter 0x00");

    let frames = verify_framing(&raw).expect("strict COBS framing");
    assert!(frames >= 5);

    // Walk frames manually: interior bytes never 0, separators always 0.
    let mut i = 0usize;
    let mut seen = 0usize;
    while i < raw.len() {
        let start = i;
        while i < raw.len() && raw[i] != 0 {
            i += 1;
        }
        assert!(i > start, "empty frame");
        assert!(
            !raw[start..i].contains(&0),
            "stray 0x00 inside encoded frame"
        );
        assert_eq!(raw[i], 0, "frame must be followed by 0x00");
        seen += 1;
        i += 1;
    }
    assert_eq!(seen, frames);
    assert_eq!(verify_db_file(&path).unwrap(), frames);
}

#[test]
fn consecutive_delimiters_are_rejected() {
    assert!(verify_framing(&[1, 2, 0, 0]).is_err());
    assert!(verify_framing(&[1, 2, 3]).is_err());
}
