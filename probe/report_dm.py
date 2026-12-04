#!/usr/bin/env python3
"""Throwaway probe for "Implement the Discord side and the CLI" (#9).

Checks that the bot, which only ever talks REST and has never identified with
the gateway, can send the report as a direct message. It makes the two
requests the archiver makes: open a DM with one user (POST /users/@me/channels)
and send one message there (POST /channels/{id}/messages). The result goes to
stdout and to probe-9-report.md in the current directory.

    python report_dm.py <your-user-id>

The bot token is read from DISCORD_TOKEN, or asked for without echo.
Python 3.9+, standard library only. This branch is never merged.
"""
import getpass
import json
import os
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone

API = "https://discord.com/api/v10"
UA = "DiscordBot (https://github.com/DamianZamolski/discord-channel-archiver, probe-9)"


def call(token, method, path, body=None):
    """One API request: (status, parsed body or None)."""
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(API + path, data=data, method=method)
    req.add_header("Authorization", "Bot " + token)
    req.add_header("User-Agent", UA)
    if body is not None:
        req.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            status, raw = resp.status, resp.read()
    except urllib.error.HTTPError as err:
        status, raw = err.code, err.read()
    try:
        return status, json.loads(raw) if raw else None
    except ValueError:
        return status, raw.decode(errors="replace")[:500]


def main():
    if len(sys.argv) != 2 or not sys.argv[1].isdigit():
        sys.exit("usage: python report_dm.py <your-user-id>")
    user_id = sys.argv[1]
    token = os.environ.get("DISCORD_TOKEN") or getpass.getpass("Bot token (not echoed): ")
    token = token.strip()
    if token.startswith("Bot "):
        token = token[4:]

    me_status, me = call(token, "GET", "/users/@me")
    dm_status, dm = call(token, "POST", "/users/@me/channels", {"recipient_id": user_id})
    send_status, sent = None, None
    if dm_status == 200 and isinstance(dm, dict):
        content = "probe-9: a test report from Channel Archiver. Nothing moved; safe to ignore."
        send_status, sent = call(token, "POST", f"/channels/{dm['id']}/messages", {"content": content})

    passed = dm_status == 200 and send_status == 200
    bot = me.get("username") if isinstance(me, dict) else None
    # Only statuses and Discord's error bodies: no token, no user or channel ids.
    errors = {
        "get_me": None if me_status == 200 else me,
        "create_dm": None if dm_status == 200 else dm,
        "send_message": None if send_status in (200, None) else sent,
    }
    lines = [
        "# Probe report: report DM",
        "",
        f"Run {datetime.now(timezone.utc):%Y-%m-%d %H:%M} UTC, Discord API v10, `probe/report_dm.py` on branch `probe/report-dm`.",
        "",
        "| Check | Result |",
        "|---|---|",
        f"| A REST-only bot can open a DM and send the report there | {'PASS' if passed else 'FAIL'} |",
        "",
        "```json",
        json.dumps(
            {
                "bot": bot,
                "get_me_status": me_status,
                "create_dm_status": dm_status,
                "send_message_status": send_status,
                "errors": errors,
            },
            indent=2,
        ),
        "```",
    ]
    report = "\n".join(lines) + "\n"
    print(report)
    with open("probe-9-report.md", "w", encoding="utf-8") as f:
        f.write(report)
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
