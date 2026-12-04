//! Everything the archiver asks of Discord, over REST only: no gateway, no intents.

use std::collections::HashMap;

use reqwest::header::{HeaderMap, HeaderValue};
use serenity::builder::{CreateAttachment, CreateMessage};
use serenity::http::{ErrorResponse, Http, HttpError, LightMethod, Request, Route};
use serenity::model::channel::{ChannelType, GuildChannel, ThreadsData};
use serenity::model::id::{ChannelId, GuildId, UserId};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::planner::{self, Kind, Records};

/// A run-level error: the run stops (an Aborted run).
#[derive(Debug)]
pub struct Abort {
    pub cause: String,
    /// `false` when the token itself failed, so no report can be sent either.
    pub reportable: bool,
}

impl Abort {
    pub fn new(cause: impl Into<String>) -> Abort {
        Abort { cause: cause.into(), reportable: true }
    }

    fn from_error(what: &str, e: &serenity::Error) -> Abort {
        Abort { cause: format!("{what}: {}", describe(e)), reportable: !unauthorized(e) }
    }
}

/// What a run reads from Discord.
#[derive(Default)]
pub struct Snapshot {
    pub server: planner::Server,
    /// Every channel's and category's name, by id.
    pub names: HashMap<u64, String>,
    /// The highest position of a text-like channel under each parent (`None`: the top level).
    pub last_position: HashMap<Option<u64>, u16>,
    /// One line per channel whose activity data is incomplete.
    pub incomplete: Vec<String>,
}

pub struct Discord {
    http: Http,
    server: GuildId,
}

impl Discord {
    pub fn new(token: &str, server_id: u64) -> Discord {
        Discord { http: Http::new(token), server: GuildId::new(server_id) }
    }

    /// The bot must hold `ADMINISTRATOR`, so no channel hides from it.
    pub async fn check_administrator(&self) -> Result<(), Abort> {
        let guilds = (self.http.get_guilds(None, Some(200)).await)
            .map_err(|e| Abort::from_error("listing the bot's servers failed", &e))?;
        match guilds.iter().find(|g| g.id == self.server) {
            None => Err(Abort::new(format!("the bot is not on server {}", self.server))),
            Some(g) if !g.permissions.administrator() => {
                Err(Abort::new("the bot no longer holds ADMINISTRATOR on the server"))
            }
            Some(_) => Ok(()),
        }
    }

    /// Reads every channel and as much thread activity as the plan can depend on: archived
    /// threads only for channels whose known activity does not already settle their fate.
    pub async fn fetch(
        &self,
        records: &Records,
        config: &planner::Config,
        now: OffsetDateTime,
    ) -> Result<Snapshot, Abort> {
        let channels = (self.http.get_channels(self.server).await)
            .map_err(|e| Abort::from_error("listing the server's channels failed", &e))?;
        let active = (self.http.get_guild_active_threads(self.server).await)
            .map_err(|e| Abort::from_error("listing the server's active threads failed", &e))?;
        let mut active_activity: HashMap<u64, OffsetDateTime> = HashMap::new();
        for thread in &active.threads {
            if let (Some(parent), Some(message)) = (thread.parent_id, thread.last_message_id) {
                let newest = active_activity.entry(parent.get()).or_insert(OffsetDateTime::UNIX_EPOCH);
                *newest = (*newest).max(*message.created_at());
            }
        }
        let cutoff = now - config.inactivity_period;
        let mut snapshot = Snapshot::default();
        for channel in &channels {
            snapshot.names.insert(channel.id.get(), channel.name.clone());
        }
        for channel in &channels {
            let id = channel.id.get();
            let parent = channel.parent_id.map(ChannelId::get);
            if channel.kind == ChannelType::Category {
                snapshot.server.categories.push(id);
                continue;
            }
            if !matches!(channel.kind, ChannelType::Voice | ChannelType::Stage) {
                let last = snapshot.last_position.entry(parent).or_default();
                *last = (*last).max(channel.position);
            }
            let kind = if matches!(channel.kind, ChannelType::Text | ChannelType::News) {
                let mut last_activity = *channel.id.created_at();
                if let Some(message) = channel.last_message_id {
                    last_activity = last_activity.max(*message.created_at());
                }
                if let Some(&threads) = active_activity.get(&id) {
                    last_activity = last_activity.max(threads);
                }
                let excluded = config.excluded_channel_ids.contains(&id)
                    || parent.is_some_and(|p| config.excluded_category_ids.contains(&p));
                let in_archive = parent.is_some_and(|p| config.archive_category_ids.contains(&p));
                // The time the channel's activity must pass to change the plan.
                let threshold = match (excluded, in_archive) {
                    (true, _) => None,
                    (false, true) => records.get(&id).map(|r| r.archived_at),
                    (false, false) => Some(cutoff),
                };
                let mut complete = true;
                if let Some(threshold) = threshold.filter(|&t| last_activity <= t) {
                    if let Err(e) = self.read_archived_threads(channel, threshold, &mut last_activity).await {
                        if unauthorized(&e) {
                            return Err(Abort::from_error("reading archived threads failed", &e));
                        }
                        complete = false;
                        snapshot.incomplete.push(format!(
                            "incomplete activity data for #{} ({id}): reading its archived threads failed: {}",
                            channel.name,
                            describe(&e)
                        ));
                    }
                }
                Kind::Watched { last_activity, complete }
            } else {
                Kind::Unwatched
            };
            snapshot.server.channels.push(planner::Channel { id, parent, kind });
        }
        Ok(snapshot)
    }

    /// Raises `last_activity` to the newest message in the channel's archived threads, paging
    /// only while a page could still hold a newer one and the plan still depends on it.
    async fn read_archived_threads(
        &self,
        channel: &GuildChannel,
        threshold: OffsetDateTime,
        last_activity: &mut OffsetDateTime,
    ) -> serenity::Result<()> {
        let channel_id = channel.id;
        let mut routes = vec![Route::ChannelArchivedPublicThreads { channel_id }];
        // Private threads exist only in text channels.
        if channel.kind == ChannelType::Text {
            routes.push(Route::ChannelArchivedPrivateThreads { channel_id });
        }
        for route in routes {
            let mut before: Option<String> = None;
            loop {
                let mut params = vec![("limit", "100".to_string())];
                params.extend(before.take().map(|b| ("before", b)));
                // A raw request: serenity 0.12.5 sends `before` as a number, Discord wants a timestamp.
                let page: ThreadsData =
                    self.http.fire(Request::new(route, LightMethod::Get).params(Some(params))).await?;
                for thread in &page.threads {
                    if let Some(message) = thread.last_message_id {
                        *last_activity = (*last_activity).max(*message.created_at());
                    }
                }
                // No message in a thread is newer than the time it was archived.
                let oldest = page.threads.last().and_then(|t| t.thread_metadata?.archive_timestamp);
                match oldest {
                    Some(archived) if page.has_more && *last_activity <= threshold && *archived > *last_activity => {
                        // In UTC the timestamp ends in `Z`, so it needs no URL encoding.
                        let archived = archived.to_offset(UtcOffset::UTC);
                        before = Some(archived.format(&Rfc3339).expect("a Discord timestamp formats"));
                    }
                    _ => break,
                }
            }
        }
        Ok(())
    }

    /// Moves a channel to the end of `to` (`None`: the top level), keeping its own permission
    /// overwrites, with `reason` in the audit log.
    pub async fn move_channel(
        &self,
        channel: u64,
        to: Option<u64>,
        position: u16,
        reason: &str,
    ) -> serenity::Result<()> {
        let body = serde_json::json!([{
            "id": channel.to_string(),
            "parent_id": to.map(|c| c.to_string()),
            "position": position,
            "lock_permissions": false,
        }]);
        let mut headers = HeaderMap::new();
        let reason = HeaderValue::from_str(&percent_encode(reason)).expect("percent-encoded text is a valid header");
        headers.insert("x-audit-log-reason", reason);
        let request = Request::new(Route::GuildChannels { guild_id: self.server }, LightMethod::Patch)
            .body(Some(body.to_string().into_bytes()))
            .headers(Some(headers));
        self.http.request(request).await.map(drop)
    }

    /// Sends `text` as a direct message to `user`, with `records` attached as `archived.json` when given.
    pub async fn send_report(&self, user: u64, text: &str, records: Option<Vec<u8>>) -> serenity::Result<()> {
        let dm = UserId::new(user).create_dm_channel(&self.http).await?;
        let mut message = CreateMessage::new().content(text);
        if let Some(records) = records {
            message = message.add_file(CreateAttachment::bytes(records, "archived.json"));
        }
        dm.id.send_message(&self.http, message).await.map(drop)
    }
}

/// Discord decodes the audit log reason from URL encoding.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn response(e: &serenity::Error) -> Option<&ErrorResponse> {
    match e {
        serenity::Error::Http(HttpError::UnsuccessfulRequest(r)) => Some(r),
        _ => None,
    }
}

pub fn unauthorized(e: &serenity::Error) -> bool {
    response(e).is_some_and(|r| r.status_code.as_u16() == 401)
}

/// 404 Unknown Channel: the channel was deleted during the run.
pub fn unknown_channel(e: &serenity::Error) -> bool {
    response(e).is_some_and(|r| r.error.code == 10003)
}

/// The target category already holds 50 channels.
pub fn category_full(e: &serenity::Error) -> bool {
    response(e).is_some_and(|r| {
        r.error.code == 50035 && r.error.errors.iter().any(|e| e.code == "CHANNEL_PARENT_MAX_CHANNELS")
    })
}

/// HTTP status, Discord code, message and any per-field errors; never the token.
pub fn describe(e: &serenity::Error) -> String {
    let Some(r) = response(e) else {
        return e.to_string();
    };
    let mut text = format!("HTTP {} {}: {}", r.status_code.as_u16(), r.error.code, r.error.message);
    for field in &r.error.errors {
        text += &format!(" ({} {})", field.path, field.code);
    }
    text
}
