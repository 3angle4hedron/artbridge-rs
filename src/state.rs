//! Last-opened state per app (`<cache>/state/<app>.json`), used by `call` to find the port
//! and token file of a window the bridge started.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::apps::Env;
use crate::protocol::BridgeError;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub app: String,
    pub port: u16,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub token_file: Option<PathBuf>,
    #[serde(default)]
    pub token_source: String,
    #[serde(default)]
    pub display: Option<String>,
    #[serde(default)]
    pub log: Option<PathBuf>,
    #[serde(default)]
    pub binary: Option<PathBuf>,
    #[serde(default)]
    pub started: u64,
}

pub fn state_path(app: &str, env: &Env) -> PathBuf {
    env.state_dir().join(format!("{app}.json"))
}

pub fn save(state: &State, env: &Env) -> Result<(), BridgeError> {
    let path = state_path(&state.app, env);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| BridgeError::Io(format!("mkdir {}: {e}", parent.display())))?;
    }
    let body = serde_json::to_string_pretty(state)
        .map_err(|e| BridgeError::Protocol(format!("serialize state: {e}")))?;
    fs::write(&path, body).map_err(|e| BridgeError::Io(format!("write {}: {e}", path.display())))
}

pub fn load(app: &str, env: &Env) -> Option<State> {
    let path = state_path(app, env);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads_state() {
        let base = std::env::temp_dir().join(format!(
            "craft-bridge-state-{}-{}",
            std::process::id(),
            now_unix()
        ));
        let env = Env {
            home: base.join("home"),
            cache_dir: base.join("cache"),
            apps_dir: base.join("apps"),
            xdg_runtime_dir: base.join("run"),
            tmpdir: base.join("tmp"),
        };
        let st = State {
            app: "texturecraft".into(),
            port: 4616,
            pid: Some(4242),
            token_file: Some(base.join("tok")),
            token_source: "tmp-token".into(),
            display: Some(":97".into()),
            log: None,
            binary: None,
            started: 123,
        };
        save(&st, &env).unwrap();
        let got = load("texturecraft", &env).unwrap();
        assert_eq!(got.port, 4616);
        assert_eq!(got.pid, Some(4242));
        assert_eq!(got.display.as_deref(), Some(":97"));
        assert!(load("cadcraft", &env).is_none());
        let _ = fs::remove_dir_all(base);
    }
}
