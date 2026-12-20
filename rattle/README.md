# craft-bridge Rattle core

Pure decision core for craft-bridge, built with the Rattle toolchain (`rattle build --unproved`).
No I/O, clock, environment or network: the CLI, plugin and tests call the same decisions.

## Decisions

- `auth-shape VALUE` — parse an `--auth` override (`auto|token|key|frame|challenge|none`) into a canonical shape label.
- `candidates SHAPE` — ordered auth shapes to try for a live connection (`AuthShape::candidates`).
- `needs-token SHAPE FORCED` — whether a token must be found before connecting (`resolve_session`).
- `classify-error MESSAGE` — map a failed reply to `unauthorized`, `unknown-method` or `app`.
- `is-auth-error MESSAGE` / `is-unknown-method MESSAGE` — the two predicates behind the mapping.
- `challenge-message LABEL ROLE CLIENT SERVER` — the exact HMAC-SHA256 challenge message.
- `clean-token RAW` — trim whitespace and optional quotes from a token file/env value.
- `run-api API` / `run-api-fallback API CLASS` — `command.run` / `engine.execute` dispatch and fallback.
- `looks-like-base64 TEXT` — base64 PNG payload detection (magic plus length).
- `version-from-filename NAME FILE` — AppImage version parsing.
- `selftest` — in-binary vectors, identical in the Rust twin.

## Layout

- `core/src/agent_policy.rt` — pure functions (Rattle's Rust dialect).
- `core/src/main.rt` — CLI/self-test.
- `twin/src/policy.rs` — the pure-Rust twin; `src/lib.rs` includes this file via `#[path]`.
- `twin/src/main.rs` — the twin CLI.
- `vectors/policy-v1.tsv` — golden rows: `args<TAB>exit<TAB>stdout` (`\n` escapes).
- `build.sh` — builds static x86-64 with `--unproved`; `RATTLE_HOME` defaults to
  `~/.local/share/rattle-toolchain/rattle-main/rattle`.
- `check.sh` — builds both, runs selftest, golden vectors, the differential sweep and the
  Rust differential tests.

## Run

```sh
./rattle/check.sh
```

The core is built without proofs (`--unproved`) and claims no proof. The Rust twin is the
oracle; `check.sh` requires `PASS: rattle binary and Rust twin agree`.

## Non-ASCII

The CLI rejects non-ASCII arguments with `ERR non_ascii` so `trim` and `to_ascii_lowercase`
agree between the Rattle core and the Rust twin on the whole wire domain. The library's
public functions keep the original Rust behavior for callers that pass Unicode.
