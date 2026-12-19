use std::fs;

use bdn::engine::{verify_db_file, Engine};

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bdn-test-compact-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("db.bdn")
}

#[test]
fn compact_drops_stale_frames_and_keeps_live_data() {
    let path = temp_db("live");
    let mut eng = Engine::create(&path).unwrap();
    eng.create_collection(1, 4).unwrap();
    for i in 0..20u32 {
        eng.insert_i8(1, i, &[i as i8, 1, 0, -1], format!("p{i}").as_bytes())
            .unwrap();
    }
    for i in 0..20u32 {
        eng.update_i8(1, i, &[i as i8, 2, 0, -1], format!("q{i}").as_bytes())
            .unwrap();
    }
    for i in 0..10u32 {
        eng.delete(1, i).unwrap();
    }
    eng.link(1, 10, 11, 3).unwrap();
    eng.flush().unwrap();
    let before = fs::metadata(&path).unwrap().len();
    let frames_before = verify_db_file(&path).unwrap();

    let stats = eng.compact().unwrap();
    let after = fs::metadata(&path).unwrap().len();
    let frames_after = verify_db_file(&path).unwrap();

    assert!(after < before, "compaction should shrink the log");
    assert!(frames_after < frames_before);
    assert_eq!(stats.live_records, 10);
    assert_eq!(eng.get_payload(1, 10).unwrap(), b"q10");
    assert!(eng.get_payload(1, 0).is_err());
    let hits = eng.search_i8(1, 1, &[10, 2, 0, -1]).unwrap();
    assert_eq!(hits[0].rec_id, 10);
    let links = eng.links(1, 10).unwrap();
    assert!(links.iter().any(|&(id, w)| id == 11 && w == 3));

    drop(eng);
    let mut eng = Engine::open(&path).unwrap();
    assert_eq!(eng.get_payload(1, 19).unwrap(), b"q19");
    assert_eq!(eng.stats().live_records, 10);
}

#[test]
fn search_matches_naive_cosine_order() {
    let path = temp_db("rank");
    let mut eng = Engine::create(&path).unwrap();
    eng.create_collection(1, 8).unwrap();
    let rows: Vec<Vec<f32>> = (0..30)
        .map(|i| {
            (0..8)
                .map(|d| ((i * 13 + d * 7) % 17) as f32 / 17.0 - 0.4)
                .collect()
        })
        .collect();
    for (i, v) in rows.iter().enumerate() {
        eng.insert_f32(1, i as u32, v, &(i as u32).to_le_bytes())
            .unwrap();
    }
    let query = &rows[4];
    let hits = eng.search_f32(1, 5, query).unwrap();
    assert_eq!(hits[0].rec_id, 4);
    assert!(hits[0].score > 0.99);
}
