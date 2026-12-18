# Security

- The control protocol is unencrypted loopback TCP. The bridge only connects to
  `127.0.0.1:<port>` and has no option to change the host. Do not port-forward or proxy a
  control port.
- Tokens are read from 0600 files or env; generated tokens are written 0700/0600 under
  `~/.cache/craft-bridge/tokens/`. `--token` exists but argv is visible to other local users —
  prefer `--token-file`.
- Challenge handshakes verify the server proof before sending the client proof; a mismatch
  rejects the shape instead of leaking a proof.
- The plugin validates app names, method charset, JSON bodies, ports and output paths against
  allowlists and never builds a shell string.
- LightCraft's `--control` port has no auth at all; only open it on a trusted single-user
  machine.
- Report issues via the repository's issues page; do not attach tokens or AppImage contents.
