use std::time::Duration;

use discord_channel_archiver::config::Config;

const TEMPLATE: &str = include_str!("../config.example.toml");

/// The template with every placeholder `0` replaced, as a user fills it in.
fn filled_in() -> String {
    TEMPLATE
        .replace("server_id = 0", "server_id = 1")
        .replace("archive_category_ids = [0]", "archive_category_ids = [2]")
        .replace("report_user_id = 0", "report_user_id = 3")
}

#[test]
fn the_template_is_rejected_until_filled_in() {
    assert_eq!(Config::parse(TEMPLATE).err().unwrap(), "ids must not be 0");
}

#[test]
fn the_filled_in_template_parses_with_defaults() {
    let config = Config::parse(&filled_in()).unwrap();

    assert_eq!(config.server_id, 1);
    assert_eq!(config.planner.inactivity_period, Duration::from_secs(365 * 24 * 60 * 60));
    assert_eq!(config.planner.archive_category_ids, [2]);
    assert!(config.planner.excluded_channel_ids.is_empty());
    assert!(config.planner.excluded_category_ids.is_empty());
    assert_eq!(config.run_timeout, Duration::from_secs(10 * 60));
    assert_eq!(config.report_user_id, Some(3));
}

#[test]
fn run_timeout_above_14_minutes_is_rejected() {
    let text = format!("{}\nrun_timeout = \"15m\"\n", filled_in());

    assert!(Config::parse(&text).err().unwrap().contains("run_timeout"));
}

#[test]
fn unknown_keys_are_rejected() {
    let text = format!("{}\nreport_channel_id = 1\n", filled_in());

    assert!(Config::parse(&text).err().unwrap().contains("report_channel_id"));
}
