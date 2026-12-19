use std::fs;

use bdn::engine::Engine;

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bdn-test-persist-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("db.bdn")
}

#[test]
fn mmap_reload_preserves_vectors_payloads_and_links() {
    let path = temp_db("reload");
    {
        let mut eng = Engine::create(&path).unwrap();
        eng.create_collection(3, 4).unwrap();
        eng.insert_i8(3, 0, &[10, 0, -4, 2], b"alpha").unwrap();
        eng.insert_i8(3, 9, &[9, 1, -4, 2], b"beta!").unwrap();
        eng.insert_i8(3, 2, &[-8, 7, 1, 0], b"gamma").unwrap();
        eng.link(3, 0, 9, 5).unwrap();
        eng.flush().unwrap();
    }

    let mut eng = Engine::open(&path).unwrap();
    assert_eq!(eng.collection_dim(3).unwrap(), 4);
    assert_eq!(eng.get_payload(3, 0).unwrap(), b"alpha");
    assert_eq!(eng.get_payload(3, 9).unwrap(), b"beta!");
    let hits = eng.search_i8(3, 2, &[10, 0, -4, 2]).unwrap();
    assert_eq!(hits[0].rec_id, 0);
    let links = eng.links(3, 0).unwrap();
    assert!(links.iter().any(|&(id, w)| id == 9 && w == 5));
}

#[test]
fn updates_and_deletes_survive_reopen() {
    let path = temp_db("mut");
    {
        let mut eng = Engine::create(&path).unwrap();
        eng.create_collection(1, 2).unwrap();
        eng.insert_i8(1, 1, &[1, 0], b"one").unwrap();
        eng.insert_i8(1, 2, &[0, 1], b"two").unwrap();
        eng.update_i8(1, 1, &[5, 5], b"uno").unwrap();
        eng.delete(1, 2).unwrap();
        eng.flush().unwrap();
    }
    let mut eng = Engine::open(&path).unwrap();
    assert_eq!(eng.get_payload(1, 1).unwrap(), b"uno");
    assert!(eng.get_payload(1, 2).is_err());
    let hits = eng.search_i8(1, 5, &[5, 5]).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].rec_id, 1);
}
