#!/bin/sh
# Install craft-bridge: the Rust binary (~/.local/bin/craft-bridge), its skill
# (~/.agents/skills/creative/rust-adobe/SKILL.md) and the Lobotomy plugin
# (~/.lobotomy/plugins/rustadobe/). Safe to run again. PREFIX overrides ~/.local, SKILLS_DIR
# overrides the skill folder, LOBOTOMY_HOME overrides ~/.lobotomy, --no-plugin skips the plugin.
#
# Builds with cargo when available; otherwise (or if the build fails) downloads the Linux x86_64
# release binary of this version and verifies it against the release's SHA256SUMS.txt.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
skill_dir=${SKILLS_DIR:-$HOME/.agents/skills/creative/rust-adobe}
lobotomy_home=${LOBOTOMY_HOME:-$HOME/.lobotomy}
plugin_dir="$lobotomy_home/plugins/rustadobe"
with_plugin=1
for arg in "$@"; do
  case "$arg" in
    --no-plugin) with_plugin=0 ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "install.sh: unknown option $arg" >&2; exit 2 ;;
  esac
done
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)

prebuilt() {
  [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] || {
    echo "no prebuilt binary for $(uname -sm): install Rust (rustup.rs) and run again" >&2
    exit 1
  }
  command -v curl >/dev/null || { echo "missing: curl (or install Rust to build instead)" >&2; exit 1; }
  url="https://github.com/Lobotomy-Labs/artbridge-rs/releases/download/v$version"
  dir=$(mktemp -d)
  trap 'rm -rf "$dir"' EXIT
  curl -fsSL -o "$dir/craft-bridge-x86_64-linux" "$url/craft-bridge-v$version-x86_64-linux" || {
    echo "prebuilt binary for v$version is not published yet: install Rust and run install.sh again" >&2
    exit 1
  }
  curl -fsSL -o "$dir/SHA256SUMS.txt" "$url/SHA256SUMS.txt"
  (cd "$dir" && grep ' craft-bridge-v.*-x86_64-linux$' SHA256SUMS.txt | sha256sum -c -) >/dev/null || {
    echo "checksum mismatch: not installing" >&2
    exit 1
  }
  chmod 755 "$dir/craft-bridge-x86_64-linux"
  bin="$dir/craft-bridge-x86_64-linux"
}

if command -v cargo >/dev/null 2>&1; then
  if cargo build --release --locked --manifest-path "$here/Cargo.toml" --bin craft-bridge; then
    bin="$here/target/release/craft-bridge"
  elif [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] && command -v curl >/dev/null; then
    echo "the build failed: using the prebuilt binary of this version instead" >&2
    prebuilt
  else
    exit 1
  fi
else
  prebuilt
fi

mkdir -p "$prefix/bin"
cp "$bin" "$prefix/bin/craft-bridge"
chmod 755 "$prefix/bin/craft-bridge"
echo "installed: $prefix/bin/craft-bridge ($version)"

mkdir -p "$skill_dir"
cp "$here/skills/rust-adobe/SKILL.md" "$skill_dir/SKILL.md"
echo "installed skill: $skill_dir/SKILL.md"

if [ "$with_plugin" = 1 ]; then
  [ -f "$here/plugin/plugin.yaml" ] || { echo "missing plugin source: $here/plugin" >&2; exit 1; }
  mkdir -p "$plugin_dir"
  cp -R "$here/plugin/." "$plugin_dir/"
  rm -rf "$plugin_dir/tests"
  find "$plugin_dir" -name '__pycache__' -type d -prune -exec rm -rf {} + 2>/dev/null || true
  echo "installed plugin: $plugin_dir"
fi

echo "next: add rustadobe to plugins.enabled if your Lobotomy profile lists plugins explicitly, then run: craft-bridge apps"
