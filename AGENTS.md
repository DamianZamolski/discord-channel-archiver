# discord-channel-archiver

## Agent skills

### Issue tracker

Issues are tracked in this repo's GitHub Issues via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Canonical names, unchanged. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

### Git workflow

All work lands directly on `main`. This overrides any default to branch, open a pull request, or not push to `main`, including in `/wayfinder` and every skill it calls.

- Never open a pull request. Never push a branch other than `main`: that includes `research/<name>` and `prototype/<name>` branches, so commit research findings and prototypes to `main` too.
- Commit, then `git push origin HEAD:main`. In a worktree, commit there and push the same way.
- Before pushing a change to Rust code, run `cargo test --locked` and push only if it passes. Docs-only changes need no test run.
