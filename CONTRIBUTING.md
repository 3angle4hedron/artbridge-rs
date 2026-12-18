# Contributing

## Rules

- Rust only for logic; the plugin shells out to the binary with fixed argv, never a shell.
- Loopback only. Never add a host parameter or tunnel support.
- Tokens stay in 0600 files; never print token values in output, errors, tests or logs.
- Keep the 19-app table facts traceable: when you change a row, say what probe or doc proved it.
- New dependencies must be permissively licensed (MIT/Apache-2.0/BSD/Zlib) and listed in
  `deny.toml`.
- Tests use temp directories and mock TCP servers, never the real `$HOME` or a real app.
  Real-app tests stay `#[ignore]` and gated on Xvfb.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --document-private-items
cargo build --release --locked
python3 -m unittest discover -s plugin/tests -p 'test_*.py'
sh -n install.sh
```

Gated real probe (optional, needs Xvfb :97 and the installed suite):

```sh
cargo test --test real_probe -- --ignored --nocapture
```

Keep JSON additive (new fields only).
