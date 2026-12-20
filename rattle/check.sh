#!/bin/bash
# Builds the Rattle core and its Rust twin, then holds them to:
#   1. each binary's in-binary selftest (same names, must be identical);
#   2. the golden vectors in vectors/policy-v1.tsv (Rattle and twin both match expected exit + stdout);
#   3. a differential sweep over every command and argument shape, Rattle stdout/exit must equal the twin;
#   4. the Rust golden-vector and randomized differential tests.
# Needs RATTLE_HOME for build.sh (defaults to the local toolchain under ~/.local/share).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
"$here/build.sh"
cargo build --release --offline --manifest-path "$here/twin/Cargo.toml" >/dev/null 2>&1
rb="$here/build/craft-bridge-policy"
tb="$here/twin/target/release/craft-bridge-policy-twin"
[ -x "$rb" ] || { echo "missing $rb"; exit 1; }
[ -x "$tb" ] || { echo "missing $tb"; exit 1; }

fail=0

# 1. selftest in both binaries
r_self=$("$rb" selftest)
t_self=$("$tb" selftest)
if [ "$r_self" != "$t_self" ]; then
  echo "FAIL selftest output differs between rattle and twin"
  diff <(printf '%s\n' "$r_self") <(printf '%s\n' "$t_self") || true
  fail=1
fi
if ! grep -q " 0 failed, " <<<"$r_self"; then
  echo "FAIL rattle selftest reports failures"
  printf '%s\n' "$r_self"
  fail=1
fi
echo "selftest: $(tail -n1 <<<"$r_self") (rattle and twin identical)"

# 2. golden vectors
golden_pass=0
golden_fail=0
while IFS=$'\t' read -r argsline want_exit want_out; do
  [[ -z "${argsline:-}" || "$argsline" == \#* ]] && continue
  read -r -a av <<< "$argsline"
  exp=$(printf '%b' "$want_out")
  for pair in "rattle:$rb" "twin:$tb"; do
    name=${pair%%:*}
    bin=${pair#*:}
    set +e
    got=$("$bin" ${av[@]+"${av[@]}"} 2>&1)
    code=$?
    set -e
    if [ "$code" != "$want_exit" ] || [ "$got" != "$exp" ]; then
      echo "FAIL golden [$name] $argsline: exit=$code want=$want_exit out=$(printf '%q' "$got") want=$(printf '%q' "$exp")"
      fail=1
      golden_fail=$((golden_fail + 1))
    else
      golden_pass=$((golden_pass + 1))
    fi
  done
done < "$here/vectors/policy-v1.tsv"

# usage with no arguments
for pair in "rattle:$rb" "twin:$tb"; do
  name=${pair%%:*}
  bin=${pair#*:}
  set +e
  got=$("$bin" 2>&1)
  code=$?
  set -e
  if [ "$code" != "2" ] || [[ "$got" != usage:* ]]; then
    echo "FAIL no-args [$name]: exit=$code out=$(printf '%q' "$got")"
    fail=1
    golden_fail=$((golden_fail + 1))
  else
    golden_pass=$((golden_pass + 1))
  fi
done
echo "golden vectors: $golden_pass pass, $golden_fail fail"

# 3. differential sweep: rattle vs twin
diff_total=0
diff_fail=0
compare_pair() {
  local r_out t_out r_code t_code
  set +e
  r_out=$("$rb" "$@" 2>&1)
  r_code=$?
  t_out=$("$tb" "$@" 2>&1)
  t_code=$?
  set -e
  diff_total=$((diff_total + 1))
  if [ "$r_out" != "$t_out" ] || [ "$r_code" != "$t_code" ]; then
    echo "DIFF [$*]: rattle(exit $r_code)=$(printf '%q' "$r_out") twin(exit $t_code)=$(printf '%q' "$t_out")"
    fail=1
    diff_fail=$((diff_fail + 1))
  fi
}

auth_vals=("" "auto" " AUTO " "token" "TOKEN" "key" "frame" "auth-frame" "auth_frame" "challenge" "hmac" "none" "bogus" " token ")
for v in "${auth_vals[@]}"; do
  compare_pair auth-shape "$v"
done

shapes=("token" "key" "auth-frame" "auth_frame" "frame" "challenge" "hmac" "none" "unknown" "bogus" " TOKEN ")
for s in "${shapes[@]}"; do
  compare_pair candidates "$s"
done

forceds=("" "auto" "token" "key" "auth-frame" "challenge" "none" "bogus" "unknown")
for s in "${shapes[@]}"; do
  for f in "${forceds[@]}"; do
    compare_pair needs-token "$s" "$f"
  done
done

msgs=("unauthorized" "unauthorized: missing token" "authenticate first" "authentication required" "authentication failed" "already authenticated" "unknown method" "unknown method \`hello\`" "screenshot 2 timed out" "UNAUTHORIZED and unknown method" "" "  ")
for m in "${msgs[@]}"; do
  compare_pair classify-error "$m"
  compare_pair is-auth-error "$m"
  compare_pair is-unknown-method "$m"
done

labels=("photocraft-control-v1" "label" "" " x ")
roles=("server" "client" "SERVER" "bogus" "")
nonces=("aa" "bb" "" " 1234 ")
for l in "${labels[@]}"; do
  for r in "${roles[@]}"; do
    for c in "${nonces[@]}"; do
      compare_pair challenge-message "$l" "$r" "$c" "s"
    done
  done
done

tokens=("abc" "  abc  " "\"abc\"" "'x'" " \"'y'\" " "" "a b c")
for t in "${tokens[@]}"; do
  compare_pair clean-token "$t"
done

apis=("command-run" "command.run" "engine-execute" "engine.execute" "try" " TRY " "bogus" "")
for a in "${apis[@]}"; do
  compare_pair run-api "$a"
  for c in "${msgs[@]}"; do
    compare_pair run-api-fallback "$a" "$c"
  done
done
classes=("unauthorized" "unknown-method" "app" "bogus" "")
for a in "${apis[@]}"; do
  for c in "${classes[@]}"; do
    compare_pair run-api-fallback "$a" "$c"
  done
done

long_png="iVBORw0KGgo$(printf 'A%.0s' {1..60})"
long_other="XXXX$(printf 'A%.0s' {1..80})"
b64s=("" "short" "iVBORw0KGgoAAAA" "$long_png" " $long_png " "$long_other")
for b in "${b64s[@]}"; do
  compare_pair looks-like-base64 "$b"
done

names=("cadcraft" "anicraft" "CADCRAFT" "" "cadcraft-")
files=("cadcraft-1.2.3-linux-x86_64.AppImage" "cadcraft-1.2.3.AppImage" "cadcraft-.AppImage" "other-1.2.3.AppImage" "cadcraft-1.2.3" "cadcraft-1.2.3-linux-aarch64.AppImage" "")
for n in "${names[@]}"; do
  for f in "${files[@]}"; do
    compare_pair version-from-filename "$n" "$f"
  done
done
echo "differential sweep: $((diff_total - diff_fail)) pass, $diff_fail fail, $diff_total total"

# 4. Rust golden-vector and randomized differential tests
export CRAFT_BRIDGE_RATTLE_BIN="$rb"
export CRAFT_BRIDGE_POLICY_TWIN_BIN="$tb"
export CRAFT_BRIDGE_REQUIRE_RATTLE=1
cd "$here/.."
cargo test --locked --test rattle_policy -- --nocapture

if [ "$fail" -ne 0 ]; then
  echo "FAIL"
  exit 1
fi
echo "PASS: rattle binary and Rust twin agree"
