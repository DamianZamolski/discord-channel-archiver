//! One run: lock, read, plan, move, and keep the records in step with the moves.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use crate::config::Config;
use crate::discord::{self, Abort, Discord, Snapshot};
use crate::planner::{self, MoveKind, Records};
use crate::store;

/// Discord's limit on a message's length, in characters.
const MESSAGE_LIMIT: usize = 2000;

/// What a run did, as it happened: printed to stdout (journald) and kept for the report.
#[derive(Default)]
pub struct Outcome {
    /// The lines the report lists: moves, warnings and errors.
    pub notable: Vec<String>,
    /// Exit `1`.
    pub failed: bool,
    pub archived: usize,
    pub restored: usize,
    pub failed_moves: usize,
    pub deferred: usize,
}

impl Outcome {
    pub fn info(&mut self, line: impl Into<String>) {
        println!("{}", line.into());
    }

    fn moved(&mut self, line: String) {
        println!("{line}");
        self.notable.push(line);
    }

    pub fn warn(&mut self, line: impl Into<String>) {
        let line = line.into();
        println!("<4>{line}");
        self.notable.push(line);
    }

    pub fn error(&mut self, line: impl Into<String>) {
        let line = line.into();
        println!("<3>{line}");
        self.notable.push(line);
        self.failed = true;
    }

    pub fn summary(&self) -> String {
        format!(
            "archived {}, restored {}, failed {}, deferred {}",
            self.archived, self.restored, self.failed_moves, self.deferred
        )
    }

    /// Sent only when the run made a move or exits `1`.
    pub fn wants_report(&self) -> bool {
        self.failed || self.archived + self.restored > 0
    }

    pub fn report(&self, version: &str) -> String {
        let mut text = format!("Channel Archiver {version}: {}", self.summary());
        for line in &self.notable {
            text += "\n";
            text += line;
        }
        if text.chars().count() > MESSAGE_LIMIT {
            text = text.chars().take(MESSAGE_LIMIT - 30).collect::<String>() + "\n… cut; the rest is in the log";
        }
        text
    }
}

/// `$XDG_STATE_HOME/discord-channel-archiver/archived.json`, else under `~/.local/state`.
pub fn store_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))?;
    Some(state.join("discord-channel-archiver/archived.json"))
}

pub async fn run(
    discord: &Discord,
    config: &Config,
    store_path: &Path,
    dry_run: bool,
    out: &mut Outcome,
) -> Result<(), Abort> {
    // Held until the run ends: a backstop against two real runs writing records at once.
    let _lock = if dry_run { None } else { Some(lock(store_path)?) };
    let mut records = match store::load(store_path) {
        Ok(Some(records)) => records,
        Ok(None) => {
            out.info(format!("no record store at {}: starting with no archive records", store_path.display()));
            Records::new()
        }
        Err(e) => {
            let path = store_path.display();
            return Err(Abort::new(format!("the record store {path} is unreadable, left untouched for repair: {e}")));
        }
    };
    let now = OffsetDateTime::now_utc().replace_nanosecond(0).expect("0 is a valid nanosecond");
    discord.check_administrator().await?;
    let snapshot = discord.fetch(&records, &config.planner, now).await?;
    for line in &snapshot.incomplete {
        out.error(line.clone());
    }
    for id in &config.planner.archive_category_ids {
        if !snapshot.server.categories.contains(id) {
            return Err(Abort::new(format!("archive category {id} is not a category on the server")));
        }
    }
    let plan = planner::plan(&snapshot.server, &records, &config.planner, now);
    let mut executor = Executor { discord, config, store_path, snapshot, out, dry_run, full: HashSet::new() };
    executor.execute(plan, &mut records).await
}

fn lock(store_path: &Path) -> Result<File, Abort> {
    let lock_path = store_path.with_file_name("archived.lock");
    let failed = |e: std::io::Error| Abort::new(format!("cannot lock {}: {e}", lock_path.display()));
    fs::create_dir_all(store_path.parent().expect("the store path has a directory")).map_err(failed)?;
    let file = File::create(&lock_path).map_err(failed)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(Abort::new(format!(
            "another run holds {}; real runs go only through systemd",
            lock_path.display()
        ))),
        Err(fs::TryLockError::Error(e)) => Err(failed(e)),
    }
}

struct Executor<'a> {
    discord: &'a Discord,
    config: &'a Config,
    store_path: &'a Path,
    snapshot: Snapshot,
    out: &'a mut Outcome,
    dry_run: bool,
    /// Archive categories that refused a move as full, for the rest of the run.
    full: HashSet<u64>,
}

impl Executor<'_> {
    async fn execute(&mut self, plan: planner::Plan, records: &mut Records) -> Result<(), Abort> {
        let prefix = if self.dry_run { "would " } else { "" };
        for id in &plan.dropped_records {
            self.out.info(format!("{prefix}drop the archive record of channel {id}: deleted or moved out of the archive"));
            records.remove(id);
        }
        if !plan.dropped_records.is_empty() {
            self.save(records)?;
        }
        for &id in &plan.deferred_restores {
            let line = format!("restoring {} deferred: its origin category is full", self.channel(id));
            self.out.deferred += 1;
            self.out.warn(line);
        }
        let mut left_in_place = plan.archive_full.clone();
        for m in plan.moves {
            let from = format!("{} from {}", self.channel(m.channel), self.category(m.from));
            match m.kind {
                MoveKind::Restore => {
                    let what = format!("restore {from} to {}", self.category(m.to));
                    if self.dry_run {
                        self.out.info(format!("would {what}"));
                        continue;
                    }
                    match self.move_to(m.channel, m.to, &m.reason).await {
                        Ok(()) => {
                            records.remove(&m.channel);
                            self.save(records)?;
                            self.out.restored += 1;
                            let line = format!("restored {from} to {}", self.category(m.to));
                            self.out.moved(line);
                        }
                        Err(e) if discord::category_full(&e) => {
                            self.out.deferred += 1;
                            self.out.warn(format!("could not {what}, deferred: the category is full"));
                        }
                        Err(e) => self.move_failed(e, &what)?,
                    }
                }
                MoveKind::Archive { record } => {
                    let planned = m.to.expect("archivings have a target");
                    let Some(mut to) = self.archive_target(planned) else {
                        left_in_place.push(m.channel);
                        continue;
                    };
                    if self.dry_run {
                        let line = format!("would archive {from} to {} ({})", self.category(Some(to)), m.reason);
                        self.out.info(line);
                        continue;
                    }
                    // Written before the move: a crash then leaves at most a record the next run drops.
                    records.insert(m.channel, record);
                    self.save(records)?;
                    let mut retried = false;
                    loop {
                        let what = format!("archive {from} to {}", self.category(Some(to)));
                        let Err(e) = self.move_to(m.channel, Some(to), &m.reason).await else {
                            self.out.archived += 1;
                            let line = format!("archived {from} to {}", self.category(Some(to)));
                            self.out.moved(line);
                            break;
                        };
                        let full = discord::category_full(&e);
                        if full {
                            // Mid-run fallback: the planner's count can miss channels created meanwhile.
                            self.full.insert(to);
                            let line = format!("archive category {} is full", self.category(Some(to)));
                            self.out.warn(line);
                            if !retried && let Some(next) = self.archive_target(to) {
                                retried = true;
                                to = next;
                                continue;
                            }
                        }
                        // A known failure: the record goes again.
                        records.remove(&m.channel);
                        self.save(records)?;
                        if full && self.archive_target(to).is_none() {
                            left_in_place.push(m.channel);
                        } else {
                            self.move_failed(e, &what)?;
                        }
                        break;
                    }
                }
            }
        }
        if !left_in_place.is_empty() {
            let channels: Vec<String> = left_in_place.iter().map(|&id| self.channel(id)).collect();
            self.out.error(format!("all archive categories full, left in place: {}", channels.join(", ")));
        }
        Ok(())
    }

    /// `planned`, or the first archive category in configured order not found full during the run.
    fn archive_target(&self, planned: u64) -> Option<u64> {
        if !self.full.contains(&planned) {
            return Some(planned);
        }
        self.config.planner.archive_category_ids.iter().copied().find(|c| !self.full.contains(c))
    }

    /// Moves the channel last in `to`.
    async fn move_to(&mut self, channel: u64, to: Option<u64>, reason: &str) -> serenity::Result<()> {
        let position = self.snapshot.last_position.get(&to).map_or(0, |&p| p.saturating_add(1));
        self.discord.move_channel(channel, to, position, reason).await?;
        self.snapshot.last_position.insert(to, position);
        Ok(())
    }

    /// A Failed move, a warning when the channel was deleted mid-run, an abort on 401.
    fn move_failed(&mut self, e: serenity::Error, what: &str) -> Result<(), Abort> {
        if discord::unauthorized(&e) {
            return Err(Abort::new(format!("could not {what}: {}", discord::describe(&e))));
        }
        if discord::unknown_channel(&e) {
            self.out.warn(format!("could not {what}: the channel no longer exists"));
        } else {
            self.out.failed_moves += 1;
            self.out.error(format!("could not {what}: {}", discord::describe(&e)));
        }
        Ok(())
    }

    fn save(&self, records: &Records) -> Result<(), Abort> {
        if self.dry_run {
            return Ok(());
        }
        let path = self.store_path.display();
        store::save(self.store_path, records)
            .map_err(|e| Abort::new(format!("writing the record store {path} failed: {e}")))
    }

    fn channel(&self, id: u64) -> String {
        match self.snapshot.names.get(&id) {
            Some(name) => format!("#{name} ({id})"),
            None => format!("channel {id}"),
        }
    }

    fn category(&self, id: Option<u64>) -> String {
        match id {
            None => "the top level".into(),
            Some(id) => match self.snapshot.names.get(&id) {
                Some(name) => format!("{name} ({id})"),
                None => format!("category {id}"),
            },
        }
    }
}
