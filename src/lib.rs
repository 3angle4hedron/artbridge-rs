//! craft-bridge: Rust bridge, control client and headless CLI wrapper for the 19 RUST ADOBE
//! (ArtCraft) apps.
//!
//! * [`apps`] — the per-app adapter table (auth shape, token source, ports, env vars, roots).
//! * [`auth`] — HMAC-SHA256 challenge proofs, 0600 token files, token discovery.
//! * [`protocol`] — JSON-lines framing and reply/error mapping.
//! * [`client`] — loopback-only control client with per-shape handshakes and fallback.
//! * [`launch`] — AppImage extraction, `open` (window + `--control` + token setup), `-cli` wrapper.
//! * [`state`] — last-opened port/token-file state per app.

pub mod apps;
pub mod auth;
pub mod client;
pub mod launch;
pub mod protocol;
pub mod state;

/// Pure decision core shared with the Rattle port (`rattle/core/src/agent_policy.rt`).
#[path = "../rattle/twin/src/policy.rs"]
pub mod policy;

pub use apps::{find_app, locate_all, locate_app, AppSpec, AuthShape, Env, Roots, TokenSource};
pub use client::Client;
pub use protocol::{BridgeError, Reply};

/// SUITE version this table was verified against (research pass 2026-12-18).
pub const VERIFIED_SUITE: &str = "anicraft 0.3.0 .. wordcraft 0.21.0";

/// Resolve the port for an app: explicit flag, last-opened state, `<APP>_CONTROL_PORT`, table.
pub fn resolve_port(spec: &AppSpec, env: &Env, explicit: Option<u16>) -> u16 {
    if let Some(p) = explicit {
        return p;
    }
    if let Some(st) = state::load(spec.name, env) {
        return st.port;
    }
    if let Some(var) = spec.port_env {
        if let Ok(raw) = std::env::var(var) {
            let trimmed = raw.trim();
            let port_part = trimmed.rsplit(':').next().unwrap_or(trimmed);
            if let Ok(p) = port_part.parse::<u16>() {
                if p != 0 {
                    return p;
                }
            }
        }
    }
    spec.default_port
}

/// Parse an `--auth` override.
pub fn parse_auth_shape(value: &str) -> Result<Option<AuthShape>, BridgeError> {
    match policy::auth_shape(value) {
        Ok(label) => Ok(match label.as_str() {
            "auto" => None,
            "token" => Some(AuthShape::TopLevelToken { field: "token" }),
            "key" => Some(AuthShape::TopLevelToken { field: "key" }),
            "auth-frame" => Some(AuthShape::AuthFrame),
            "challenge" => Some(AuthShape::Challenge),
            "none" => Some(AuthShape::None),
            _ => None,
        }),
        Err(message) => Err(BridgeError::Config(message)),
    }
}

/// Extract a base64 PNG payload from a `ui.screenshot` result object (searches nested objects
/// for a `png` / `data` string).
pub fn find_screenshot_base64(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Object(map) => {
            for key in ["png", "data", "image", "screenshot"] {
                if let Some(serde_json::Value::String(s)) = map.get(key) {
                    if looks_like_base64(s) {
                        return Some(s.clone());
                    }
                }
            }
            for v in map.values() {
                if let Some(found) = find_screenshot_base64(v) {
                    return Some(found);
                }
            }
            None
        }
        serde_json::Value::String(s) if looks_like_base64(s) => Some(s.clone()),
        _ => None,
    }
}

fn looks_like_base64(s: &str) -> bool {
    // iVBORw0KGgo = PNG magic in base64 for every PNG payload.
    policy::looks_like_base64(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_extraction_handles_shapes() {
        let v = serde_json::json!({"height": 1000, "png": "iVBORw0KGgoAAAA"});
        // Too short to be treated as base64; use a longer payload below.
        assert!(find_screenshot_base64(&v).is_none());
        let long = format!("iVBORw0KGgo{}", "A".repeat(80));
        let v = serde_json::json!({"height": 1000, "png": long});
        assert_eq!(find_screenshot_base64(&v).as_deref(), Some(long.as_str()));
        let nested = serde_json::json!({"result": {"image": {"png": long}}});
        assert_eq!(find_screenshot_base64(&nested).as_deref(), Some(long.as_str()));
        assert!(find_screenshot_base64(&serde_json::json!({"ok": true})).is_none());
    }

    #[test]
    fn auth_override_parsing() {
        assert_eq!(parse_auth_shape("auto").unwrap(), None);
        assert_eq!(parse_auth_shape("token").unwrap().unwrap().label(), "token");
        assert_eq!(parse_auth_shape("key").unwrap().unwrap().label(), "key");
        assert_eq!(parse_auth_shape("frame").unwrap().unwrap(), AuthShape::AuthFrame);
        assert_eq!(parse_auth_shape("challenge").unwrap().unwrap(), AuthShape::Challenge);
        assert_eq!(parse_auth_shape("none").unwrap().unwrap(), AuthShape::None);
        assert!(parse_auth_shape("bogus").is_err());
    }
}
