//! `config.toml`: which server the archiver tidies, how, and who gets the report.

use std::time::Duration;

use serde::Deserialize;

use crate::planner;

const DEFAULT_RUN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Leaves room for the report's own 30 s before systemd's `TimeoutStartSec=15min`.
const MAX_RUN_TIMEOUT: Duration = Duration::from_secs(14 * 60);

pub struct Config {
    pub server_id: u64,
    pub planner: planner::Config,
    pub run_timeout: Duration,
    /// No report when `None`.
    pub report_user_id: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    server_id: u64,
    inactivity_period: String,
    archive_category_ids: Vec<u64>,
    #[serde(default)]
    excluded_channel_ids: Vec<u64>,
    #[serde(default)]
    excluded_category_ids: Vec<u64>,
    run_timeout: Option<String>,
    report_user_id: Option<u64>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        let duration =
            |key: &str, value: &str| humantime::parse_duration(value).map_err(|e| format!("{key}: {e}"));
        let run_timeout = match &file.run_timeout {
            Some(value) => duration("run_timeout", value)?,
            None => DEFAULT_RUN_TIMEOUT,
        };
        if run_timeout > MAX_RUN_TIMEOUT {
            let got = humantime::format_duration(run_timeout);
            return Err(format!("run_timeout: at most 14m, got {got}"));
        }
        if file.archive_category_ids.is_empty() {
            return Err("archive_category_ids: list at least one archive category".into());
        }
        let any_zero = [file.server_id]
            .iter()
            .chain(&file.archive_category_ids)
            .chain(&file.excluded_channel_ids)
            .chain(&file.excluded_category_ids)
            .chain(&file.report_user_id)
            .any(|&id| id == 0);
        if any_zero {
            return Err("ids must not be 0".into());
        }
        Ok(Config {
            server_id: file.server_id,
            planner: planner::Config {
                inactivity_period: duration("inactivity_period", &file.inactivity_period)?,
                archive_category_ids: file.archive_category_ids,
                excluded_channel_ids: file.excluded_channel_ids,
                excluded_category_ids: file.excluded_category_ids,
            },
            run_timeout,
            report_user_id: file.report_user_id,
        })
    }
}
