//! The checked-in files: `catalog/types.bin` is what the code writes; both languages name the same ids and cover the
//! words of `catalog/commands.json`.
//!
//! Pattern: Golden file test (`FS_BLESS=1` renews the file) + Coverage test.

use std::collections::BTreeSet;

use fs_module_board_service::{BoardType, read_type_catalog, type_catalog_bytes};
use fs_types::DescribesType as _;

#[test]
fn the_type_catalog_is_what_the_code_writes() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog/types.bin");
    let bytes = type_catalog_bytes();
    if std::env::var_os("FS_BLESS").is_some() {
        std::fs::write(file, &bytes).unwrap();
    }
    assert_eq!(std::fs::read(file).unwrap(), bytes);
    assert_eq!(read_type_catalog(&bytes).unwrap().len(), 1);
}

fn ids(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(" = ").map(|(id, _)| id.to_owned()))
        .collect()
}

#[test]
fn the_texts_cover_the_labels_in_both_languages() {
    let en = ids(include_str!("../../../texts/en.mf2"));
    assert_eq!(en, ids(include_str!("../../../texts/de.mf2")));
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../catalog/commands.json")).unwrap();
    let mut wanted = BTreeSet::new();
    for c in v["commands"].as_array().unwrap() {
        wanted.extend(c["label"].as_str().map(str::to_owned));
        wanted.extend(c["question"].as_str().map(str::to_owned));
        for p in c["params"].as_array().unwrap() {
            for key in ["group", "hint", "label"] {
                wanted.extend(p[key].as_str().map(str::to_owned));
            }
        }
    }
    let d = BoardType::describe();
    wanted.insert(d.label.clone());
    wanted.extend(d.fields.into_iter().map(|f| f.label));
    assert_eq!(wanted, en);
}
