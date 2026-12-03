#!/usr/bin/env python3
"""Throwaway probe for "Confirm channel move behaviour on a test server" (#14).

Run it against a TEST server only. It creates its own channels (about 60, all
named probe-14-*), checks how Discord handles archive moves, writes a Markdown
report to probe-14-report.md in the current directory and deletes every
channel it created.

    python channel_moves.py <test-server-id>

The bot token is read from DISCORD_TOKEN, or asked for without echo.
Python 3.9+, standard library only. This branch is never merged.
"""
import getpass
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone

API = "https://discord.com/api/v10"
UA = "DiscordBot (https://github.com/DamianZamolski/discord-channel-archiver, probe-14)"
ADMINISTRATOR = 1 << 3
ADD_REACTIONS, VIEW_CHANNEL, SEND_MESSAGES = 1 << 6, 1 << 10, 1 << 11
EMBED_LINKS, ATTACH_FILES = 1 << 14, 1 << 15
TEXT, VOICE, CATEGORY, NEWS, PRIVATE_THREAD = 0, 2, 4, 5, 12
CHANNEL_UPDATE = 11
GUILD_CHANNEL_LIMIT, CHANNELS_NEEDED = 500, 62
TAG = "probe-14"
REASON = "probe-14: archive move test"
REPORT = "probe-14-report.md"

TOKEN = GUILD = None
created = []  # channel ids, in creation order
results = []  # (check, verdict, evidence)


def call(method, path, body=None, reason=None):
    """One API request: (status, parsed body or None). Waits out 429s."""
    while True:
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(API + path, data=data, method=method)
        req.add_header("Authorization", "Bot " + TOKEN)
        req.add_header("User-Agent", UA)
        if body is not None:
            req.add_header("Content-Type", "application/json")
        if reason:
            req.add_header("X-Audit-Log-Reason", urllib.parse.quote(reason))
        try:
            with urllib.request.urlopen(req, timeout=30) as resp:
                status, headers, raw = resp.status, resp.headers, resp.read()
        except urllib.error.HTTPError as err:
            status, headers, raw = err.code, err.headers, err.read()
        try:
            parsed = json.loads(raw) if raw else None
        except ValueError:
            parsed = raw.decode(errors="replace")[:500]
        if status != 429:
            return status, parsed
        wait = parsed.get("retry_after") if isinstance(parsed, dict) else None
        time.sleep(float(wait or headers.get("Retry-After") or 1) + 0.25)


def must(status, data, what):
    if status >= 300:
        raise RuntimeError(f"{what}: HTTP {status} {json.dumps(data)}")
    return data


def check(name, passed, evidence):
    verdict = {True: "PASS", False: "FAIL"}[bool(passed)]
    results.append((name, verdict, evidence))
    print(f"{verdict}  {name}")


def overwrite(target_id, kind, allow=0, deny=0):
    return {"id": target_id, "type": kind, "allow": str(allow), "deny": str(deny)}


def overwrites(channel):
    return sorted([o["id"], int(o["type"]), o["allow"], o["deny"]] for o in channel["permission_overwrites"])


def create(name, kind, parent_id=None, own_overwrites=None):
    body = {"name": name, "type": kind}
    if parent_id:
        body["parent_id"] = parent_id
    if own_overwrites is not None:
        body["permission_overwrites"] = own_overwrites
    channel = must(*call("POST", f"/guilds/{GUILD}/channels", body, f"{TAG} setup"), f"create {name}")
    created.append(channel["id"])
    return channel


def channels():
    return {c["id"]: c for c in must(*call("GET", f"/guilds/{GUILD}/channels"), "list channels")}


def text_children(chs, parent_id):
    """Text-like children of a category in sidebar order: position, then id."""
    kids = [c for c in chs.values() if c.get("parent_id") == parent_id and c["type"] in (TEXT, NEWS)]
    return sorted(kids, key=lambda c: (c["position"], int(c["id"])))


def layout(chs, parent_id):
    kids = [c for c in chs.values() if c.get("parent_id") == parent_id]
    return [f"{c['name']} type={c['type']} position={c['position']}"
            for c in sorted(kids, key=lambda c: (c["type"] == VOICE, c["position"], int(c["id"])))]


def end_position(chs, parent_id):
    return max((c["position"] for c in text_children(chs, parent_id)), default=-1) + 1


def move(channel_id, parent_id, position, lock, reason=REASON):
    """The archiver's move: Modify Guild Channel Positions with one entry."""
    entry = {"id": channel_id, "parent_id": parent_id, "position": position, "lock_permissions": lock}
    return call("PATCH", f"/guilds/{GUILD}/channels", [entry], reason)


def error_shape(status, data):
    """Status, top-level code and inner error codes, ignoring the field paths."""
    codes = []

    def walk(node):
        if isinstance(node, dict):
            for key, value in node.items():
                if key == "_errors":
                    codes.extend(e.get("code") for e in value)
                else:
                    walk(value)

    if not isinstance(data, dict):
        return [status, None, []]
    walk(data.get("errors"))
    return [status, data.get("code"), sorted(codes)]


def probe():
    me = must(*call("GET", "/users/@me"), "current user")
    guilds = must(*call("GET", "/users/@me/guilds"), "current user's servers")
    guild = next((g for g in guilds if g["id"] == GUILD), None)
    if guild is None:
        raise SystemExit("The bot is not on that server: check the server id.")
    admin = bool(int(guild["permissions"]) & ADMINISTRATOR)
    check("Bot holds ADMINISTRATOR (permissions from GET /users/@me/guilds)", admin,
          {"bot": me["username"], "permissions": guild["permissions"]})
    if not admin:
        raise SystemExit("Grant Administrator to the bot's role on the test server, then run again.")
    if len(channels()) + CHANNELS_NEEDED > GUILD_CHANNEL_LIMIT:
        raise SystemExit(f"The test server needs {CHANNELS_NEEDED} free channel slots.")

    # 1-3: a move into another category keeps the channel's own overwrites and lands at the end.
    print("Creating channels for the move checks...")
    origin = create(f"{TAG}-origin", CATEGORY, own_overwrites=[overwrite(GUILD, 0, deny=ADD_REACTIONS)])
    target = create(f"{TAG}-target", CATEGORY, own_overwrites=[overwrite(GUILD, 0, deny=ATTACH_FILES)])
    for i in range(1, 4):
        create(f"{TAG}-target-{i}", TEXT, target["id"])
    create(f"{TAG}-target-voice", VOICE, target["id"])
    own = [overwrite(GUILD, 0, deny=VIEW_CHANNEL), overwrite(me["id"], 1, allow=SEND_MESSAGES | EMBED_LINKS)]
    keep = create(f"{TAG}-keep", TEXT, origin["id"], own)
    lock = create(f"{TAG}-lock", TEXT, origin["id"], own)

    before = channels()
    end = end_position(before, target["id"])
    status, body = move(keep["id"], target["id"], end, False)
    after = channels()
    kept = after[keep["id"]]
    check("A move that changes only parent_id keeps the channel's own overwrites",
          status == 204 and kept["parent_id"] == target["id"]
          and overwrites(kept) == overwrites(keep) != overwrites(target),
          {"request": {"parent_id": "<target>", "position": end, "lock_permissions": False},
           "status": status, "body": body, "parent_is_target": kept["parent_id"] == target["id"],
           "overwrites_before": overwrites(keep), "overwrites_after": overwrites(kept),
           "target_category_overwrites": overwrites(target)})
    check("position = max text position in the target + 1 lands the channel at the end",
          text_children(after, target["id"])[-1]["id"] == keep["id"],
          {"position_sent": end, "target_before": layout(before, target["id"]),
           "target_after": layout(after, target["id"])})

    chs = channels()
    status_lock, body_lock = move(lock["id"], target["id"], end_position(chs, target["id"]), True,
                                  REASON + " (lock_permissions true)")
    locked = channels()[lock["id"]]
    check("lock_permissions false keeps own overwrites; true (control) syncs them to the target",
          overwrites(kept) == overwrites(keep) and overwrites(locked) == overwrites(target),
          {"false_overwrites_after": overwrites(kept), "true_status": status_lock, "true_body": body_lock,
           "true_overwrites_before": overwrites(lock), "true_overwrites_after": overwrites(locked),
           "target_category_overwrites": overwrites(target)})

    # 6: the move's audit log reason shows on its CHANNEL_UPDATE entry.
    entries = []
    for _ in range(5):
        log = must(*call("GET", f"/guilds/{GUILD}/audit-logs?action_type={CHANNEL_UPDATE}&limit=50"), "audit log")
        entries = [e for e in log["audit_log_entries"] if e.get("target_id") == keep["id"]]
        if entries:
            break
        time.sleep(2)
    check("The move's audit log reason shows on its CHANNEL_UPDATE entry",
          any(e.get("reason") == REASON and e.get("user_id") == me["id"] for e in entries),
          {"reason_sent": REASON, "entries_for_moved_channel": [
              {"action_type": e.get("action_type"), "reason": e.get("reason"),
               "by_bot": e.get("user_id") == me["id"], "changes": e.get("changes")} for e in entries]})

    # 4: a move into a full category fails like a channel creation does.
    print("Filling a category with 50 channels (this takes a while)...")
    full = create(f"{TAG}-full", CATEGORY)
    for i in range(50):
        create(f"{TAG}-fill-{i:02}", TEXT, full["id"])
    status_create, body_create = call("POST", f"/guilds/{GUILD}/channels",
                                      {"name": f"{TAG}-fill-50", "type": TEXT, "parent_id": full["id"]},
                                      f"{TAG} setup")
    if status_create < 300:
        created.append(body_create["id"])
    mover = create(f"{TAG}-mover", TEXT, origin["id"])
    status_move, body_move = move(mover["id"], full["id"], end_position(channels(), full["id"]), False)
    status_edit, body_edit = call("PATCH", f"/channels/{mover['id']}", {"parent_id": full["id"]}, REASON)
    mover_parent = must(*call("GET", f"/channels/{mover['id']}"), "get mover")["parent_id"]
    shapes = [error_shape(status_create, body_create), error_shape(status_move, body_move),
              error_shape(status_edit, body_edit)]
    check("A move into a full category fails with the same error shape as channel creation",
          shapes[0] == shapes[1] and shapes[0][0] == 400 and "CHANNEL_PARENT_MAX_CHANNELS" in shapes[0][2]
          and mover_parent == origin["id"],
          {"shapes_status_code_inner": {"create_51st": shapes[0], "positions_patch_move": shapes[1],
                                        "modify_channel_fallback": shapes[2]},
           "create_body": body_create, "positions_patch_body": body_move, "modify_channel_body": body_edit,
           "mover_still_in_origin": mover_parent == origin["id"]})

    # 5: active-thread listing includes a private thread the bot has not joined.
    print("Checking the private thread listing...")
    host = create(f"{TAG}-threads", TEXT, origin["id"])
    thread = must(*call("POST", f"/channels/{host['id']}/threads",
                        {"name": f"{TAG}-private", "type": PRIVATE_THREAD, "invitable": False},
                        f"{TAG} setup"), "create private thread")
    must(*call("DELETE", f"/channels/{thread['id']}/thread-members/@me"), "leave private thread")
    status_member, _ = call("GET", f"/channels/{thread['id']}/thread-members/{me['id']}")
    active = must(*call("GET", f"/guilds/{GUILD}/threads/active"), "active threads")
    listed = [t for t in active["threads"] if t["id"] == thread["id"]]
    joined = any(m.get("id") == thread["id"] for m in active.get("members", []))
    check("Active-thread listing includes a private thread the bot has not joined (under ADMINISTRATOR)",
          listed and status_member == 404 and not joined,
          {"method": "the bot created the private thread, then left it",
           "bot_membership_lookup_status": status_member, "listed": bool(listed),
           "listed_type": listed[0]["type"] if listed else None,
           "listed_last_message_id_present": "last_message_id" in listed[0] if listed else None,
           "in_members_array": joined})


def cleanup():
    if created:
        print(f"Deleting the {len(created)} channels the probe created...")
    left = []
    for channel_id in reversed(created):
        status, _ = call("DELETE", f"/channels/{channel_id}", reason=f"{TAG} cleanup")
        if status >= 300 and status != 404:
            left.append(channel_id)
    return left


def write_report(error, left):
    lines = ["# Probe report: channel moves", "",
             f"Run {datetime.now(timezone.utc):%Y-%m-%d %H:%M} UTC on a test server, Discord API v10, "
             "`probe/channel_moves.py` on branch `probe/channel-moves`.", "",
             "| Check | Result |", "|---|---|"]
    lines += [f"| {name} | {verdict} |" for name, verdict, _ in results]
    if error:
        lines += ["", f"**Stopped early:** `{error}`"]
    lines += ["", "Cleanup: " + ("every probe channel deleted." if not left else "left behind: " + ", ".join(left))]
    for name, verdict, evidence in results:
        lines += ["", f"## {verdict}: {name}", "", "```json", json.dumps(evidence, indent=2), "```"]
    with open(REPORT, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")


def main():
    global TOKEN, GUILD
    if len(sys.argv) != 2 or not sys.argv[1].isdigit():
        raise SystemExit(__doc__)
    GUILD = sys.argv[1]
    TOKEN = (os.environ.get("DISCORD_TOKEN") or getpass.getpass("Bot token (input hidden): ")).strip()
    error = None
    try:
        probe()
    except BaseException as e:  # report what was learnt, then still clean up
        error = f"{type(e).__name__}: {e}"
    left = cleanup()
    write_report(error, left)
    print(f"\nReport written to {os.path.abspath(REPORT)}")
    if error:
        print("Stopped early: " + error)
    sys.exit(1 if error or left or any(v == "FAIL" for _, v, _ in results) else 0)


if __name__ == "__main__":
    main()
