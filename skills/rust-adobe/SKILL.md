---
name: rust-adobe
description: Use when working with the RUST ADOBE (ArtCraft) suite of 19 apps (Cad, Photo, Texture, Word, Pdf, Film, Ani, Fig, Grid, Deck, Design, Effect, Light, Mail, Material, Solid, Sound, Vector, Craft Anything): inventory, live-window control calls, methods, screenshots, or headless -cli runs through craft-bridge.
version: 1.0.0
author: craft-bridge contributors
license: MIT OR Apache-2.0
metadata:
  hermes:
    tags: [rust-adobe, artcraft, cadcraft, photocraft, texturecraft, wordcraft, pdfcraft, filmcraft, control-protocol, json-lines, hermes-plugin]
    related_skills: [craft-suite, artcraft-cli-automation, imgrid]
---

# RUST ADOBE (ArtCraft) — 19 apps through `craft-bridge`

The RUST ADOBE suite installs as AppImages under `~/Projects/AI/RUST ADOBE/<Name>/`
(`~/Desktop/AI/RUST ADOBE` is checked if the first is missing). Each AppImage holds two
binaries: `usr/bin/<app>` (egui window) and `usr/bin/<app>-cli` (headless engine).

`craft-bridge` (repo `craft-bridge-rs`, MIT OR Apache-2.0) is the only approved way to drive
them. It owns the per-app auth table, finds or writes tokens, connects to `127.0.0.1:<port>`
only, and wraps the headless CLI. **Never drive these apps with GUI automation, xdotool, or
screen coordinates.** Use the bridge or the control protocol.

```sh
craft-bridge apps                     # inventory: version, path, control, auth shape
craft-bridge open texturecraft --port 4616 --display :97
craft-bridge call texturecraft ping   # -> pong
craft-bridge methods cadcraft         # control.methods (27) / engine.commands (544)
craft-bridge run cadcraft new --args '{"metric": true}'
craft-bridge shot texturecraft --out /tmp/shot.png
craft-bridge cli pdfcraft -- info doc.pdf
```

Plugin surfaces: slash `/adobe ...`, `hermes rustadobe ...`, HTTP
`GET /api/plugins/rustadobe/apps`, `GET /api/plugins/rustadobe/methods?app=NAME`,
`POST /api/plugins/rustadobe/call {app, method, params}`, `POST /api/plugins/rustadobe/open {app}`.

## Which path to use

- **File work → `craft-bridge cli <app> -- <args>`** (headless `<app>-cli`). No display, no
  window, reliable. Same engine as the GUI. This is the default for convert/render/export/batch.
- **Live window → `open` + `call` / `run` / `shot`**. `--control` needs a display (X11/Wayland);
  under Xvfb it works with llvmpipe, though `ui.screenshot` can time out when no frame is
  presented (PhotoCraft). Only use it when the user wants to watch or drive the UI.
- `craft-anything` has **no control port**. Headless only: `craft-bridge cli craft-anything -- commands`.

## The 19 apps

| app | default port | control auth | token source | run API | notes |
|---|---|---|---|---|---|
| anicraft | 4600 | challenge (fallback) | `~/.config/anicraft/control.json` field `token`, env `ANICRAFT_CONTROL_TOKEN` | command.run / engine.execute | anim render, gif/apng/webp |
| cadcraft | 4601 | per-request `token` | `$XDG_RUNTIME_DIR/cadcraft-control-<port>.token` (app writes) | engine.execute | `control.methods`=27, `engine.commands`=544, `cmdline.input`; screenshot returns a path |
| craft-anything | — | none (no control) | — | — | CLI + MCP only, no `--control` |
| deckcraft | 4603 | challenge | env `DECKCRAFT_CONTROL_TOKEN` (bridge-generated) | engine.execute\|command.run | framework auth |
| designcraft | 4604 | challenge | env `DESIGNCRAFT_CONTROL_TOKEN` | engine.execute\|command.run | `--help` treated as a file |
| effectcraft | 4605 | challenge | env `EFFECTCRAFT_CONTROL_TOKEN` | engine.execute\|command.run | `--help` rejected |
| figcraft | 4606 | per-request `token` | `~/.config/figcraft/control/<port>.token` / env `FIGCRAFT_CONTROL_TOKEN` | engine.execute\|command.run | token >= 32 chars |
| filmcraft | 4607 | per-request `token` (env only) | `FILMCRAFT_CONTROL_TOKEN` (64 hex) or `FILMCRAFT_CONTROL_TOKEN_FILE` | engine.execute | no `ping`, no `control.methods`; no token = no listener |
| gridcraft | 4608 | challenge | env `GRIDCRAFT_CONTROL_TOKEN` | engine.execute\|command.run | `--help` launches GUI |
| lightcraft | 4609 | **none** | — | engine.execute\|command.run | no auth on `--control`; only enable when needed |
| mailcraft | 4610 | per-request `key` | `~/.config/mailcraft/control-key.*` (**unprobed**) | engine.execute\|command.run | field is `key`, not `token` |
| materialcraft | 4611 | challenge | env `MATERIALCRAFT_CONTROL_TOKEN` (64 hex) | engine.execute\|command.run | materials (.sbs) |
| pdfcraft | 4612 | challenge | `--control-token-file` / env `PDFCRAFT_CONTROL_TOKEN(_FILE)` | engine.execute\|command.run | 13 CLI verbs; port 0 = free port |
| photocraft | 4613 | challenge (HMAC verified) | `--control-token-file` / env `PHOTOCRAFT_CONTROL_TOKEN(_FILE)` | engine.execute | 1041 commands; `ping` is not a method; screenshot needs a presented frame |
| solidcraft | 4614 | **unknown** (auto-tries all) | none known | engine.execute\|command.run | auth not probed; bridge tries challenge → frame → token → none |
| soundcraft | 4615 | unknown (auto-tries all) | token file from `SOUNDCRAFT_CONTROL_TOKEN_FILE` | engine.execute\|command.run | port may be `host:port` |
| texturecraft | 4616 | connection `auth` frame | `$TMPDIR/texturecraft-control-<port>.token` (app writes) | command.run `{id, params}` | `command.list` (251), `command.run`, `ui.inspect`, `ui.screenshot` (base64, verified PNG) |
| vectorcraft | 4617 | challenge | `--control-token-file` / env `VECTORCRAFT_CONTROL_TOKEN(_FILE)` | engine.execute\|command.run | automation roots |
| wordcraft | 4618 | challenge | `--control-token-file` / `~/.config/wordcraft/control-key.local-<port>` | engine.execute\|command.run | |

Auth shapes the bridge implements:

1. **Per-request top-level token** — every line carries `"token"` (or `"key"` for mailcraft).
2. **Connection `auth` frame** — first frame `{"id":0,"method":"auth","params":{"token":"…"}}`,
   reply `{"id":0,"ok":true}` with no `result` (texturecraft).
3. **Challenge + HMAC-SHA256** — `auth.challenge {clientNonce}` → `{serverNonce, serverProof}`;
   verify `serverProof == HMAC-SHA256(token_ascii, "<label> server\n<cn>\n<sn>")`; then
   `auth {proof}` with the `client` label; reply `{authenticated:true}`. Label default is
   `<app>-control-v1` (verified for photocraft).
4. **None** — lightcraft.

The bridge falls back through the other shapes when the first fails, except for apps whose
shape is documented and whose token is missing (it errors clearly). `--auth auto|token|key|frame|challenge|none`
forces one.

## Commands

```sh
craft-bridge apps [--json]
craft-bridge open <app> [--port N] [--display :97] [--read-root DIR] [--write-root DIR] \
                       [--token-file PATH] [--token HEX] [--wait SECS] [-- extra app args]
craft-bridge call <app> <method> [--params JSON] [--port N] [--token-file PATH] [--auth SHAPE] [--json]
craft-bridge methods <app>          # control.methods | command.list | engine.commands | -cli commands
craft-bridge run <app> <command-id> [--args JSON]
craft-bridge shot <app> --out FILE.png
craft-bridge cli <app> -- <args...> # headless <app>-cli
```

`open` behaviour per auth shape:
- apps with `--control-token-file`: bridge generates a 64-hex token, writes
  `~/.cache/craft-bridge/tokens/<app>-<port>.token` (0600), passes the flag (and env).
- apps with env tokens (film, material, deck, …): same file, exports `<APP>_CONTROL_TOKEN`.
- app-managed tokens (cad runtime, texture TMPDIR, ani control.json, word/fig config, mail key):
  launches, then waits for the app to write the file and records it in
  `~/.cache/craft-bridge/state/<app>.json`.
- `--read-root/--write-root` become `--automation-read-root/--automation-write-root`
  (texturecraft: `--read-root/--write-root`). Apps without documented root flags ignore them.

`call` resolves the port as `--port` → state file → `<APP>_CONTROL_PORT` → table default, and
the token as `--token` → `--token-file` → `<APP>_CONTROL_TOKEN` → state → bridge cache →
app token file.

## Guardrails (mandatory)

- **Loopback only.** `127.0.0.1` explicit; never tunnel or expose a control port.
- **Token files 0600**, never `--control-token` on the command line (argv is world-visible),
  never print tokens in chat, logs, commits or reports.
- **One control window per app port**; one writer at a time (the server allows 16 connections,
  replies in order, 60 s reply timeout, 10 s auth deadline). Don't blast parallel commands at
  one window.
- **Confine files:** pass `--read-root` / `--write-root` and keep paths inside the project
  directory; the apps refuse host paths when roots are set.
- **Re-read state:** no greeting on connect; methods differ per app and release. Check
  `craft-bridge methods <app>` before guessing. Unknown method errors name the method.
- **Version drift:** the table was verified against anicraft 0.3.0 … wordcraft 0.21.0 (Dec
  2026). FilmCraft 0.21.1 proves the protocol changes between releases: prefer `craft-bridge apps`
  and `methods` over assumptions from the repo docs.
- **No GUI automation.** If the bridge lacks a method, use `cli`, then report the gap.

## Verified probe (texturecraft 0.7.3, Xvfb :97)

```sh
TMPDIR=/tmp/probe craft-bridge open texturecraft --port 4630 --display :97 \
  --read-root /tmp/probe --write-root /tmp/probe
craft-bridge call texturecraft ping          # pong
craft-bridge methods texturecraft            # command.list (251 entries)
craft-bridge run texturecraft project.inspect
craft-bridge shot texturecraft --out /tmp/probe/shot.png   # 1600x1000 PNG, 474982 bytes
```

CadCraft 0.21.0 on `:97` (port 4631): `ping` → pong, `control.methods` → 27,
`engine.commands` → 544, `ui.screenshot` → app-written PNG path.

## Pitfalls

- FilmCraft 0.21.1: `ping`, `control.methods`, `auth.challenge` and `auth {token}` all fail;
  only per-request `"token"` works. The repo doc describes a newer release.
- PhotoCraft 0.24.6: `ping` is not a method; `engine.commands` / `engine.execute` /
  `ui.inspect` / `ui.set` / `app.save` are. Screenshots need a presented frame.
- TextureCraft: methods are only `auth`, `ping`, `command.list`, `command.run`, `ui.inspect`,
  `ui.screenshot`; `engine.execute` is unknown. With roots set, `file.new` refuses host paths.
- CadCraft screenshot returns `{"path": ..., "width": ..., "height": ...}`; the bridge copies
  the file for `shot`.
- LightCraft `--control` has no auth at all; do not leave it open on a shared machine.
- SolidCraft/MailCraft control auth is not fully probed; `--auth` override exists for a reason.
- `craft` (the older hub in `~/.local/bin/craft`) drives cached older `-cli` binaries. Use
  `craft-bridge` for the installed suite; do not mix caches.
