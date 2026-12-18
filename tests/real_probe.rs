//! Gated real probe: starts one installed AppImage on Xvfb :97, authenticates and calls ping.
//! Ignored by default: needs the RUST ADOBE suite and an Xvfb on :97 (or start one yourself).
//! Run with: cargo test --test real_probe -- --ignored --nocapture

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use craft_bridge::apps::{find_app, Env};
use craft_bridge::auth::discover_token;
use craft_bridge::client::Client;
use craft_bridge::launch::{open_app, OpenOptions};

#[test]
#[ignore = "needs Xvfb :97 and installed texturecraft AppImage"]
fn real_texturecraft_open_ping() {
    if !Path::new("/tmp/.X11-unix/X97").exists() {
        eprintln!("skip: no Xvfb on :97 (/tmp/.X11-unix/X97 missing)");
        return;
    }
    let spec = find_app("texturecraft").unwrap();
    let base = std::env::temp_dir().join(format!("craft-bridge-real-{}", std::process::id()));
    let tmp = base.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut env = Env::from_env();
    env.cache_dir = base.join("cache");
    env.tmpdir = tmp;
    let port = 4639;
    let probe_dir = base.join("work");
    std::fs::create_dir_all(&probe_dir).unwrap();
    let opts = OpenOptions {
        port: Some(port),
        display: Some(":97".into()),
        read_root: Some(probe_dir.clone()),
        write_root: Some(probe_dir),
        token: None,
        token_file: None,
        wait_secs: 20,
        extra: Vec::new(),
    };
    let info = open_app(spec, &env, &opts, None).expect("open texturecraft");
    eprintln!("opened: {info:?}");
    assert!(info.ready, "texturecraft control port did not answer");
    let found = discover_token(spec, port, &env, None).expect("token discovered");
    let (mut client, shape) =
        Client::connect_auto(spec, port, Some(&found.token), Duration::from_secs(10), None)
            .expect("connect + auth");
    eprintln!("auth shape: {}", shape.label());
    let pong = client.request("ping", &serde_json::json!({})).expect("ping");
    assert_eq!(pong, serde_json::json!("pong"));
    if let Some(pid) = info.pid {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = std::fs::remove_dir_all(&base);
}
