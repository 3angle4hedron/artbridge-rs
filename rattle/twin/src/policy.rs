//! Pure-Rust twin of the craft-bridge Rattle policy core (`../core/src/agent_policy.rt`).
//! Same decisions, same labels, same selftest names. No dependencies.
//!
//! The CLI rejects non-ASCII arguments before calling these functions, so `trim`
//! and `to_ascii_lowercase` agree with the Rattle core on the whole wire domain.

pub const AUTH_SHAPES: [&str; 6] = ["token", "key", "auth-frame", "challenge", "none", "unknown"];
pub const RUN_APIS: [&str; 3] = ["command-run", "engine-execute", "try"];
pub const ERROR_CLASSES: [&str; 3] = ["unauthorized", "unknown-method", "app"];

fn ascii_lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

fn copy_str(s: &str) -> String {
    s.to_string()
}

fn shape_from_word(raw: &str) -> Option<&'static str> {
    match ascii_lower(raw.trim()).as_str() {
        "token" => Some("token"),
        "key" => Some("key"),
        "frame" | "auth-frame" | "auth_frame" => Some("auth-frame"),
        "challenge" | "hmac" => Some("challenge"),
        "none" => Some("none"),
        "unknown" => Some("unknown"),
        _ => None,
    }
}

/// Parse an `--auth` override into a canonical shape label, or `auto`.
/// Error text mirrors `craft_bridge::parse_auth_shape`.
pub fn auth_shape(value: &str) -> Result<String, String> {
    let v = ascii_lower(value.trim());
    match v.as_str() {
        "" | "auto" => Ok(String::from("auto")),
        "token" => Ok(String::from("token")),
        "key" => Ok(String::from("key")),
        "frame" | "auth-frame" | "auth_frame" => Ok(String::from("auth-frame")),
        "challenge" | "hmac" => Ok(String::from("challenge")),
        "none" => Ok(String::from("none")),
        other => Err(format!("unknown --auth {other}; use auto|token|key|frame|challenge|none")),
    }
}

/// Ordered auth shapes to try for a live connection, matching `AuthShape::candidates`.
pub fn candidates(shape: &str) -> Result<String, String> {
    let s = match shape_from_word(shape) {
        Some(v) => v,
        None => return Err(String::from("bad_shape")),
    };
    match s {
        "challenge" => Ok(String::from("challenge auth-frame token")),
        "auth-frame" => Ok(String::from("auth-frame challenge token")),
        "token" => Ok(String::from("token auth-frame challenge")),
        "key" => Ok(String::from("key auth-frame challenge")),
        "none" => Ok(String::from("none")),
        _ => Ok(String::from("challenge auth-frame token none")),
    }
}

/// Whether a token must be found before connecting, matching `resolve_session`.
pub fn needs_token(shape: &str, forced: &str) -> Result<bool, String> {
    let s = match shape_from_word(shape) {
        Some(v) => v,
        None => return Err(String::from("bad_shape")),
    };
    let raw_forced = forced.trim();
    let f = if raw_forced.is_empty() || ascii_lower(raw_forced) == "auto" {
        String::from("auto")
    } else {
        match shape_from_word(raw_forced) {
            Some("unknown") => return Err(String::from("bad_forced")),
            Some(v) => String::from(v),
            None => return Err(String::from("bad_forced")),
        }
    };
    let needs = matches!(s, "token" | "key" | "auth-frame" | "challenge");
    Ok(needs && f != "none")
}

/// True when the error text is an authentication failure.
pub fn is_auth_error(message: &str) -> bool {
    let m = ascii_lower(message);
    m.contains("unauthorized")
        || m.contains("authenticate first")
        || m.contains("authentication required")
        || m.contains("authentication failed")
        || m.contains("already authenticated")
}

/// True when the error text says the method does not exist.
pub fn is_unknown_method(message: &str) -> bool {
    ascii_lower(message).contains("unknown method")
}

/// Map a failed reply's error text to the `map_reply_error` class.
pub fn classify_error(message: &str) -> String {
    if is_auth_error(message) {
        String::from("unauthorized")
    } else if is_unknown_method(message) {
        String::from("unknown-method")
    } else {
        String::from("app")
    }
}

/// The exact message signed in the challenge handshake.
pub fn challenge_message(
    label: &str,
    role: &str,
    client_nonce: &str,
    server_nonce: &str,
) -> String {
    format!("{label} {role}\n{client_nonce}\n{server_nonce}")
}

/// Trim a token read from a file (drops newline, whitespace, optional quotes).
pub fn clean_token(raw: &str) -> String {
    copy_str(raw.trim().trim_matches('"').trim_matches('\'').trim())
}

fn run_api_from_word(raw: &str) -> Option<&'static str> {
    match ascii_lower(raw.trim()).as_str() {
        "command-run" | "command.run" => Some("command-run"),
        "engine-execute" | "engine.execute" => Some("engine-execute"),
        "try" => Some("try"),
        _ => None,
    }
}

/// First control method a `RunApi` tries.
pub fn run_api(api: &str) -> Result<String, String> {
    match run_api_from_word(api) {
        Some("command-run") => Ok(String::from("command.run")),
        Some("engine-execute") => Ok(String::from("engine.execute")),
        Some("try") => Ok(String::from("command.run")),
        _ => Err(String::from("bad_api")),
    }
}

/// Next method after a failed attempt, or `-` when the API does not fall back.
pub fn run_api_fallback(api: &str, class: &str) -> Result<String, String> {
    let a = match run_api_from_word(api) {
        Some(v) => v,
        None => return Err(String::from("bad_api")),
    };
    let c = ascii_lower(class.trim());
    if c != "unauthorized" && c != "unknown-method" && c != "app" {
        return Err(String::from("bad_class"));
    }
    if a == "try" && c == "unknown-method" {
        return Ok(String::from("engine.execute"));
    }
    Ok(String::from("-"))
}

/// True when `s` looks like a base64 PNG payload (PNG magic plus length).
pub fn looks_like_base64(s: &str) -> bool {
    let t = s.trim();
    t.len() > 64 && t.starts_with("iVBORw0KGgo")
}

/// Version parsed from `<app>-<ver>-linux-x86_64.AppImage` or `<app>-<ver>.AppImage`.
pub fn version_from_filename(name: &str, file_name: &str) -> Option<String> {
    let prefix = format!("{name}-");
    let rest = file_name.strip_prefix(prefix.as_str())?;
    let version =
        rest.strip_suffix("-linux-x86_64.AppImage").or_else(|| rest.strip_suffix(".AppImage"))?;
    if version.is_empty() {
        None
    } else {
        Some(copy_str(version))
    }
}

fn auth_ok(v: &str) -> String {
    match auth_shape(v) {
        Ok(s) => s,
        Err(_) => String::from("<err>"),
    }
}

fn auth_err(v: &str) -> String {
    match auth_shape(v) {
        Ok(_) => String::from("<ok>"),
        Err(e) => e,
    }
}

fn cand_ok(v: &str) -> String {
    match candidates(v) {
        Ok(s) => s,
        Err(_) => String::from("<err>"),
    }
}

fn cand_err(v: &str) -> String {
    match candidates(v) {
        Ok(_) => String::from("<ok>"),
        Err(e) => e,
    }
}

fn needs_ok(shape: &str, forced: &str) -> String {
    match needs_token(shape, forced) {
        Ok(true) => String::from("1"),
        Ok(false) => String::from("0"),
        Err(e) => format!("ERR {e}"),
    }
}

fn run_api_ok(api: &str) -> String {
    match run_api(api) {
        Ok(s) => s,
        Err(e) => format!("ERR {e}"),
    }
}

fn run_api_fb_ok(api: &str, class: &str) -> String {
    match run_api_fallback(api, class) {
        Ok(s) => s,
        Err(e) => format!("ERR {e}"),
    }
}

/// In-binary unit vectors; the same names and checks live in the Rattle core.
pub fn selftest() -> Vec<(&'static str, bool)> {
    vec![
        ("tables-sizes", AUTH_SHAPES.len() == 6 && RUN_APIS.len() == 3 && ERROR_CLASSES.len() == 3),
        (
            "auth-shape-canonical",
            auth_ok("auto") == "auto"
                && auth_ok("TOKEN") == "token"
                && auth_ok("key") == "key"
                && auth_ok("frame") == "auth-frame"
                && auth_ok("challenge") == "challenge"
                && auth_ok("none") == "none",
        ),
        (
            "auth-shape-aliases",
            auth_ok("auth-frame") == "auth-frame"
                && auth_ok("auth_frame") == "auth-frame"
                && auth_ok("hmac") == "challenge"
                && auth_ok("  hmac  ") == "challenge",
        ),
        (
            "auth-shape-error",
            auth_err("bogus") == "unknown --auth bogus; use auto|token|key|frame|challenge|none",
        ),
        ("candidates-challenge", cand_ok("challenge") == "challenge auth-frame token"),
        ("candidates-auth-frame", cand_ok("auth-frame") == "auth-frame challenge token"),
        ("candidates-token", cand_ok("token") == "token auth-frame challenge"),
        ("candidates-key", cand_ok("key") == "key auth-frame challenge"),
        ("candidates-none", cand_ok("none") == "none"),
        ("candidates-unknown", cand_ok("unknown") == "challenge auth-frame token none"),
        ("candidates-error", cand_err("bogus") == "bad_shape"),
        (
            "needs-token-required",
            needs_ok("token", "auto") == "1"
                && needs_ok("key", "auto") == "1"
                && needs_ok("auth-frame", "auto") == "1"
                && needs_ok("challenge", "auto") == "1",
        ),
        (
            "needs-token-none",
            needs_ok("none", "auto") == "0"
                && needs_ok("unknown", "auto") == "0"
                && needs_ok("token", "none") == "0"
                && needs_ok("challenge", "none") == "0"
                && needs_ok("challenge", "token") == "1",
        ),
        (
            "needs-token-errors",
            needs_ok("bogus", "auto") == "ERR bad_shape"
                && needs_ok("token", "bogus") == "ERR bad_forced"
                && needs_ok("token", "unknown") == "ERR bad_forced",
        ),
        (
            "classify-auth",
            classify_error("unauthorized: missing token") == "unauthorized"
                && classify_error("AUTHENTICATE FIRST") == "unauthorized"
                && classify_error("authentication required") == "unauthorized"
                && classify_error("authentication failed") == "unauthorized"
                && classify_error("already authenticated") == "unauthorized",
        ),
        ("classify-unknown", classify_error("unknown method `hello`") == "unknown-method"),
        (
            "classify-app",
            classify_error("screenshot 2 timed out") == "app"
                && classify_error("UNAUTHORIZED and unknown method") == "unauthorized",
        ),
        ("is-auth-error", is_auth_error("Unauthorized") && !is_auth_error("unknown method")),
        (
            "is-unknown-method",
            is_unknown_method("UNKNOWN METHOD `x`") && !is_unknown_method("unauthorized"),
        ),
        (
            "challenge-message",
            challenge_message("photocraft-control-v1", "server", "aa", "bb")
                == "photocraft-control-v1 server\naa\nbb",
        ),
        (
            "clean-token",
            clean_token("  \"abc\"\n") == "abc"
                && clean_token("'x'") == "x"
                && clean_token("  plain  ") == "plain",
        ),
        (
            "run-api",
            run_api_ok("command-run") == "command.run"
                && run_api_ok("engine-execute") == "engine.execute"
                && run_api_ok("try") == "command.run"
                && run_api_ok("bogus") == "ERR bad_api",
        ),
        (
            "run-api-fallback",
            run_api_fb_ok("try", "unknown-method") == "engine.execute"
                && run_api_fb_ok("try", "app") == "-"
                && run_api_fb_ok("try", "unauthorized") == "-"
                && run_api_fb_ok("command-run", "unknown-method") == "-"
                && run_api_fb_ok("try", "bogus") == "ERR bad_class"
                && run_api_fb_ok("bogus", "app") == "ERR bad_api",
        ),
        (
            "looks-like-base64",
            looks_like_base64(&format!("iVBORw0KGgo{}", "A".repeat(60)))
                && !looks_like_base64("iVBORw0KGgoAAAA")
                && !looks_like_base64(&format!("XXXX{}", "A".repeat(80))),
        ),
        (
            "version-from-filename",
            version_from_filename("cadcraft", "cadcraft-1.2.3-linux-x86_64.AppImage")
                == Some(String::from("1.2.3"))
                && version_from_filename("cadcraft", "cadcraft-1.2.3.AppImage")
                    == Some(String::from("1.2.3"))
                && version_from_filename("cadcraft", "other-1.2.3.AppImage").is_none()
                && version_from_filename("cadcraft", "cadcraft-.AppImage").is_none(),
        ),
    ]
}
