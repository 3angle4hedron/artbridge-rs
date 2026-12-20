# Changelog

## Unreleased

- Rattle pure decision core (`rattle/core/src/agent_policy.rt`) for `--auth` parsing, auth-shape
  candidate order, token requirement, error classification, run-API fallback, challenge message,
  token cleaning, base64 detection and AppImage version parsing; Rust twin in `rattle/twin/`
  shared with `src/lib.rs` via `#[path]`, golden vectors, differential sweep and `rattle/check.sh`.
- `tests/rattle_policy.rs`: golden-vector, randomized differential and library-vs-policy checks.

## v0.1.0 — 2026-12-18

- `craft-bridge` CLI: `apps`, `open`, `call`, `methods`, `run`, `shot`, `cli`.
- 19-app adapter table with auth shape, token source, port env, roots, run API, CLI verbs.
- Auth shapes: per-request top-level `token`/`key`, connection `auth` frame, HMAC-SHA256
  `auth.challenge` handshake with server-proof verification, none; auto-fallback for unknown.
- Token discovery: explicit, env, bridge state, bridge cache, app token files (runtime dir,
  TMPDIR, control.json, settings dir, control-key glob, env file); generated tokens 0600.
- AppImage extraction cache and headless `-cli` wrapper.
- Hermes plugin `rustadobe`: `/adobe`, `hermes rustadobe`, dashboard routes `apps`, `methods`,
  `call`, `open`.
- Skill `creative/rust-adobe` describing all 19 apps and guardrails.
- Tests: 33 unit + 13 mock-server integration; gated real probe (Xvfb :97, texturecraft).
