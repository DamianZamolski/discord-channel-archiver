use std::time::Duration;

use discord_channel_archiver::config::Config;

const EXAMPLE: &str = include_str!("../config.example.toml");

#[test]
fn the_example_config_parses_with_defaults() {
    let config = Config::parse(EXAMPLE).unwrap();

    assert_eq!(config.server_id, 123456789012345678);
    assert_eq!(config.planner.inactivity_period, Duration::from_secs(365 * 24 * 60 * 60));
    assert_eq!(config.planner.archive_category_ids, [234567890123456789, 345678901234567890]);
    assert_eq!(config.run_timeout, Duration::from_secs(10 * 60));
    assert_eq!(config.report_user_id, None);
}

#[test]
fn run_timeout_above_14_minutes_is_rejected() {
    let text = format!("{EXAMPLE}\nrun_timeout = \"15m\"\n");

    assert!(Config::parse(&text).err().unwrap().contains("run_timeout"));
}

#[test]
fn unknown_keys_are_rejected() {
    let text = format!("{EXAMPLE}\nreport_channel_id = 1\n");

    assert!(Config::parse(&text).err().unwrap().contains("report_channel_id"));
}
