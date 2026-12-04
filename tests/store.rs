use std::fs;

use discord_channel_archiver::planner::{ArchiveRecord, Records};
use discord_channel_archiver::store;
use time::macros::datetime;

/// The format from "How the archiver remembers archived channels".
const FILE: &str = r#"{
  "123456789012345678": {
    "origin_category_id": "234567890123456789",
    "archived_at": "2026-12-03T10:00:00Z"
  },
  "123456789012345679": {
    "origin_category_id": null,
    "archived_at": "2026-12-03T10:00:00Z"
  }
}
"#;

fn records() -> Records {
    let archived_at = datetime!(2026-12-03 10:00 UTC);
    Records::from([
        (123456789012345678, ArchiveRecord { origin_category_id: Some(234567890123456789), archived_at }),
        (123456789012345679, ArchiveRecord { origin_category_id: None, archived_at }),
    ])
}

#[test]
fn records_are_written_in_the_agreed_format() {
    assert_eq!(store::render(&records()), FILE);
    assert_eq!(store::render(&Records::new()), "{}\n");
}

#[test]
fn saved_records_load_back() {
    let dir = std::env::temp_dir().join(format!("archiver-store-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("archived.json");

    assert_eq!(store::load(&path).unwrap(), None);
    store::save(&path, &records()).unwrap();
    assert_eq!(store::load(&path).unwrap(), Some(records()));
    assert!(!dir.join("archived.json.tmp").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_corrupt_store_is_an_error() {
    assert!(store::parse("{").is_err());
    assert!(store::parse(r#"{"1": {"origin_category_id": null}}"#).is_err());
    assert!(store::parse(r#"{"x": {"origin_category_id": null, "archived_at": "2026-12-03T10:00:00Z"}}"#).is_err());
    let unknown_field = r#"{"1": {"origin_category_id": null, "archived_at": "2026-12-03T10:00:00Z", "name": "a"}}"#;
    assert!(store::parse(unknown_field).is_err());
}
