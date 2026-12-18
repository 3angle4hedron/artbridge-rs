# craft-bridge-rs v0.1.0

MIT OR Apache-2.0 Rust bridge for the 19 RUST ADOBE (ArtCraft) AppImages.

- `craft-bridge apps [--json]` — inventory: version, AppImage path, control support, auth
  shape, port env, token env/path, roots, run API, CLI verbs.
- `craft-bridge open <app> [--port N] [--display :D] [--read-root DIR] [--write-root DIR]` —
  extract the AppImage, launch `usr/bin/<app> --control N`, write/read tokens per auth shape,
  wait for the port, return JSON (pid, token file, ready, warnings).
- `craft-bridge call <app> <method> [--params JSON]` — loopback JSON-lines client with
  per-request token/key, connection auth frame, HMAC-SHA256 challenge handshake, or none.
- `craft-bridge methods <app>` — `control.methods` / `command.list` / `engine.commands`, else
  `-cli commands`.
- `craft-bridge run <app> <command-id> [--args JSON]` — `command.run` or `engine.execute`.
- `craft-bridge shot <app> --out FILE.png` — saves base64 `ui.screenshot` (or copies the path
  the app wrote, as CadCraft does).
- `craft-bridge cli <app> -- <args>` — headless `<app>-cli` inside the AppImage.
- Hermes plugin `rustadobe` (`/adobe`, `hermes rustadobe`, GET `/api/plugins/rustadobe/apps`,
  GET `/methods?app=`, POST `/call`, POST `/open`) and skill `creative/rust-adobe`.

Verified on Xvfb :97: TextureCraft 0.7.3 (auth frame, ping → pong, 251 commands, project.inspect,
1600x1000 screenshot PNG) and CadCraft 0.21.0 (per-request token, ping → pong, 27 control
methods, 544 commands, screenshot path). 46 automated tests with a mock server for every shape.

Assets: `craft-bridge-v0.1.0-x86_64-linux`, `craft-bridge-v0.1.0-skills-plugin.tar.gz`,
`install.sh`, `SHA256SUMS.txt`.
