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

## Rebuilding the VM

If Oracle only stopped the instance, start it again from the Oracle Cloud Console: the boot volume keeps the binary, the config, the token and the archive records. If the instance or the account is gone, rebuild by hand, in this order:

1. **Provision** a new Ubuntu x86_64 instance as in [Provision the Oracle VM for the archiver](https://github.com/DamianZamolski/discord-channel-archiver/issues/6): a user `archiver` without sudo, `loginctl enable-linger archiver`, and `~/bin`, `~/.config/discord-channel-archiver` and `~/.ssh` owned by `archiver`, mode `700`. Generate a new deploy key pair and authorise its public key for `archiver` only. The old private key exists only in the `DEPLOY_SSH_KEY` secret, so it cannot be reused.
2. **Replace the secrets** `DEPLOY_HOST` (the new public IP) and `DEPLOY_KNOWN_HOSTS` (the new host keys in `known_hosts` format, read from `/etc/ssh` over an authenticated session), and `DEPLOY_SSH_KEY` with the new private key, for example with `gh secret set DEPLOY_HOST`. Then delete the local copy of the private key. The repo is public: keep the address out of issues and code.
3. **Re-run the deploy**: re-run all jobs of the newest `CI` run on `main` (`gh run list --branch main --limit 1`, then `gh run rerun <run-id>`). It installs the binary and the units and starts the hourly timer. Until step 6, every hourly run stops at start, which is harmless.
4. **Fill in the config.** On the VM as `archiver` (log in as `ubuntu`, then `sudo -iu archiver`), copy the template and replace every `0` in it. Re-enter the excluded channels and categories by hand: no copy of the filled-in config is kept anywhere.
   ```sh
   curl -fsSL https://raw.githubusercontent.com/DamianZamolski/discord-channel-archiver/main/config.example.toml \
     -o ~/.config/discord-channel-archiver/config.toml
   nano ~/.config/discord-channel-archiver/config.toml
   ```
5. **Restore the archive records** from the `archived.json` attached to the newest Report DM. Copy it to the VM as `ubuntu` (`scp archived.json ubuntu@<vm>:/tmp/`), then as `archiver`:
   ```sh
   mkdir -p ~/.local/state/discord-channel-archiver
   cp /tmp/archived.json ~/.local/state/discord-channel-archiver/
   ```
   Delete `/tmp/archived.json` afterwards. If no Report was ever sent, skip this step: a missing file counts as no records.
6. **Write `token.env` last**, with the token from the password manager. The timer is already live, so the next hourly run is a real one.
   ```sh
   umask 077
   read -rsp 'Bot token: ' t; echo
   printf 'DISCORD_TOKEN=%s\n' "$t" > ~/.config/discord-channel-archiver/token.env; unset t
   ```

Deploys never touch `config.toml`, `token.env` or the archive records.
