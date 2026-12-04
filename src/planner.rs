//! The pure move planner: from the server's channels, the archive records, the
//! configuration and the current time, decide which channels to archive or
//! restore and which records to drop. It talks to nothing; the caller fetches
//! the input and carries out the plan.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use time::OffsetDateTime;

/// Discord's limit on the channels in one category.
const CATEGORY_LIMIT: usize = 50;

pub type ChannelId = u64;

/// Archive records keyed by the archived channel's id.
pub type Records = BTreeMap<ChannelId, ArchiveRecord>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchiveRecord {
    /// `None` when the channel sat outside any category.
    pub origin_category_id: Option<ChannelId>,
    pub archived_at: OffsetDateTime,
}

pub struct Config {
    pub inactivity_period: Duration,
    /// Filled in this order.
    pub archive_category_ids: Vec<ChannelId>,
    pub excluded_channel_ids: Vec<ChannelId>,
    pub excluded_category_ids: Vec<ChannelId>,
}

#[derive(Default)]
pub struct Server {
    /// Every category on the server.
    pub categories: Vec<ChannelId>,
    /// Every channel that is not a category, watched or not: they all count
    /// towards a category's limit.
    pub channels: Vec<Channel>,
}

pub struct Channel {
    pub id: ChannelId,
    pub parent: Option<ChannelId>,
    pub kind: Kind,
}

pub enum Kind {
    /// A text or announcement channel.
    Watched {
        /// The newest message in the channel or its threads that could be
        /// read, or the channel's creation time when there is none.
        last_activity: OffsetDateTime,
        /// `false` when a listing of the channel or of its threads failed, so
        /// `last_activity` may be too old.
        complete: bool,
    },
    /// Forum, voice, stage and any other channel.
    Unwatched,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Records to drop before any move: their channel was deleted or moved out
    /// of the archive by hand.
    pub dropped_records: Vec<ChannelId>,
    /// Restorings first, then archivings; carried out in this order.
    pub moves: Vec<Move>,
    /// Channels with new activity whose origin category is full: they stay
    /// archived and are retried next run.
    pub deferred_restores: Vec<ChannelId>,
    /// Inactive channels left in place because every archive category is full.
    pub archive_full: Vec<ChannelId>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Move {
    pub channel: ChannelId,
    /// `None` is the top level, outside any category.
    pub from: Option<ChannelId>,
    pub to: Option<ChannelId>,
    /// The audit log reason.
    pub reason: String,
    pub kind: MoveKind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MoveKind {
    /// Write `record` before the move.
    Archive { record: ArchiveRecord },
    /// Remove the channel's record after the move.
    Restore,
}

pub fn plan(server: &Server, records: &Records, config: &Config, now: OffsetDateTime) -> Plan {
    let mut plan = Plan::default();
    let mut children: HashMap<ChannelId, usize> = HashMap::new();
    for parent in server.channels.iter().filter_map(|c| c.parent) {
        *children.entry(parent).or_default() += 1;
    }
    let in_archive =
        |c: &Channel| c.parent.is_some_and(|p| config.archive_category_ids.contains(&p));
    let excluded = |c: &Channel| {
        config.excluded_channel_ids.contains(&c.id)
            || c.parent.is_some_and(|p| config.excluded_category_ids.contains(&p))
    };

    for (&id, record) in records {
        let Some(channel) = server.channels.iter().find(|c| c.id == id).filter(|c| in_archive(c))
        else {
            plan.dropped_records.push(id);
            continue;
        };
        if excluded(channel) {
            continue;
        }
        let Kind::Watched { last_activity, .. } = channel.kind else {
            continue;
        };
        if last_activity <= record.archived_at {
            continue;
        }
        let to = record
            .origin_category_id
            .filter(|c| server.categories.contains(c));
        if let Some(to) = to {
            let count = children.entry(to).or_default();
            if *count >= CATEGORY_LIMIT {
                plan.deferred_restores.push(id);
                continue;
            }
            *count += 1;
        }
        if let Some(count) = channel.parent.and_then(|p| children.get_mut(&p)) {
            *count -= 1;
        }
        plan.moves.push(Move {
            channel: id,
            from: channel.parent,
            to,
            reason: "Restored: new activity".into(),
            kind: MoveKind::Restore,
        });
    }

    let cutoff = now - config.inactivity_period;
    for channel in &server.channels {
        let Kind::Watched { last_activity, complete } = channel.kind else {
            continue;
        };
        if excluded(channel) || in_archive(channel) || !complete || last_activity >= cutoff {
            continue;
        }
        let Some(&to) = config
            .archive_category_ids
            .iter()
            .find(|c| children.get(c).copied().unwrap_or(0) < CATEGORY_LIMIT)
        else {
            plan.archive_full.push(channel.id);
            continue;
        };
        *children.entry(to).or_default() += 1;
        plan.moves.push(Move {
            channel: channel.id,
            from: channel.parent,
            to: Some(to),
            reason: format!("Archived: no activity since {}", last_activity.date()),
            kind: MoveKind::Archive {
                record: ArchiveRecord {
                    origin_category_id: channel.parent,
                    archived_at: now,
                },
            },
        });
    }
    plan
}
