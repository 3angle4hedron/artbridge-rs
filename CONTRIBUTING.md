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


## Community contribution path — built by community, for community

**Built by community, for community.** Anyone can push a change: you do not need write access to
the repo. The path is always **fork → branch → pull request**.

```sh
# 1. fork on GitHub, clone your fork
git clone git@github.com:<you>/artbridge-rs.git && cd artbridge-rs
git remote add upstream https://github.com/Lobotomy-Labs/artbridge-rs.git
# 2. short-lived branch off main
git switch -c feat/my-change
# 3. commit with a DCO sign-off and a Conventional Commit subject
git commit -s -m "feat(scope): imperative summary"
# 4. push to your fork and open the PR
git push -u origin feat/my-change
gh pr create --repo Lobotomy-Labs/artbridge-rs --base main --fill
```

- **Branches:** `feat/<slug>`, `fix/<slug>`, `docs/<slug>`, `chore/<slug>`, `refactor/<slug>`,
  `test/<slug>`, `perf/<slug>`, `ci/<slug>`, `build/<slug>`. `main` is the only long-lived branch.
- **Commits:** Conventional Commits (`<type>(<scope>): <imperative summary>`) and a DCO sign-off
  (`git commit -s`, [developercertificate.org](https://developercertificate.org/)). No CLA form.
- **Gates:** the repo's `.github/workflows/ci.yml` is the source of truth; run it locally before
  pushing — `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps`, plus `sh -n`
  on install scripts. A PR merges only with CI green.
- **Licence:** MIT OR Apache-2.0; contributions are accepted under the same dual licence.
- **Labels:** `good first issue` marks scoped starter work (file pointer + expected test);
  `build-request` feeds the community loop. See [docs/LABELS.md](docs/LABELS.md).
- **Community loop:** issues, feature requests and build requests go through
  `community-build scan` → `plan` (master brain) → `build` (branch, gates, PR) → `release`
  (next tagged version); see
  [community-build-rs](https://github.com/Lobotomy-Labs/community-build-rs) and the
  *Community loop* section of
  [HOW-IT-WORKS.md](https://github.com/Lobotomy-Labs/lobotomy-stack/blob/main/HOW-IT-WORKS.md).
- **After merge:** a release is tagged `vX.Y.Z` (matching `Cargo.toml`), the release workflow
  builds artifacts + `SHA256SUMS` and publishes the GitHub release automatically.
- **Conduct:** [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). **Security:** report privately, see
  [SECURITY.md](SECURITY.md).
