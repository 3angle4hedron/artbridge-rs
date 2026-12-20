//! Golden vectors and differential sweep for the craft-bridge Rattle policy core
//! (`rattle/core/src/agent_policy.rt`). Every row of `rattle/vectors/policy-v1.tsv`
//! must be answered identically by the in-process twin, the twin binary and the
//! Rattle binary; a randomized ASCII sweep compares all three again.

use std::path::{Path, PathBuf};
use std::process::Command;

use craft_bridge::apps::AuthShape;
use craft_bridge::policy;

const USAGE: &str = "usage: craft-bridge-policy <auth-shape VALUE|candidates SHAPE|needs-token SHAPE FORCED|classify-error MESSAGE|is-auth-error MESSAGE|is-unknown-method MESSAGE|challenge-message LABEL ROLE CLIENT SERVER|clean-token RAW|run-api API|run-api-fallback API CLASS|looks-like-base64 TEXT|version-from-filename NAME FILE|selftest>\n";

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn twin_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CRAFT_BRIDGE_POLICY_TWIN_BIN") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    for rel in [
        "rattle/twin/target/release/craft-bridge-policy-twin",
        "rattle/twin/target/debug/craft-bridge-policy-twin",
    ] {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn rattle_bin() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CRAFT_BRIDGE_RATTLE_BIN") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("rattle/build/craft-bridge-policy");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

fn run_bin(path: &Path, args: &[String]) -> (i32, String) {
    let out = Command::new(path)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("spawn {}: {e}", path.display()));
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (code, text)
}

fn line(text: &str) -> String {
    format!("{text}\n")
}

fn usage() -> (i32, String) {
    (2, USAGE.to_string())
}

fn err(msg: &str) -> (i32, String) {
    (2, format!("ERR {msg}\n"))
}

/// In-process CLI answer, using the shared policy module the crate itself calls.
fn expected_policy(args: &[String]) -> (i32, String) {
    if args.is_empty() {
        return usage();
    }
    match args[0].as_str() {
        "auth-shape" => {
            if args.len() != 2 {
                return usage();
            }
            match policy::auth_shape(&args[1]) {
                Ok(v) => (0, line(&v)),
                Err(e) => err(&e),
            }
        }
        "candidates" => {
            if args.len() != 2 {
                return usage();
            }
            match policy::candidates(&args[1]) {
                Ok(v) => (0, line(&v)),
                Err(e) => err(&e),
            }
        }
        "needs-token" => {
            if args.len() != 3 {
                return usage();
            }
            match policy::needs_token(&args[1], &args[2]) {
                Ok(true) => (0, line("1")),
                Ok(false) => (0, line("0")),
                Err(e) => err(&e),
            }
        }
        "classify-error" => {
            if args.len() < 2 {
                return usage();
            }
            let msg = args[1..].join(" ");
            (0, line(&policy::classify_error(&msg)))
        }
        "is-auth-error" => {
            if args.len() < 2 {
                return usage();
            }
            let msg = args[1..].join(" ");
            (0, line(if policy::is_auth_error(&msg) { "1" } else { "0" }))
        }
        "is-unknown-method" => {
            if args.len() < 2 {
                return usage();
            }
            let msg = args[1..].join(" ");
            (0, line(if policy::is_unknown_method(&msg) { "1" } else { "0" }))
        }
        "challenge-message" => {
            if args.len() != 5 {
                return usage();
            }
            let v = policy::challenge_message(&args[1], &args[2], &args[3], &args[4]);
            (0, line(&v))
        }
        "clean-token" => {
            if args.len() < 2 {
                return usage();
            }
            let raw = args[1..].join(" ");
            (0, line(&policy::clean_token(&raw)))
        }
        "run-api" => {
            if args.len() != 2 {
                return usage();
            }
            match policy::run_api(&args[1]) {
                Ok(v) => (0, line(&v)),
                Err(e) => err(&e),
            }
        }
        "run-api-fallback" => {
            if args.len() != 3 {
                return usage();
            }
            match policy::run_api_fallback(&args[1], &args[2]) {
                Ok(v) => (0, line(&v)),
                Err(e) => err(&e),
            }
        }
        "looks-like-base64" => {
            if args.len() < 2 {
                return usage();
            }
            let text = args[1..].join(" ");
            (0, line(if policy::looks_like_base64(&text) { "1" } else { "0" }))
        }
        "version-from-filename" => {
            if args.len() != 3 {
                return usage();
            }
            match policy::version_from_filename(&args[1], &args[2]) {
                Some(v) => (0, line(&v)),
                None => (0, line("-")),
            }
        }
        _ => usage(),
    }
}

#[test]
fn golden_vectors_match_twin_and_rattle() {
    let required = std::env::var("CRAFT_BRIDGE_REQUIRE_RATTLE").is_ok();
    let twin = twin_bin();
    let rattle = rattle_bin();
    if required {
        assert!(twin.is_some(), "CRAFT_BRIDGE_REQUIRE_RATTLE set but no twin binary found");
        assert!(rattle.is_some(), "CRAFT_BRIDGE_REQUIRE_RATTLE set but no Rattle binary found");
    }
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/rattle/vectors/policy-v1.tsv"
    ))
    .expect("read vectors");
    let mut n = 0usize;
    for row in text.lines() {
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = row.split('\t').collect();
        assert_eq!(cols.len(), 3, "vector row needs 3 columns: {row}");
        let args: Vec<String> = cols[0].split_whitespace().map(str::to_string).collect();
        let want_exit: i32 = cols[1].parse().expect("exit code");
        let want = unescape(cols[2]);
        let got = expected_policy(&args);
        assert_eq!(got, (want_exit, want.clone()), "in-process twin mismatch on {row:?}");
        if let Some(p) = &twin {
            let got = run_bin(p, &args);
            assert_eq!(got, (want_exit, want.clone()), "twin binary mismatch on {row:?}");
        }
        if let Some(p) = &rattle {
            let got = run_bin(p, &args);
            assert_eq!(got, (want_exit, want.clone()), "rattle binary mismatch on {row:?}");
        }
        n += 1;
    }
    assert!(n >= 60, "only {n} vectors read");
    eprintln!(
        "golden vectors: {n} rows; twin_bin={} rattle_bin={}",
        twin.is_some(),
        rattle.is_some()
    );
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }

    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
}

const AUTH_WORDS: &[&str] = &[
    "",
    "auto",
    "token",
    "key",
    "frame",
    "auth-frame",
    "auth_frame",
    "challenge",
    "hmac",
    "none",
    "bogus",
    " TOKEN ",
    "Auto",
    "unknown",
    "x y",
    " token",
    "frame ",
];
const SHAPES: &[&str] = &[
    "token",
    "key",
    "frame",
    "auth-frame",
    "auth_frame",
    "challenge",
    "hmac",
    "none",
    "unknown",
    "bogus",
    " TOKEN ",
    "",
];
const FORCED: &[&str] =
    &["", "auto", "token", "key", "auth-frame", "challenge", "none", "bogus", "unknown", " TRY "];
const MESSAGE_WORDS: &[&str] = &[
    "unauthorized",
    "authenticate",
    "first",
    "authentication",
    "required",
    "failed",
    "already",
    "authenticated",
    "unknown",
    "method",
    "screenshot",
    "timed",
    "out",
    "UNAUTHORIZED",
    "METHOD",
    "`hello`",
    "error",
    "401",
];
const LABELS: &[&str] = &["photocraft-control-v1", "label", "", " x ", "CADCRAFT-CONTROL-V1"];
const ROLES: &[&str] = &["server", "client", "SERVER", "bogus", ""];
const NONCES: &[&str] = &["aa", "bb", "", " 1234 ", "deadbeef"];
const TOKENS: &[&str] =
    &["abc", "  abc  ", "\"abc\"", "'x'", " \"'y'\" ", "", "a b c", "\n\t", "\"\"", "''"];
const APIS: &[&str] = &[
    "command-run",
    "command.run",
    "engine-execute",
    "engine.execute",
    "try",
    " TRY ",
    "bogus",
    "",
];
const CLASSES: &[&str] =
    &["unauthorized", "unknown-method", "app", "bogus", "", " UNKNOWN-METHOD "];
const NAMES: &[&str] = &["cadcraft", "anicraft", "CADCRAFT", "", "cadcraft-", "photo craft"];
const FILES: &[&str] = &[
    "cadcraft-1.2.3-linux-x86_64.AppImage",
    "cadcraft-1.2.3.AppImage",
    "cadcraft-.AppImage",
    "other-1.2.3.AppImage",
    "cadcraft-1.2.3",
    "cadcraft-1.2.3-linux-aarch64.AppImage",
    "",
];

fn gen(rng: &mut Lcg) -> Vec<String> {
    match rng.below(13) {
        0 => vec!["auth-shape".into(), rng.pick(AUTH_WORDS).into()],
        1 => vec!["candidates".into(), rng.pick(SHAPES).into()],
        2 => vec!["needs-token".into(), rng.pick(SHAPES).into(), rng.pick(FORCED).into()],
        3..=5 => {
            let n = rng.below(5);
            let mut parts: Vec<&str> = Vec::new();
            for _ in 0..n {
                parts.push(rng.pick(MESSAGE_WORDS));
            }
            let cmd = match rng.below(3) {
                0 => "classify-error",
                1 => "is-auth-error",
                _ => "is-unknown-method",
            };
            let mut args = vec![cmd.to_string()];
            args.push(parts.join(" "));
            args
        }
        6 => vec![
            "challenge-message".into(),
            rng.pick(LABELS).into(),
            rng.pick(ROLES).into(),
            rng.pick(NONCES).into(),
            rng.pick(NONCES).into(),
        ],
        7 => vec!["clean-token".into(), rng.pick(TOKENS).into()],
        8 => vec!["run-api".into(), rng.pick(APIS).into()],
        9 => vec!["run-api-fallback".into(), rng.pick(APIS).into(), rng.pick(CLASSES).into()],
        10 => {
            let mut s = String::from(if rng.below(2) == 0 { "iVBORw0KGgo" } else { "XXXX" });
            let n = rng.below(80);
            for _ in 0..n {
                s.push('A');
            }
            vec!["looks-like-base64".into(), s]
        }
        11 => vec!["version-from-filename".into(), rng.pick(NAMES).into(), rng.pick(FILES).into()],
        _ => vec![rng.pick(&["bogus", "auth-shape", "needs-token", "run-api"]).into()],
    }
}

#[test]
fn randomized_sweep_agrees() {
    let required = std::env::var("CRAFT_BRIDGE_REQUIRE_RATTLE").is_ok();
    let twin = twin_bin();
    let rattle = rattle_bin();
    if required {
        assert!(twin.is_some(), "CRAFT_BRIDGE_REQUIRE_RATTLE set but no twin binary found");
        assert!(rattle.is_some(), "CRAFT_BRIDGE_REQUIRE_RATTLE set but no Rattle binary found");
    }
    if twin.is_none() && rattle.is_none() {
        eprintln!("differential sweep: no binaries built; in-process twin only");
    }
    let mut rng = Lcg(0x9e3779b97f4a7c15);
    let cases = 500usize;
    for i in 0..cases {
        let args = gen(&mut rng);
        assert!(args.iter().all(|a| a.is_ascii()), "generator emits ASCII only");
        let want = expected_policy(&args);
        if let Some(p) = &twin {
            let got = run_bin(p, &args);
            assert_eq!(got, want, "twin binary mismatch on case {i}: {args:?}");
        }
        if let Some(p) = &rattle {
            let got = run_bin(p, &args);
            assert_eq!(got, want, "rattle binary mismatch on case {i}: {args:?}");
        }
    }
    eprintln!(
        "differential sweep: {cases} cases; twin_bin={} rattle_bin={}",
        twin.is_some(),
        rattle.is_some()
    );
}

#[test]
fn crate_pure_functions_match_policy() {
    for word in AUTH_WORDS {
        let got = craft_bridge::parse_auth_shape(word);
        match policy::auth_shape(word) {
            Ok(label) => match got {
                Ok(None) => assert_eq!(label, "auto", "parse_auth_shape({word:?})"),
                Ok(Some(shape)) => assert_eq!(shape.label(), label, "parse_auth_shape({word:?})"),
                Err(e) => panic!("parse_auth_shape({word:?}) failed: {e}"),
            },
            Err(msg) => {
                let e = got.expect_err("expected error");
                assert_eq!(e.to_string(), format!("config: {msg}"), "parse_auth_shape({word:?})");
            }
        }
    }
    for shape in [
        AuthShape::TopLevelToken { field: "token" },
        AuthShape::TopLevelToken { field: "key" },
        AuthShape::AuthFrame,
        AuthShape::Challenge,
        AuthShape::None,
        AuthShape::Unknown,
    ] {
        let labels: Vec<&str> = shape.candidates().iter().map(|s| s.label()).collect();
        assert_eq!(
            labels.join(" "),
            policy::candidates(shape.label()).expect("candidates"),
            "candidates for {}",
            shape.label()
        );
    }
    for msg in MESSAGE_WORDS {
        assert_eq!(craft_bridge::protocol::is_auth_error(msg), policy::is_auth_error(msg));
        assert_eq!(craft_bridge::protocol::is_unknown_method(msg), policy::is_unknown_method(msg));
    }
    for label in LABELS {
        for role in ROLES {
            for client in NONCES {
                for server in NONCES {
                    assert_eq!(
                        craft_bridge::auth::challenge_message(label, role, client, server),
                        policy::challenge_message(label, role, client, server)
                    );
                }
            }
        }
    }
    for token in TOKENS {
        assert_eq!(craft_bridge::auth::clean_token(token), policy::clean_token(token));
    }
    for name in NAMES {
        for file in FILES {
            assert_eq!(
                craft_bridge::apps::version_from_filename(name, file),
                policy::version_from_filename(name, file)
            );
        }
    }
}
