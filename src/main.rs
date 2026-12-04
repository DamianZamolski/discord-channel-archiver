use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use discord_channel_archiver::config::Config;
use discord_channel_archiver::discord::{Abort, Discord, describe};
use discord_channel_archiver::run::{self, Outcome};

/// The 7-character commit SHA the workflow builds; `dev` for local builds and tests.
const VERSION: &str = match option_env!("ARCHIVER_VERSION") {
    Some(version) => version,
    None => "dev",
};
const REPORT_TIMEOUT: Duration = Duration::from_secs(30);

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let mut dry_run = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--version" => {
                println!("discord-channel-archiver {VERSION}");
                return ExitCode::SUCCESS;
            }
            "--dry-run" => dry_run = true,
            _ => {
                println!("<3>unknown argument {arg:?}; usage: discord-channel-archiver [--dry-run | --version]");
                return ExitCode::FAILURE;
            }
        }
    }
    let started = Instant::now();
    let mode = if dry_run { " (dry run: no moves, no records, no report)" } else { "" };
    println!("discord-channel-archiver {VERSION} starting{mode}");
    // Token or config errors: nothing can be reported.
    let (config, token, store_path) = match setup() {
        Ok(setup) => setup,
        Err(e) => {
            println!("<3>aborted: {e}");
            return ExitCode::FAILURE;
        }
    };
    let discord = Discord::new(&token, config.server_id);
    let mut out = Outcome::default();
    let task = run::run(&discord, &config, &store_path, dry_run, &mut out);
    let abort = match tokio::time::timeout(config.run_timeout, task).await {
        Ok(Ok(())) => None,
        Ok(Err(abort)) => Some(abort),
        Err(_) => {
            let timeout = humantime::format_duration(config.run_timeout);
            Some(Abort::new(format!("the run timed out after {timeout}")))
        }
    };
    let reportable = abort.as_ref().is_none_or(|a| a.reportable);
    if let Some(abort) = abort {
        out.error(format!("aborted: {}", abort.cause));
    }
    let summary = format!("{} in {:.1}s", out.summary(), started.elapsed().as_secs_f64());
    out.info(summary);
    if let Some(user) = config.report_user_id
        && !dry_run
        && reportable
        && out.wants_report()
    {
        // A copy of the records outside the VM, read now so it includes this run's moves.
        let records = match fs::read(&store_path) {
            Ok(records) => Some(records),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                out.error(format!("cannot attach {} to the report: {e}", store_path.display()));
                None
            }
        };
        let report = out.report(VERSION);
        match tokio::time::timeout(REPORT_TIMEOUT, discord.send_report(user, &report, records)).await {
            Ok(Ok(())) => out.info("report sent"),
            Ok(Err(e)) => out.error(format!("sending the report failed: {}", describe(&e))),
            Err(_) => out.error("sending the report timed out after 30s"),
        }
    }
    if out.failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn setup() -> Result<(Config, String, PathBuf), String> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))
        .ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
    let path = config_home.join("discord-channel-archiver/config.toml");
    let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let config = Config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let token = std::env::var("DISCORD_TOKEN")
        .ok()
        .filter(|token| !token.trim().is_empty())
        .ok_or("DISCORD_TOKEN is not set")?;
    let store_path = run::store_path().ok_or("neither XDG_STATE_HOME nor HOME is set")?;
    Ok((config, token, store_path))
}
