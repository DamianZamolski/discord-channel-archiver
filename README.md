# discord-channel-archiver

Keeps one Discord server tidy: once an hour it moves channels nobody writes in into archive categories, and moves them back when someone does. Vocabulary: [`GLOSSARY.md`](GLOSSARY.md).

## Running it

- Config: `~/.config/discord-channel-archiver/config.toml` (or under `$XDG_CONFIG_HOME`); see [`config.example.toml`](config.example.toml).
- Token: the `DISCORD_TOKEN` environment variable only. On the VM the service reads it from `~/.config/discord-channel-archiver/token.env` (one line, `DISCORD_TOKEN=<token>`, mode `600`).
- Archive records: `~/.local/state/discord-channel-archiver/archived.json` (or under `$XDG_STATE_HOME`).

Real runs go only through systemd, manual ones included:

```sh
systemctl --user start discord-channel-archiver.service
```

By hand, run the binary only with `--dry-run`: it prints the plan and moves nothing, writes no records and sends no report. A real run holds `archived.lock` next to the records and stops if another run holds it.

`discord-channel-archiver --version` prints the commit it was built from.

## Deploy

Every push to `main` runs [`ci.yml`](.github/workflows/ci.yml): tests, then a static `x86_64-unknown-linux-musl` build stamped with the 7-character commit SHA, then a deploy over SSH as `archiver` (secrets `DEPLOY_HOST`, `DEPLOY_SSH_KEY`, `DEPLOY_KNOWN_HOSTS`). The deploy uploads the binary as `~/bin/discord-channel-archiver.new`, checks its `--version`, keeps the old one as `discord-channel-archiver.prev` and moves the new one into place. It then installs the units from [`systemd/`](systemd) into `~/.config/systemd/user/`, reloads systemd, enables the hourly timer, and fails unless the timer is enabled and active.

Roll back by hand on the VM: `mv ~/bin/discord-channel-archiver.prev ~/bin/discord-channel-archiver`.

## Exit code and log

- `0`: nothing needs a human. `1`: a failed move, an aborted run, all archive categories full, a channel with incomplete activity data, or a failed report.
- The log goes to stdout (journald). Errors start with `<3>`, warnings with `<4>`:
  `journalctl --user -u discord-channel-archiver -p warning` shows only problems.
- With `report_user_id` set, the bot sends that user a direct message after a run that moved a channel or ended with exit `1`. It attaches `archived.json` whenever the file exists: a copy of the archive records outside the VM.
