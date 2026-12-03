# Serenity 0.12.5 API for archiving and restoring

Research for [#3](https://github.com/DamianZamolski/discord-channel-archiver/issues/3). Terms follow [`GLOSSARY.md`](../GLOSSARY.md).

**Question.** Which serenity `0.12.5` calls, used REST-only through `serenity::http::Http` (no gateway), cover what the archiver needs, and with what limits?

## Sources

All claims below cite one of these. Code links are pinned.

- serenity, tag [`v0.12.5`](https://github.com/serenity-rs/serenity/tree/v0.12.5) (commit `1809beb`, released 2025-12-20, the crates.io `0.12.5`), and its API docs on [docs.rs/serenity/0.12.5](https://docs.rs/serenity/0.12.5/serenity/).
- Discord API docs at [docs.discord.com/developers](https://docs.discord.com/developers/intro) (`discord.com/developers/docs/...` now redirects there), and their source, [discord/discord-api-docs](https://github.com/discord/discord-api-docs/tree/0a2391b708a3fc52440c0410ef9b884aa1d9baf8) at commit `0a2391b` (2026-12-02).
- crates.io metadata for `serenity 0.12.5`, `reqwest 0.12.28` and `reqwest 0.13.5`, and the source of `cc` (`rust-lang/cc-rs`), for the build question.
- Corroboration only, never the sole source for a claim: serenity issues, discord.py and discord.js source, and public bug reports that quote Discord's error responses.

Nothing here was run against a live Discord server or compiled: there was no bot token, test server or Rust toolchain available while researching. Everything marked **Unconfirmed** needs a live check.

## Short answers

| # | Need | Serenity 0.12.5 call | Limit or catch |
|---|------|----------------------|----------------|
| 1 | List channels | `Http::get_channels(guild_id)` returns `Vec<GuildChannel>` with `kind`, `parent_id`, `position`, `last_message_id` | Omits every channel the bot cannot view |
| 2 | Newest message in threads | `Http::get_guild_active_threads`, `Http::get_channel_archived_public_threads`, `Http::get_channel_archived_private_threads` | Paging archived threads is broken in 0.12.5 (`before: Option<u64>`, Discord wants ISO8601): page with a raw `Request` |
| 3 | Move with own overwrites, at the end, with a reason | Recommended: Modify Guild Channel Positions with `parent_id`, `position` and `lock_permissions: false`, sent as a raw `Request` with an `X-Audit-Log-Reason` header. Typed alternative: `ChannelId::edit` with `EditChannel::category(..).position(..).audit_log_reason(..)` | `Http::edit_guild_channel_positions` never sends a reason; `GuildId::reorder_channels` sends only `id` and `position` |
| 4 | 50 channels per category | No serenity check | `400`, JSON code `50035` "Invalid Form Body", inner error `parent_id` / `CHANNEL_PARENT_MAX_CHANNELS` "Maximum number of channels in category reached (50)" |
| 5 | Permissions and intents | `VIEW_CHANNEL`, `MANAGE_CHANNELS`, `READ_MESSAGE_HISTORY`, `MANAGE_THREADS` (permissions integer `17179935760`) | No gateway intent: intents exist only in the gateway Identify payload |
| 6 | Rate limits | Built-in `Ratelimiter`, on by default in `Http::new` | Per-route buckets plus a reactive 429 retry; the global limit (50 requests per second) is not throttled in advance; retries have no cap and requests have no timeout |
| 7 | musl build | `serenity = { version = "=0.12.5", default-features = false, features = ["model", "rustls_backend"] }` | `rustls_backend` resolves `reqwest 0.12.x` with `ring`, so the build needs a musl C compiler (`musl-gcc`); it also compiles `tokio-tungstenite 0.21` without the gateway |

## 1. Listing the guild's channels

**Call.** [`Http::get_channels(guild_id) -> Result<Vec<GuildChannel>>`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.get_channels) is `GET /guilds/{guild.id}/channels` ([source](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L3260-L3273)). [`GuildId::channels`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.GuildId.html#method.channels) wraps it into a `HashMap<ChannelId, GuildChannel>` ([source](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/model/guild/guild_id.rs#L348-L355)).

**Fields.** [`GuildChannel`](https://docs.rs/serenity/0.12.5/serenity/model/channel/struct.GuildChannel.html) ([source](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/model/channel/guild_channel.rs#L44)) has everything the archiver reads:

- `kind: ChannelType`. Text is `ChannelType::Text` (0) and announcement is `ChannelType::News` (5); a Category is `ChannelType::Category` (4); forum, voice and stage are `Forum`, `Voice` and `Stage`.
- `parent_id: Option<ChannelId>`: the Category, or `None` outside any Category.
- `position: u16`.
- `last_message_id: Option<MessageId>`. `MessageId::created_at()` and `ChannelId::created_at()` turn a snowflake into a `Timestamp`, which covers both halves of Last activity: the newest message, or the channel's creation time when it has no messages.
- `permission_overwrites: Vec<PermissionOverwrite>` and `guild_id: GuildId`.

**What Discord returns.** [Get Guild Channels](https://docs.discord.com/developers/resources/guild#get-guild-channels) returns guild channels but no threads, and "omits any channel your bot doesn't have permission to view". A Category counts as viewable when any of its children is ([guild.mdx L884-L892](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/guild.mdx#L884-L892); [Obfuscated Channels](https://docs.discord.com/developers/resources/channel#channel-object-obfuscated-channels)). On the channel object, `last_message_id` "may not point to an existing or valid message". It still marks when the last message was sent, which is all Last activity needs ([Channel Structure](https://docs.discord.com/developers/resources/channel#channel-object-channel-structure)).

**What this means for the archiver.**

- A Watched channel that denies the bot `VIEW_CHANNEL` is missing from the list, with no error. The archiver never sees it, so it is never archived or restored.
- An empty Archive category is listed only if the bot can view the Category itself.
- Counting a Category's children from this list can come up short when it holds channels the bot cannot see. This matters for point 4.

## 2. Newest message across a channel's threads

### Calls

| Discord endpoint | Serenity 0.12.5 | Order | Permission (Discord docs) |
|---|---|---|---|
| [List Active Guild Threads](https://docs.discord.com/developers/resources/guild#list-active-guild-threads) `GET /guilds/{id}/threads/active` | [`Http::get_guild_active_threads(guild_id)`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.get_guild_active_threads), [`GuildId::get_active_threads`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.GuildId.html#method.get_active_threads) | by `id`, descending | None listed. Returns public and private active threads "that the current user can access" ([threads.mdx L136-L143](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/topics/threads.mdx#L136-L143)); seeing private threads takes membership or `MANAGE_THREADS` |
| [List Public Archived Threads](https://docs.discord.com/developers/resources/channel#list-public-archived-threads) `GET /channels/{id}/threads/archived/public` | [`Http::get_channel_archived_public_threads(channel_id, before, limit)`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.get_channel_archived_public_threads), [`ChannelId::get_archived_public_threads`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.ChannelId.html#method.get_archived_public_threads) | by `archive_timestamp`, descending | `READ_MESSAGE_HISTORY` |
| [List Private Archived Threads](https://docs.discord.com/developers/resources/channel#list-private-archived-threads) `GET /channels/{id}/threads/archived/private` | [`Http::get_channel_archived_private_threads`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.get_channel_archived_private_threads), [`ChannelId::get_archived_private_threads`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.ChannelId.html#method.get_archived_private_threads) | by `archive_timestamp`, descending | `READ_MESSAGE_HISTORY` and `MANAGE_THREADS` |
| [List Joined Private Archived Threads](https://docs.discord.com/developers/resources/channel#list-joined-private-archived-threads) `GET /channels/{id}/users/@me/threads/archived/private` | [`Http::get_channel_joined_archived_private_threads`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.get_channel_joined_archived_private_threads) | by `id`, descending | `READ_MESSAGE_HISTORY`. Not needed if the bot has `MANAGE_THREADS` |

Serenity source for all four: [client.rs L3022-L3119](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L3022-L3119). Each returns [`ThreadsData { threads: Vec<GuildChannel>, members, has_more }`](https://docs.rs/serenity/0.12.5/serenity/model/channel/struct.ThreadsData.html) ([source](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/model/channel/mod.rs#L477-L485)).

- Every thread is a `GuildChannel`: `parent_id` points at the text or announcement channel it belongs to, and `last_message_id` marks its newest message.
- `thread_metadata: Option<ThreadMetadata>` carries `archived`, `archive_timestamp` and `locked` ([source](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/model/channel/mod.rs#L445)).
- Private threads exist only under `GUILD_TEXT`. Called on an announcement channel, the public endpoint returns `ANNOUNCEMENT_THREAD`s.

### Bug: archived-thread paging does not work in 0.12.5

Discord's `before` parameter on both archived-thread lists is an **ISO8601 timestamp** ([channel.mdx L804-L847](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/channel.mdx#L804-L847)). Serenity 0.12.5 takes `before: Option<u64>` and sends it as a number. Discord answers `Invalid Form Body (before: Could not parse 1664162557. Should be ISO8601.)`. This was reported in [serenity#2699](https://github.com/serenity-rs/serenity/issues/2699) and [#3014](https://github.com/serenity-rs/serenity/issues/3014) and fixed only on the unreleased `next` branch ([#2665](https://github.com/serenity-rs/serenity/pull/2665)). The first page, with `before = None`, works.

Serenity also does not URL-encode query parameters: [`Request::build`](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/request.rs#L82-L86) writes `&{param}={value}` as-is. A `+00:00` offset would reach Discord as a space. Write the timestamp with `Z`, or encode `+` as `%2B`.

Workaround: send the request yourself. `Request`, `Route`, `LightMethod`, `Http::fire` and `Http::request` are all public, and raw requests still go through the rate limiter ([client.rs L5177-L5233](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L5177-L5233)):

```rust
// Sketch, not compiled.
use serenity::http::{LightMethod, Request, Route};
use serenity::model::channel::ThreadsData;

let before: String = oldest_archive_timestamp_on_previous_page; // e.g. "2026-11-30T10:00:00Z"
let req = Request::new(Route::ChannelArchivedPublicThreads { channel_id }, LightMethod::Get)
    .params(Some(vec![("before", before.replace('+', "%2B"))]));
let page: ThreadsData = http.fire(req).await?;
```

### How far to page

A message sent into an archived thread unarchives it first ([channel.mdx L267](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/channel.mdx#L267)). `archive_timestamp` changes on creating, archiving and unarchiving ([threads.mdx L42](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/topics/threads.mdx#L42)). So an archived thread's newest message is never newer than its `archive_timestamp`.

The archived lists come sorted by `archive_timestamp`, newest first. Once a page reaches a thread archived before the cutoff (now minus the Inactivity period), no later page can make the channel active, so paging can stop there. In practice the first page decides almost every channel.

### Request count

Thread lookups are needed only for a channel whose own `last_message_id` is older than the cutoff. One `get_guild_active_threads` call covers every active thread in the guild. Each remaining channel needs one public-archived call, plus one private-archived call if it is a text channel.

**Unconfirmed.** The maximum `limit` on the archived-thread lists is not documented; leave it unset to get Discord's default. Whether `get_guild_active_threads` includes private threads the bot has not joined when it holds `MANAGE_THREADS` follows from "can access", but was not tested.

## 3. Moving a channel into another Category

The archiver needs three things from a move: the channel keeps its own permission overwrites, it lands at the end of the target Category, and the move carries an audit log reason.

### Discord's two endpoints

| | [Modify Channel](https://docs.discord.com/developers/resources/channel#modify-channel) `PATCH /channels/{id}` | [Modify Guild Channel Positions](https://docs.discord.com/developers/resources/guild#modify-guild-channel-positions) `PATCH /guilds/{id}/channels` |
|---|---|---|
| Change Category | `parent_id` | `parent_id`, one entry per request; a second fails with `400` / `40009` |
| Own overwrites | The endpoint has no sync option. Overwrites change only if `permission_overwrites` is sent | `lock_permissions` "syncs the permission overwrites with the new parent". Send `false` to keep them |
| Position | `position`, documented only as the sort key ("channels with the same position are sorted by id") | `position`, same wording |
| `X-Audit-Log-Reason` | Supported | Supported |
| Audit log | `CHANNEL_UPDATE` | A `parent_id` change is recorded as `CHANNEL_UPDATE` for that channel. `CHANNEL_POSITION_UPDATE` is added only when `position` changes, and those entries **merge** for quick successive requests, keeping only the first reason |
| Permissions | `MANAGE_CHANNELS` (plus `MANAGE_ROLES` only when sending overwrites) | `MANAGE_CHANNELS` on the channel and on the destination Category, and the bot must be able to view the channel; otherwise `403` / `50001`. `lock_permissions` also needs `MANAGE_ROLES` |

Sources: [channel.mdx L396-L450](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/channel.mdx#L396-L450), [guild.mdx L935-L972](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/guild.mdx#L935-L972), and [Audit Log Entry Merging](https://docs.discord.com/developers/resources/audit-log#audit-log-entry-object-audit-log-entry-merging). The positions-endpoint audit log notes are new: Discord documented `CHANNEL_POSITION_UPDATE` and merging on 2026-10-29 ([discord-api-docs#8691](https://github.com/discord/discord-api-docs/pull/8691)) and the `CHANNEL_UPDATE` recording of `parent_id` on 2026-11-23 ([#8745](https://github.com/discord/discord-api-docs/pull/8745)).

**Permission syncing.** Discord calls a child channel "synced" when its overwrites equal its parent Category's, and synced children follow later edits to that Category ([Permission Syncing](https://docs.discord.com/developers/topics/permissions#permission-syncing)). The archiver never sends `lock_permissions: true` or `permission_overwrites`, so a move never syncs a channel. A channel whose overwrites happen to equal the Archive category's would count as synced anyway.

### What serenity 0.12.5 exposes

- **Modify Channel, fully typed:** [`ChannelId::edit(&http, EditChannel)`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.ChannelId.html#method.edit) with [`EditChannel::category(Some(id))`](https://docs.rs/serenity/0.12.5/serenity/builder/struct.EditChannel.html#method.category), [`.position(u16)`](https://docs.rs/serenity/0.12.5/serenity/builder/struct.EditChannel.html#method.position) and [`.audit_log_reason(&str)`](https://docs.rs/serenity/0.12.5/serenity/builder/struct.EditChannel.html#method.audit_log_reason). It ends in [`Http::edit_channel(channel_id, &map, audit_log_reason)`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.edit_channel), which sets `X-Audit-Log-Reason` ([client.rs L1571-L1589](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L1571-L1589)).
  - The reason is percent-encoded for you ([`reason_into_header`](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L179-L192)). The 1 to 512 character limit is not checked ([audit-log.mdx L55](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/audit-log.mdx#L55)).
  - `EditChannel` sends `permission_overwrites` only if `.permissions(..)` is called. Unset fields are skipped ([edit_channel.rs](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/builder/edit_channel.rs#L35-L80)).
  - Without the `cache` feature there is no client-side permission pre-check ([edit_channel.rs L324-L358](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/builder/edit_channel.rs#L324-L358)).
- **Modify Guild Channel Positions, partly exposed:**
  - [`Http::edit_guild_channel_positions(guild_id, &Value)`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Http.html#method.edit_guild_channel_positions) accepts raw JSON, so `parent_id` and `lock_permissions` can be sent. But it hard-codes `headers: None`, so it **cannot carry an audit log reason** ([client.rs L1830-L1848](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L1830-L1848)).
  - [`GuildId::reorder_channels`](https://docs.rs/serenity/0.12.5/serenity/model/id/struct.GuildId.html#method.reorder_channels) sends only `{id, position}` ([guild_id.rs L1283-L1300](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/model/guild/guild_id.rs#L1283-L1300)).
  - To send positions with a reason, build the request yourself.

### Recommendation

Use Modify Guild Channel Positions, sent as a raw request. It is the only endpoint whose documentation covers all three needs: `parent_id`, `position`, and an explicit `lock_permissions: false`. discord.py's `move(end=True, category=..., sync_permissions=False, reason=...)` does the same: it sends one positions request with the reason, where the moved channel's entry carries `parent_id` and `lock_permissions` ([discord/abc.py](https://github.com/Rapptz/discord.py/blob/9be91cb093402f54a44726c7dc4c04ff3b2c5a63/discord/abc.py#L1146-L1272), [`bulk_channel_update`](https://github.com/Rapptz/discord.py/blob/9be91cb093402f54a44726c7dc4c04ff3b2c5a63/discord/http.py#L1243-L1251)). discord.js also places channels through the positions endpoint ([GuildChannelManager.js](https://github.com/discordjs/discord.js/blob/57db0bb10887153e7cdad1821e037beb32f989f1/packages/discord.js/src/managers/GuildChannelManager.js#L308-L364)).

```rust
// Sketch, not compiled. Extra crates: http = "1" (the HeaderMap type reqwest 0.12 uses),
// percent-encoding = "2", serde_json = "1".
use http::{HeaderMap, HeaderValue};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serenity::http::{LightMethod, Request, Route};

// End of the target Category: one past the highest position among its text-like children.
let body = serde_json::to_vec(&serde_json::json!([{
    "id": channel_id,
    "parent_id": target_category_id,
    "position": end_position,
    "lock_permissions": false,
}]))?;
let mut headers = HeaderMap::new();
headers.insert(
    "X-Audit-Log-Reason",
    HeaderValue::from_str(&utf8_percent_encode(reason, NON_ALPHANUMERIC).to_string())?,
);
let req = Request::new(Route::GuildChannels { guild_id }, LightMethod::Patch)
    .body(Some(body))
    .headers(Some(headers));
http.request(req).await?; // 204 No Content on success
```

Typed fallback: `channel_id.edit(&http, EditChannel::new().category(target).position(end_position).audit_log_reason(reason))`. It needs no extra crates and keeps the overwrites, but Discord does not document where the channel lands when `parent_id` and `position` change in one PATCH.

**"End of the Category".** Discord sorts by `position`, then by `id` ([Channel Structure](https://docs.discord.com/developers/resources/channel#channel-object-channel-structure)). discord.py orders a Category's children per sorting bucket, with text-like channels apart from voice-like ones, and renumbers that bucket from 0. Setting `position` one past the highest text-like position in the target Category puts the channel last without touching other channels.

**Unconfirmed, verify on a test server before relying on it:**

1. That PATCH `/channels/{id}` with `parent_id` leaves the overwrites untouched. This is inferred: the endpoint has no sync option, and discord.js implements `lockPermissions` by copying the parent's overwrites into the PATCH body itself.
2. Where the typed fallback places the channel.
3. That `lock_permissions` omitted means `false`. The docs give no default, so send `false` explicitly.

None of these blocks the ticket's assumptions: keeping overwrites, placing at the end, and the audit log reason are all achievable.

## 4. The 50-channels-per-Category limit

**Limit.** "Each parent category can contain up to 50 channels" ([Channel Structure, `parent_id`](https://docs.discord.com/developers/resources/channel#channel-object-channel-structure); [channel types, `GUILD_CATEGORY`](https://docs.discord.com/developers/resources/channel#channel-object-channel-types)). Threads do not count against channel limits ([channel.mdx L273](https://github.com/discord/discord-api-docs/blob/0a2391b708a3fc52440c0410ef9b884aa1d9baf8/developers/resources/channel.mdx#L273)). The guild-wide cap is separate: `30013` "Maximum number of guild channels reached (500)".

**Error.** The JSON error code table has **no dedicated code** for a full Category ([opcodes-and-status-codes.mdx](https://docs.discord.com/developers/topics/opcodes-and-status-codes#json-json-error-codes)). Bug reports that quote Discord's response show a validation error on `parent_id`:

```
400 Bad Request
{"code": 50035, "message": "Invalid Form Body",
 "errors": {"parent_id": {"_errors": [{"code": "CHANNEL_PARENT_MAX_CHANNELS",
   "message": "Maximum number of channels in category reached (50)"}]}}}
```

Sources: discord.py traces "400 Bad Request (error code: 50035): Invalid Form Body / In parent_id: Maximum number of channels in category reached (50)" ([CSSS/wall_e#2341](https://github.com/CSSS/wall_e/issues/2341), [fiveofswords/botc-bot#134](https://github.com/fiveofswords/botc-bot/issues/134)), a discord.js trace with `"code": 50035, "httpStatus": 400` ([WhatsAppToDiscord#96](https://github.com/arespawn/WhatsAppToDiscord/issues/96)), and the inner code `CHANNEL_PARENT_MAX_CHANNELS` ([rechen-werk/Kilian#35](https://github.com/rechen-werk/Kilian/issues/35)).

**In serenity**, the error arrives as `serenity::Error::Http(HttpError::UnsuccessfulRequest(ErrorResponse { status_code, error: DiscordJsonError { code, message, errors }, .. }))`. `errors` is flattened into [`DiscordJsonSingleError { code, message, path }`](https://docs.rs/serenity/0.12.5/serenity/http/struct.DiscordJsonSingleError.html), with a dot-separated `path` ([error.rs L12-L58](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/error.rs#L12-L58)). Detect a full Category with `error.code == 50035 && errors.iter().any(|e| e.code == "CHANNEL_PARENT_MAX_CHANNELS")`.

**Advice.**

- Count the children of each Archive category before moving, and fill them in configured order.
- Still treat `CHANNEL_PARENT_MAX_CHANNELS` as "this Category is full, try the next one". Point 1 explains why: the count can come up short when a Category holds channels the bot cannot see.

**Unconfirmed.** Every quoted response comes from creating a channel or from an unknown call. That Modify Guild Channel Positions and Modify Channel report a full Category the same way was not observed.

## 5. Minimal bot permissions, and gateway intents

| Permission | Bit | Why |
|---|---|---|
| `VIEW_CHANNEL` | `1 << 10` | Get Guild Channels omits channels the bot cannot view. Moving through the positions endpoint also requires viewing the channel. Threads are visible only with `VIEW_CHANNEL` on the parent |
| `MANAGE_CHANNELS` | `1 << 4` | Modify Channel and Modify Guild Channel Positions. For a Category change, needed on the channel and on the destination Category |
| `READ_MESSAGE_HISTORY` | `1 << 16` | Public and private archived-thread lists |
| `MANAGE_THREADS` | `1 << 34` | Private archived-thread list, and seeing private threads the bot has not joined. Without it, activity only inside private threads is missed |

Sum: `17179935760`. Add `SEND_MESSAGES` (`1 << 11`, total `17179937808`) only if the archiver posts the optional report. The archiver needs no `MANAGE_ROLES`: it never sends overwrites or `lock_permissions: true`. Bits: [permissions table](https://docs.discord.com/developers/topics/permissions#permissions-bitwise-permission-flags). Endpoint requirements: point 2 and point 3 sources. Thread visibility: [Inherited Permissions (Threads)](https://docs.discord.com/developers/topics/permissions#inherited-permissions-threads).

**Overwrites decide in practice.** Watched channels keep their own permission overwrites, so a private channel that denies `@everyone` `VIEW_CHANNEL` is invisible to the bot unless the bot's role is allowed on that channel. The same holds for an Archive category. The two ways out are a per-channel allow overwrite for the bot's role, or `ADMINISTRATOR`, which bypasses overwrites. Picking one is a decision for the archiver, not a fact of the API.

**Gateway intents: none.** Intents are declared only in the gateway Identify payload ([Gateway Intents](https://docs.discord.com/developers/events/gateway#gateway-intents)), and a REST-only `Http` never identifies. The privileged `MESSAGE_CONTENT` intent governs message `content`, `embeds`, `attachments`, `components` and `poll` "across the APIs" ([Message Content Intent](https://docs.discord.com/developers/events/gateway#message-content-intent)). The archiver reads only ids, timestamps and channel metadata, so it needs no intent toggles in the Developer Portal. The current Create Message docs carry no "connect to the gateway once before sending" rule.

## 6. Rate limits in `Http`

Serenity's [`Ratelimiter`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Ratelimiter.html) is built in and enabled by default: `Http::new` uses `HttpBuilder`, and only `.ratelimiter_disabled(true)` turns it off ([client.rs L54-L167](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L54-L167)). Behaviour ([ratelimiting.rs](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/ratelimiting.rs#L66-L383)):

- **Per-route buckets.** A bucket is keyed by serenity's own `Route` variant plus the major parameter (channel or guild id). Each channel's `.../threads/archived/public` and `PATCH /channels/{id}` therefore get their own bucket. Discord's `X-RateLimit-Bucket` header is ignored, so limits Discord shares across routes are learned only from 429s.
- **Pre-emptive waiting.** It records `x-ratelimit-remaining`, `-limit` and `-reset-after`, and when `remaining` reaches 0 it sleeps until the reset (`pre_hook`).
- **Reactive 429 handling.** On a 429 it sleeps `retry-after` and retries in a loop with **no retry cap** (`perform`, `post_hook`). A global 429 (`x-ratelimit-global`) is handled the same way.
- **No up-front global throttle.** The global limit of 50 requests per second is never throttled in advance ([Global Rate Limit](https://docs.discord.com/developers/topics/rate-limits#global-rate-limit)).
- **No timeout.** The default `reqwest::Client` has none ([client.rs L146-L151](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L146-L151), [L5259-L5267](https://github.com/serenity-rs/serenity/blob/v0.12.5/src/http/client.rs#L5259-L5267)).
- **Visibility.** Rate-limit waits are logged through `tracing` at `debug`. [`Ratelimiter::set_ratelimit_callback`](https://docs.rs/serenity/0.12.5/serenity/http/struct.Ratelimiter.html#method.set_ratelimit_callback) needs a hand-built `Ratelimiter` passed to `HttpBuilder::ratelimiter`, which in turn needs a `reqwest::Client`, so `reqwest = "0.12"` becomes a direct dependency.

**A run touching hundreds of channels.** Take N Watched channels:

- At most about `2 + 2N` GETs: the channel list, the active threads, then archived public, plus archived private for text channels, and only for channels that look inactive (point 2).
- One PATCH per move.
- Sequential `await`s run far below 50 requests per second. If the run is ever made concurrent, cap the requests in flight well under that.
- Each process starts with an empty bucket table, which is harmless at this volume.

Keep one `Http` for the whole run, because buckets live in the instance. Bound the run with `tokio::time::timeout`, so a stuck request or a long `retry-after` cannot overlap the next hourly run.

Discord also bans an IP for a while after **10,000 invalid requests (401, 403, 429) in 10 minutes**; 429s with `X-RateLimit-Scope: shared` do not count ([Invalid Request Limit](https://docs.discord.com/developers/topics/rate-limits#invalid-request-limit-aka-cloudflare-bans)). An hourly run with a revoked token or missing permissions is far from that.

**Unconfirmed.** Discord's real per-route limits for channel moves are not documented: they appear only in response headers.

## 7. Building for `x86_64-unknown-linux-musl`

**Feature set.** Serenity's features are defined in [Cargo.toml L72-L154](https://github.com/serenity-rs/serenity/blob/v0.12.5/Cargo.toml#L72-L154). The defaults pull in `cache`, `client`, `gateway`, `framework` and `standard_framework`, none of which REST-only use needs. The smallest useful set is the combination serenity's CI builds and tests as "no gateway" ([ci.yml L44-L45](https://github.com/serenity-rs/serenity/blob/v0.12.5/.github/workflows/ci.yml#L44-L45)):

```toml
serenity = { version = "=0.12.5", default-features = false, features = ["model", "rustls_backend"] }
```

- `model` implies `builder`, `http` and `utils`. It brings the typed models, `EditChannel`, and the `ChannelId` and `GuildId` helpers.
- Add `chrono` only if you want `Timestamp` backed by chrono instead of `time`.
- Serenity's own `tokio` features include `rt` and `macros` but not `rt-multi-thread`. Use `#[tokio::main(flavor = "current_thread")]`, or enable `rt-multi-thread` in the archiver's own `tokio` dependency.
- Pin the crates.io release. The `next` git branch also calls itself `0.12.5` in lockfiles.

**TLS backends.**

- **`rustls_backend` (recommended)** enables `reqwest/rustls-tls` and `tokio-tungstenite/rustls-tls-webpki-roots`.
  - Serenity declares `reqwest = ">=0.11.22"`, but only the 0.11 and 0.12 lines have a `rustls-tls` feature; 0.13 renamed its features. Cargo therefore resolves `reqwest 0.12.x` (0.12.28 today). A real lockfile shows crates.io `serenity 0.12.5` on `reqwest 0.12.28` next to an unrelated `reqwest 0.13.3` ([R-Slash Cargo.lock](https://github.com/MurrayGroves/R-Slash/blob/7771d156205584393c9acb14dd3ec3c3791e7649/Cargo.lock)).
  - That reqwest uses `rustls 0.23` with the **`ring`** provider and bundled Mozilla roots (`webpki-roots`), so the static binary needs no CA store on the VM. Refresh the roots with `cargo update`, per a maintainer in [serenity#3622](https://github.com/serenity-rs/serenity/issues/3622).
  - The `tokio-tungstenite/...` entry in `rustls_backend` has no `?`, so **`tokio-tungstenite 0.21` and `rustls 0.22` compile even without `gateway`**. The cost is compile time, not behaviour.
- **`native_tls_backend`** uses OpenSSL on Linux, which for a static musl binary means vendoring OpenSSL. Its `reqwest/native-tls` feature exists in 0.13, so Cargo would pick `reqwest 0.13.x`, which serenity's CI never built against: the tag predates `reqwest 0.13.0` (2025-12-30). Avoid it.

**C toolchain.** `ring` compiles C and assembly through the `cc` crate. For `x86_64-unknown-linux-musl`, `cc` looks for `x86_64-linux-musl-gcc`, then `musl-gcc` ([cc-rs src/lib.rs](https://github.com/rust-lang/cc-rs/blob/9d9031c696522ef728fb9a79b67aea82270f1233/src/lib.rs#L5248)). On an Ubuntu x86_64 build host or GitHub runner:

```sh
sudo apt-get install -y musl-tools        # provides musl-gcc
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

`cross` and `cargo-zigbuild` are alternatives. Serenity's MSRV is Rust 1.74 ([Cargo.toml L27](https://github.com/serenity-rs/serenity/blob/v0.12.5/Cargo.toml#L27)).

**Unconfirmed.** No musl build was run while researching, because no Rust toolchain was available. The resolution to `reqwest 0.12.x` is inferred from the feature tables on crates.io and from one third-party lockfile.

## Findings that change the ticket's picture

1. **Serenity's typed positions helpers cannot carry an audit log reason**, although Discord supports one there. Use a raw `Request` (point 3), or the typed `EditChannel` fallback with unconfirmed placement.
2. **Archived-thread paging is broken in 0.12.5** (`before: Option<u64>` against Discord's ISO8601) and query parameters are not URL-encoded. The first page works; later pages need a raw `Request` (point 2).
3. **Channels the bot cannot view are left out of the channel list without any error.** This affects which Watched channels the archiver sees and how full an Archive category looks (points 1, 4, 5).
4. **A full Category has no dedicated error code.** It shows up as `50035` with `CHANNEL_PARENT_MAX_CHANNELS` on `parent_id` (point 4).
5. **Position-change audit log entries merge** for quick successive requests and keep only the first reason. The per-move reason survives on the `CHANNEL_UPDATE` entry that a `parent_id` change creates (point 3).

Keeping a channel's own overwrites while moving it, and giving every move an audit log reason, are both possible. Neither assumption in the ticket is contradicted.
