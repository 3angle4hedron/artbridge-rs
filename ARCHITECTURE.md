# Architecture

```
craft-bridge (bin)
  ├─ apps.rs      19-app adapter table (auth shape, token source, port env, roots, run API)
  ├─ auth.rs      HMAC-SHA256 challenge proofs, 0600 token files, token discovery
  ├─ protocol.rs  JSON-lines encode/parse, typed error mapping
  ├─ client.rs    loopback-only TCP client, per-shape handshake, fallback order
  ├─ launch.rs    AppImage extraction, open (window + --control + token), -cli wrapper
  ├─ state.rs     ~/.cache/craft-bridge/state/<app>.json
  ├─ policy.rs    pure decisions (Rust twin of rattle/core/src/agent_policy.rt)
  └─ main.rs      clap CLI: apps | open | call | methods | run | shot | cli
```

The pure decisions — `--auth` parsing, auth-shape candidate order, token requirement, error
classification, run-API fallback, challenge message, token cleaning, base64 detection and
AppImage version parsing — live in `rattle/core/src/agent_policy.rt` with a Rust twin in
`rattle/twin/src/policy.rs`. `src/lib.rs` includes that twin via `#[path]`, so the CLI and
the Rattle core share one spec; `rattle/check.sh` pins it with golden vectors and a
differential sweep.

## Data flow

`call` / `methods` / `run` / `shot`:

1. `find_app(name)` resolves an app or alias (`cad` → cadcraft).
2. `resolve_port`: `--port` → state file → `<APP>_CONTROL_PORT` (last `host:port` segment) →
   table default (4600 + index).
3. `discover_token`: `--token`/`--token-file` → env → state token file → bridge cache
   `<cache>/tokens/<app>-<port>.token` → app token file (runtime dir, TMPDIR, config JSON,
   settings dir, `control-key.*` glob, `*_CONTROL_TOKEN_FILE`).
4. `Client::connect_auto`: pre-flight TCP connect (clear "is the app open?" error), then each
   candidate shape on a fresh connection:
   - `Challenge`: `auth.challenge` with a 16-byte random nonce, verify `serverProof`
     (constant-time), send `auth {proof}`, require `ok` and not `authenticated:false`.
   - `AuthFrame`: `{"id":0,"method":"auth","params":{"token":…}}`, require `ok`.
   - `TopLevelToken{field}`: no handshake; the token is added to every request line.
   - `None`: no handshake; for `Unknown` apps a `ping` proves the connection answers.
5. `request(method, params)`: write one line, read lines until the matching `id` is seen (stale
   ids skipped, blank lines ignored, 32 MiB cap, timeout mapped to `Timeout`), map `ok:false`
   to `Unauthorized` / `UnknownMethod` / `App { message, state }`.
6. Output: bare result (string printed raw, object pretty JSON) or `--json` envelope.

`open`:

1. Refuse apps without `--control` (craft-anything).
2. Extract `<app>-<ver>.AppImage` into `<cache>/apps/<app>-<ver>/squashfs-root` via
   `--appimage-extract` (0.5 s; cached afterwards).
3. Token strategy:
   - `--token-file`/`--token` explicit, else
   - app has `--control-token-file` or an env token: generate 32 random bytes (64 hex), write
     `<cache>/tokens/<app>-<port>.token` 0600, pass the flag and/or env, else
   - app-managed: no token yet; read the app's file after launch.
4. Args: `--control <port>`, optional `--control-token-file <path>`, optional roots
   (`--automation-read-root` / `--automation-write-root`, or texture `--read-root/--write-root`),
   then extra args. Env: `APPDIR`, `DISPLAY` if given, token env vars, `TMPDIR` for texture.
5. Spawn with `process_group(0)`, stdout/stderr appended to `<cache>/logs/<app>-<port>.log`.
6. Save state, then poll (default 15 s) until the token is known and the port accepts TCP
   connections; return JSON with `ready`, `pid`, `token_file`, `token_source`, `warnings`.

`cli`: ensure extracted, exec `usr/bin/<app>-cli <args>` with inherited stdio, propagate exit
code. `methods` falls back to `-cli commands` when no control port is open.

## Design choices

- **Std-only networking**: `std::net::TcpStream` + `BufReader`, no async runtime. One request
  at a time matches the protocol (one writer per window).
- **No `rand`**: `/dev/urandom` for nonces and tokens.
- **No `libc`**: `process_group(0)` detaches the window without unsafe.
- **Table is static**: 19 entries, `Copy` fields, no config file to drift. Version-specific
  behaviour lives in `notes` and the research report; `--auth` overrides the table when a new
  release changes its handshake.
- **Loopback only**: the connect address is `format!("127.0.0.1:{port}")`; no host parameter.
- **Token secrecy**: file contents never appear in `open`/`call` output; state stores the
  token *path*, not the token.
