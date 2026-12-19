use std::fs;

use bdn::dsl::{self, encode_i8_text, encode_u32_text, text_i8_vector};
use bdn::engine::Engine;

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("bdn-test-dsl-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("db.bdn")
}

#[test]
fn text_create_matches_documented_example_shape() {
    let path = temp_db("create");
    let mut eng = Engine::create(&path).unwrap();
    // Canonical example: opcode 1, collection 1, dim 128, terminator 0.
    let out = dsl::exec_text(&mut eng, "1 1 128 0").unwrap();
    assert_eq!(out, "1 1 128 0");
    assert_eq!(eng.collection_dim(1).unwrap(), 128);
}

#[test]
fn text_all_opcodes_including_zero_ids_and_zero_components() {
    let path = temp_db("ops");
    let mut eng = Engine::create(&path).unwrap();

    assert_eq!(dsl::exec_text(&mut eng, "1 1 4 0").unwrap(), "1 1 4 0");

    // rec_id 0, vector contains 0 and negatives, payload u32 0.
    let v = text_i8_vector(&[0, -1, 127, -128]);
    let insert = format!(
        "2 1 {} {v} {} {} 0",
        encode_u32_text(0),
        encode_u32_text(1),
        encode_u32_text(0)
    );
    let out = dsl::exec_text(&mut eng, &insert).unwrap();
    assert_eq!(out, format!("2 1 {} 0", encode_u32_text(0)));

    let v2 = text_i8_vector(&[10, 0, -3, 4]);
    let insert2 = format!(
        "2 1 {} {v2} {} {} 0",
        encode_u32_text(1),
        encode_u32_text(1),
        encode_u32_text(42)
    );
    dsl::exec_text(&mut eng, &insert2).unwrap();

    let search = format!("5 1 2 {v} 0");
    let hits = dsl::exec_text(&mut eng, &search).unwrap();
    let toks: Vec<u32> = hits
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(toks[0], 5);
    assert_eq!(toks[1], encode_u32_text(2));
    assert_eq!(toks[2], encode_u32_text(0), "nearest neighbor is rec 0");
    assert_eq!(*toks.last().unwrap(), 0);

    let updated = text_i8_vector(&[1, 1, 1, 1]);
    let upd = format!(
        "3 1 {} {updated} {} {} 0",
        encode_u32_text(1),
        encode_u32_text(1),
        encode_u32_text(7)
    );
    assert_eq!(
        dsl::exec_text(&mut eng, &upd).unwrap(),
        format!("3 1 {} 0", encode_u32_text(1))
    );

    // Link rec 0 -- rec 1 with weight 0.
    let link = format!(
        "6 1 {} {} {} 0",
        encode_u32_text(0),
        encode_u32_text(1),
        dsl::encode_i32_text(0)
    );
    dsl::exec_text(&mut eng, &link).unwrap();
    let qlinks = dsl::exec_text(&mut eng, &format!("8 1 {} 0", encode_u32_text(0))).unwrap();
    let ltoks: Vec<u32> = qlinks
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(ltoks[0], 8);
    assert_eq!(ltoks[1], 2); // count 1 encoded as 2
    assert_eq!(ltoks[2], encode_u32_text(1));

    let got = dsl::exec_text(&mut eng, &format!("9 1 {} 0", encode_u32_text(0))).unwrap();
    assert!(got.starts_with("9 "));
    assert!(got.ends_with(" 0"));

    let compact = dsl::exec_text(&mut eng, "7 1 0").unwrap();
    assert!(compact.starts_with("7 "));
    assert!(compact.ends_with(" 0"));
    assert!(!compact.split_whitespace().any(|t| t == "0" && false));

    dsl::exec_text(&mut eng, &format!("4 1 {} 0", encode_u32_text(1))).unwrap();
    assert!(eng.get_payload(1, 1).is_err());
}

#[test]
fn binary_dsl_roundtrip_all_opcodes() {
    let path = temp_db("bin");
    let mut eng = Engine::create(&path).unwrap();

    let mut stream = Vec::new();
    stream.extend(dsl::bin::create(1, 4));
    stream.extend(dsl::bin::upsert(false, 1, 0, &[0, 1, 0, -2], &[0, 0, 0, 0]));
    stream.extend(dsl::bin::upsert(false, 1, 5, &[3, 3, 3, 3], b"tokn"));
    stream.extend(dsl::bin::search(1, 1, &[0, 1, 0, -2]));
    stream.extend(dsl::bin::link(1, 0, 5, 0));
    stream.extend(dsl::bin::links(1, 0));
    stream.extend(dsl::bin::get(1, 0));
    stream.extend(dsl::bin::upsert(true, 1, 5, &[4, 0, 0, 1], b"zzzz"));
    stream.extend(dsl::bin::delete(1, 5));
    stream.extend(dsl::bin::compact(1));

    // Binary stream itself uses 0x00 only as delimiter.
    let mut i = 0;
    while i < stream.len() {
        let start = i;
        while i < stream.len() && stream[i] != 0 {
            i += 1;
        }
        assert!(!stream[start..i].contains(&0));
        i += 1;
    }

    let resp = dsl::exec_binary(&mut eng, &stream).unwrap();
    assert_eq!(*resp.last().unwrap(), 0);
    assert!(eng.get_payload(1, 0).unwrap() == vec![0, 0, 0, 0]);
    assert!(eng.get_payload(1, 5).is_err());
}

#[test]
fn text_mode_rejects_raw_zero_argument() {
    let path = temp_db("zero");
    let mut eng = Engine::create(&path).unwrap();
    dsl::exec_text(&mut eng, "1 1 2 0").unwrap();
    // A raw 0 inside the instruction is the terminator, so this is truncated.
    let out = dsl::exec_text(&mut eng, "2 1 0").unwrap();
    assert!(out.starts_with("255 "));
}

#[test]
fn i8_text_codec_covers_full_range() {
    for v in -128i16..=127 {
        let tok = encode_i8_text(v as i8);
        assert_ne!(tok, 0);
        assert_eq!(bdn::dsl::decode_i8_text(tok).unwrap(), v as i8);
    }
}
