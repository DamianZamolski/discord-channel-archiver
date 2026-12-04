//! The record store: `archived.json`, one Archive record per archived channel.
//! Every write replaces the whole file atomically, so a run killed at any
//! point leaves it readable.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::planner::{ArchiveRecord, Records};

/// One record as it is written to the file: ids as strings, as Discord writes them.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    origin_category_id: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    archived_at: OffsetDateTime,
}

/// `Ok(None)` when the file does not exist.
pub fn load(path: &Path) -> Result<Option<Records>, String> {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn parse(text: &str) -> Result<Records, String> {
    let stored: BTreeMap<u64, Stored> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    stored
        .into_iter()
        .map(|(id, s)| {
            let origin_category_id = s
                .origin_category_id
                .map(|c| c.parse().map_err(|_| format!("channel {id}: bad origin_category_id {c:?}")))
                .transpose()?;
            Ok((id, ArchiveRecord { origin_category_id, archived_at: s.archived_at }))
        })
        .collect()
}

pub fn render(records: &Records) -> String {
    let stored: BTreeMap<u64, Stored> = records
        .iter()
        .map(|(&id, r)| {
            let origin_category_id = r.origin_category_id.map(|c| c.to_string());
            (id, Stored { origin_category_id, archived_at: r.archived_at })
        })
        .collect();
    serde_json::to_string_pretty(&stored).expect("records always serialize") + "\n"
}

/// Writes `archived.json.tmp`, syncs it, renames it over `path` and syncs the directory.
pub fn save(path: &Path, records: &Records) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(render(records).as_bytes())?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    File::open(path.parent().unwrap_or(Path::new(".")))?.sync_all()
}
