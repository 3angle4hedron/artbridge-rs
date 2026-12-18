//! JSON-lines framing and error mapping for the ArtCraft control protocol.
//!
//! One JSON object per line, no greeting, one reply per request, matched by `id`.
//! Success: `{"id":N,"ok":true,"result":...}`. Failure: `{"id":N,"ok":false,"error":"..."}`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// Request line limit documented by the suite (1 MiB).
pub const MAX_REQUEST_LINE: usize = 1024 * 1024;
/// Replies can be large (`engine.commands` on photocraft is >1 MiB of JSON); allow 32 MiB.
pub const MAX_REPLY_LINE: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    Config(String),
    Io(String),
    Timeout(String),
    Protocol(String),
    Unauthorized(String),
    UnknownMethod(String),
    App { message: String, state: Option<String> },
    Auth(String),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BridgeError::Config(m) => write!(f, "config: {m}"),
            BridgeError::Io(m) => write!(f, "io: {m}"),
            BridgeError::Timeout(m) => write!(f, "timeout: {m}"),
            BridgeError::Protocol(m) => write!(f, "protocol: {m}"),
            BridgeError::Unauthorized(m) => write!(f, "unauthorized: {m}"),
            BridgeError::UnknownMethod(m) => write!(f, "unknown method: {m}"),
            BridgeError::App { message, state } => match state {
                Some(s) => write!(f, "app error ({s}): {message}"),
                None => write!(f, "app error: {message}"),
            },
            BridgeError::Auth(m) => write!(f, "authentication failed: {m}"),
        }
    }
}

impl std::error::Error for BridgeError {}

impl From<std::io::Error> for BridgeError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::TimedOut || e.kind() == std::io::ErrorKind::WouldBlock {
            BridgeError::Timeout(e.to_string())
        } else {
            BridgeError::Io(e.to_string())
        }
    }
}

/// A parsed reply line. `result` may be absent (texturecraft `auth` replies `{"ok":true}`).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Reply {
    #[serde(default)]
    pub id: Value,
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

/// Build one request line (without the trailing newline).
///
/// `top_level` adds the per-request auth field (`token` for most apps, `key` for mailcraft).
pub fn encode_request(
    id: u64,
    method: &str,
    params: &Value,
    top_level: Option<(&str, &str)>,
) -> String {
    let mut obj = Map::new();
    obj.insert("id".to_string(), json!(id));
    obj.insert("method".to_string(), json!(method));
    obj.insert("params".to_string(), params.clone());
    if let Some((field, value)) = top_level {
        obj.insert(field.to_string(), json!(value));
    }
    Value::Object(obj).to_string()
}

/// Build a connection auth frame (`{"id":0,"method":"auth","params":{"token":...}}`).
pub fn encode_auth_frame(token: &str) -> String {
    encode_request(0, "auth", &json!({ "token": token }), None)
}

/// Build an `auth.challenge` request with a client nonce.
pub fn encode_challenge_request(id: u64, client_nonce: &str) -> String {
    encode_request(id, "auth.challenge", &json!({ "clientNonce": client_nonce }), None)
}

/// Build an `auth` proof request.
pub fn encode_proof_request(id: u64, proof: &str) -> String {
    encode_request(id, "auth", &json!({ "proof": proof }), None)
}

/// Parse one reply line. Trailing `\r\n` is tolerated, blank lines are rejected.
pub fn parse_reply(line: &str) -> Result<Reply, BridgeError> {
    let trimmed = line.trim_matches(|c: char| c == '\r' || c == '\n' || c == ' ' || c == '\t');
    if trimmed.is_empty() {
        return Err(BridgeError::Protocol("empty reply line".into()));
    }
    let value: Value = serde_json::from_str(trimmed)
        .map_err(|e| BridgeError::Protocol(format!("invalid JSON reply: {e}")))?;
    let obj = value
        .as_object()
        .ok_or_else(|| BridgeError::Protocol("reply is not a JSON object".into()))?;
    if !obj.get("ok").map(Value::is_boolean).unwrap_or(false) {
        return Err(BridgeError::Protocol("reply has no boolean `ok` field".into()));
    }
    serde_json::from_value(value)
        .map_err(|e| BridgeError::Protocol(format!("malformed reply: {e}")))
}

/// True when the error text is an authentication failure.
pub fn is_auth_error(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    m.contains("unauthorized")
        || m.contains("authenticate first")
        || m.contains("authentication required")
        || m.contains("authentication failed")
        || m.contains("already authenticated")
}

/// True when the error text says the method does not exist.
pub fn is_unknown_method(message: &str) -> bool {
    message.to_ascii_lowercase().contains("unknown method")
}

/// Map a failed reply to a typed error.
pub fn map_reply_error(reply: &Reply) -> BridgeError {
    let message =
        reply.error.clone().unwrap_or_else(|| "request failed with no error message".to_string());
    if is_auth_error(&message) {
        return BridgeError::Unauthorized(message);
    }
    if is_unknown_method(&message) {
        return BridgeError::UnknownMethod(message);
    }
    BridgeError::App { message, state: reply.state.clone() }
}

/// Convert a reply into its result (or a mapped error).
pub fn into_result(reply: Reply) -> Result<Value, BridgeError> {
    if reply.ok {
        Ok(reply.result.unwrap_or(Value::Null))
    } else {
        Err(map_reply_error(&reply))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_plain_request() {
        let line = encode_request(1, "ping", &json!({}), None);
        assert_eq!(line, r#"{"id":1,"method":"ping","params":{}}"#);
        let v: Value = serde_json::from_str(&line).unwrap();
        assert!(v.get("token").is_none());
    }

    #[test]
    fn encodes_top_level_token_and_key() {
        let line = encode_request(7, "engine.commands", &json!({}), Some(("token", "abc")));
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["token"], "abc");
        assert_eq!(v["id"], 7);
        let line = encode_request(7, "ping", &json!({}), Some(("key", "def")));
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["key"], "def");
        assert!(v.get("token").is_none());
    }

    #[test]
    fn encodes_auth_frame_and_challenge() {
        let v: Value = serde_json::from_str(&encode_auth_frame("t0k")).unwrap();
        assert_eq!(v["id"], 0);
        assert_eq!(v["method"], "auth");
        assert_eq!(v["params"]["token"], "t0k");

        let v: Value = serde_json::from_str(&encode_challenge_request(1, "ab12")).unwrap();
        assert_eq!(v["method"], "auth.challenge");
        assert_eq!(v["params"]["clientNonce"], "ab12");

        let v: Value = serde_json::from_str(&encode_proof_request(2, "ff")).unwrap();
        assert_eq!(v["method"], "auth");
        assert_eq!(v["params"]["proof"], "ff");
    }

    #[test]
    fn request_line_stays_under_limit() {
        let big = "x".repeat(MAX_REQUEST_LINE - 1000);
        let line = encode_request(1, "cmdline.input", &json!({ "text": big }), None);
        assert!(line.len() < MAX_REQUEST_LINE);
    }

    #[test]
    fn parses_success_and_absent_result() {
        let r = parse_reply(r#"{"id":1,"ok":true,"result":"pong"}"#).unwrap();
        assert_eq!(r.id, json!(1));
        assert!(r.ok);
        assert_eq!(r.result, Some(json!("pong")));

        let r = parse_reply("{\"id\":0,\"ok\":true}\r\n").unwrap();
        assert!(r.ok);
        assert!(r.result.is_none());

        let r = parse_reply(r#"{"id":"h","ok":true,"result":{"png":"aGk="}}"#).unwrap();
        assert_eq!(r.id, json!("h"));
        assert_eq!(r.result.unwrap()["png"], "aGk=");
    }

    #[test]
    fn rejects_non_json_and_missing_ok() {
        assert!(matches!(parse_reply("GET / HTTP/1.1"), Err(BridgeError::Protocol(_))));
        assert!(matches!(parse_reply(""), Err(BridgeError::Protocol(_))));
        assert!(matches!(parse_reply(r#"{"id":1,"result":1}"#), Err(BridgeError::Protocol(_))));
        assert!(matches!(parse_reply("[1,2]"), Err(BridgeError::Protocol(_))));
    }

    #[test]
    fn maps_unauthorized() {
        let r = parse_reply(
            r#"{"error":"unauthorized: missing or invalid control token","ok":false,"state":"not-run"}"#,
        )
        .unwrap();
        match into_result(r).unwrap_err() {
            BridgeError::Unauthorized(m) => assert!(m.contains("unauthorized")),
            other => panic!("wrong mapping: {other:?}"),
        }
    }

    #[test]
    fn maps_authenticate_first() {
        let r = parse_reply(
            r#"{"error":"authenticate first: {\"method\":\"auth\",\"params\":{\"token\":…}}","id":"h","ok":false}"#,
        )
        .unwrap();
        assert!(matches!(into_result(r), Err(BridgeError::Unauthorized(_))));
    }

    #[test]
    fn maps_unknown_method_and_keeps_hint() {
        let r = parse_reply(
            r#"{"error":"unknown method `hello`; `control.methods` lists them (docs/control-protocol.md)","id":1,"ok":false}"#,
        )
        .unwrap();
        match into_result(r).unwrap_err() {
            BridgeError::UnknownMethod(m) => assert!(m.contains("hello")),
            other => panic!("wrong mapping: {other:?}"),
        }
    }

    #[test]
    fn maps_app_error_with_state() {
        let r = parse_reply(
            r#"{"error":"screenshot 2 timed out: no frame was presented within 8 s","id":9,"ok":false,"state":"may-have-run"}"#,
        )
        .unwrap();
        match into_result(r).unwrap_err() {
            BridgeError::App { message, state } => {
                assert!(message.contains("screenshot"));
                assert_eq!(state.as_deref(), Some("may-have-run"));
            }
            other => panic!("wrong mapping: {other:?}"),
        }
    }

    #[test]
    fn maps_command_run_missing_id() {
        let r = parse_reply(r#"{"error":"`id` is required","id":2,"ok":false}"#).unwrap();
        match into_result(r).unwrap_err() {
            BridgeError::App { message, state } => {
                assert_eq!(message, "`id` is required");
                assert!(state.is_none());
            }
            other => panic!("wrong mapping: {other:?}"),
        }
    }
}
