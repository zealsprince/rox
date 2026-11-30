# Contributing

Fixes, features, workspaces and docs are all welcome.

## Setup

[Building from source](../README.md#building-from-source) in the README has the requirements and commands. `cargo run -- --fresh` runs a debug build against a scratch data directory, away from your real library.

## Before you start

Open a PR straight away for a fix or a small improvement. For anything bigger, open an issue first, or ask in `#rox` on `irc.hivecom.net` ([web chat](https://hivecom.net/chat?channel=rox)). A fork or feature branch is fine, but it won't necessarily become mainline.

## Pull requests

- Target `main`.
- Keep each PR to one logical change. PRs are squash merged, so write the title as the commit message.
- Run `cargo fmt` and `cargo clippy` before pushing. CI runs `cargo fmt --all --check`, `cargo clippy --workspace -- -D warnings` and `cargo test --workspace`, and has to pass.
- Say how you tested it. A UI change means running the app.
- A merge needs one approval and every thread resolved.

## AI

rox is largely written with AI tools. Contribute by hand or with an agent, and review treats both the same.
