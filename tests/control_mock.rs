//! Integration tests: a mock ArtCraft control server on loopback exercising each auth shape,
//! id matching, error mapping and the per-app adapter table.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use craft_bridge::apps::{find_app, AuthShape};
use craft_bridge::auth::challenge_proof;
use craft_bridge::client::Client;
use craft_bridge::protocol::BridgeError;
use craft_bridge::state;

type Handler = dyn Fn(Value, usize) -> Vec<Value> + Send + Sync;

struct Mock {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    requests: Arc<Mutex<Vec<Value>>>,
}

impl Mock {
    fn start(handler: impl Fn(Value, usize) -> Vec<Value> + Send + Sync + 'static) -> Mock {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let handler: Arc<Handler> = Arc::new(handler);
        let stop2 = stop.clone();
        let requests2 = requests.clone();
        let handle = std::thread::spawn(move || {
            let mut accepted = 0usize;
            let mut conns: Vec<JoinHandle<()>> = Vec::new();
            while !stop2.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let idx = accepted;
                        accepted += 1;
                        let handler = handler.clone();
                        let requests = requests2.clone();
                        let stop = stop2.clone();
                        conns.push(std::thread::spawn(move || {
                            serve_conn(stream, idx, handler, requests, stop);
                        }));
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            for c in conns {
                let _ = c.join();
            }
        });
        Mock { port, stop, handle: Some(handle), requests }
    }

    fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn serve_conn(
    stream: TcpStream,
    idx: usize,
    handler: Arc<Handler>,
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    reader.get_ref().set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue
            }
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => {
                let _ = writeln!(writer, r#"{{"id":null,"ok":false,"error":"invalid json"}}"#);
                break;
            }
        };
        requests.lock().unwrap().push(req.clone());
        let replies = handler(req, idx);
        if replies.is_empty() {
            break;
        }
        for reply in replies {
            let _ = writeln!(writer, "{reply}");
            let _ = writer.flush();
        }
    }
}

fn spec(name: &str) -> &'static craft_bridge::AppSpec {
    find_app(name).unwrap()
}

fn timeout() -> Duration {
    Duration::from_secs(5)
}

// ---------------------------------------------------------------- top-level token (cadcraft)

#[test]
fn toplevel_token_roundtrip_matches_cadcraft() {
    let token = "cad-secret-token";
    let mock = Mock::start(move |req, _| {
        let id = req["id"].clone();
        if req["token"] != json!(token) {
            return vec![
                json!({"id": id, "ok": false, "error": "unauthorized: missing or invalid control token", "state": "not-run"}),
            ];
        }
        match req["method"].as_str().unwrap_or("") {
            "ping" => vec![json!({"id": id, "ok": true, "result": "pong"})],
            "control.methods" => vec![json!({"id": id, "ok": true, "result": [
                {"method": "ping", "params": "{}", "description": "liveness"},
                {"method": "ui.screenshot", "params": "{}", "description": "png"}
            ]})],
            other => vec![
                json!({"id": id, "ok": false, "error": format!("unknown method `{other}`; `control.methods` lists them")}),
            ],
        }
    });

    let (mut client, shape) =
        Client::connect_auto(spec("cadcraft"), mock.port, Some(token), timeout(), None).unwrap();
    assert_eq!(shape, AuthShape::TopLevelToken { field: "token" });
    assert_eq!(client.request("ping", &json!({})).unwrap(), json!("pong"));
    let methods = client.request("control.methods", &json!({})).unwrap();
    assert_eq!(methods.as_array().unwrap().len(), 2);
    match client.request("nope", &json!({})).unwrap_err() {
        BridgeError::UnknownMethod(m) => assert!(m.contains("nope")),
        other => panic!("wrong error: {other:?}"),
    }
    let reqs = mock.requests();
    assert!(reqs.iter().all(|r| r["token"] == json!(token)));
    assert_eq!(reqs[0]["method"], "ping");
    assert_eq!(reqs[0]["params"], json!({}));
    // Ids are sequential numbers starting at 1.
    assert_eq!(reqs[0]["id"], json!(1));
    assert_eq!(reqs[1]["id"], json!(2));
}

#[test]
fn wrong_token_maps_to_unauthorized() {
    let mock = Mock::start(|req, _| {
        vec![
            json!({"id": req["id"], "ok": false, "error": "unauthorized: missing or invalid control token", "state": "not-run"}),
        ]
    });
    let mut client = Client::connect_shape(
        spec("cadcraft"),
        mock.port,
        Some("wrong"),
        AuthShape::TopLevelToken { field: "token" },
        timeout(),
    )
    .unwrap();
    let err = client.request("ping", &json!({})).unwrap_err();
    assert!(matches!(err, BridgeError::Unauthorized(_)), "{err:?}");
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0]["token"], "wrong");
}

// ---------------------------------------------------------------- auth frame (texturecraft)

#[test]
fn auth_frame_then_commands_and_screenshot() {
    let token = "texture-token";
    let png_b64 = format!("iVBORw0KGgo{}", "B".repeat(120));
    let png_b64_for_handler = png_b64.clone();
    let mock = Mock::start(move |req, _| {
        let id = req["id"].clone();
        let method = req["method"].as_str().unwrap_or("");
        if method == "auth" {
            if req["params"]["token"] == json!(token) {
                // Real texturecraft replies {"id":0,"ok":true} with no result field.
                return vec![json!({"id": id, "ok": true})];
            }
            return vec![json!({"id": id, "ok": false, "error": "unauthorized: bad token"})];
        }
        match method {
            "ping" => vec![json!({"id": id, "ok": true, "result": "pong"})],
            "ui.screenshot" => vec![
                json!({"id": id, "ok": true, "result": {"height": 1000, "png": png_b64_for_handler}}),
            ],
            "command.run" => vec![
                json!({"id": id, "ok": true, "result": {"id": req["params"]["id"], "params": req["params"]["params"]}}),
            ],
            "hello" => vec![
                json!({"id": id, "ok": false, "error": "authenticate first: {\"method\":\"auth\",\"params\":{\"token\":…}}"}),
            ],
            _ => vec![json!({"id": id, "ok": false, "error": "unknown method"})],
        }
    });

    let (mut client, shape) =
        Client::connect_auto(spec("texturecraft"), mock.port, Some(token), timeout(), None)
            .unwrap();
    assert_eq!(shape, AuthShape::AuthFrame);
    assert_eq!(client.request("ping", &json!({})).unwrap(), "pong");
    let shot = client.request("ui.screenshot", &json!({})).unwrap();
    assert_eq!(craft_bridge::find_screenshot_base64(&shot).as_deref(), Some(png_b64.as_str()));
    let run =
        client.request("command.run", &json!({"id": "project.inspect", "params": {}})).unwrap();
    assert_eq!(run["id"], "project.inspect");

    let reqs = mock.requests();
    assert_eq!(reqs[0]["method"], "auth");
    assert_eq!(reqs[0]["params"]["token"], token);
    assert_eq!(reqs[0]["id"], json!(0));
    for r in &reqs[1..] {
        assert!(r.get("token").is_none(), "auth-frame requests carry no token field");
    }
}

// ---------------------------------------------------------------- challenge + HMAC (photocraft)

#[test]
fn challenge_hmac_handshake_and_engine_execute() {
    let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let label = "photocraft-control-v1";
    let server_nonce = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let client_nonce: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let cn_state = client_nonce.clone();
    let mock = Mock::start(move |req, _| {
        let id = req["id"].clone();
        let method = req["method"].as_str().unwrap_or("");
        match method {
            "auth.challenge" => {
                let cn = req["params"]["clientNonce"].as_str().unwrap_or("").to_string();
                assert!(cn.chars().all(|c| c.is_ascii_hexdigit()) && !cn.is_empty());
                *cn_state.lock().unwrap() = Some(cn.clone());
                let proof = challenge_proof(token, label, "server", &cn, server_nonce);
                vec![
                    json!({"id": id, "ok": true, "result": {"serverNonce": server_nonce, "serverProof": proof}}),
                ]
            }
            "auth" => {
                let proof = req["params"]["proof"].as_str().unwrap_or("");
                let cn = cn_state.lock().unwrap().clone().unwrap_or_default();
                let expected = challenge_proof(token, label, "client", &cn, server_nonce);
                if proof == expected {
                    vec![json!({"id": id, "ok": true, "result": {"authenticated": true}})]
                } else {
                    vec![json!({"id": id, "ok": false, "error": "unauthorized: bad proof"})]
                }
            }
            "engine.execute" => vec![
                json!({"id": id, "ok": true, "result": {"document": 0, "command": req["params"]["command"]}}),
            ],
            "engine.commands" => vec![
                json!({"id": id, "ok": true, "result": [{"id": "file.new"}, {"id": "app.save"}]}),
            ],
            "ping" => vec![json!({"id": id, "ok": false, "error": "unknown method `ping`"})],
            other => {
                vec![json!({"id": id, "ok": false, "error": format!("unknown method `{other}`")})]
            }
        }
    });

    let (mut client, shape) =
        Client::connect_auto(spec("photocraft"), mock.port, Some(token), timeout(), None).unwrap();
    assert_eq!(shape, AuthShape::Challenge);
    let result = client
        .request("engine.execute", &json!({"command": "file.new", "params": {"width": 640}}))
        .unwrap();
    assert_eq!(result["document"], 0);
    assert_eq!(result["command"], "file.new");
    let cmds = client.request("engine.commands", &json!({})).unwrap();
    assert_eq!(cmds.as_array().unwrap().len(), 2);
    match client.request("ping", &json!({})).unwrap_err() {
        BridgeError::UnknownMethod(_) => {}
        other => panic!("wrong error: {other:?}"),
    }
    let reqs = mock.requests();
    assert_eq!(reqs[0]["method"], "auth.challenge");
    assert_eq!(reqs[1]["method"], "auth");
    assert_eq!(reqs[1]["params"]["proof"].as_str().unwrap().len(), 64);
    assert!(client_nonce.lock().unwrap().is_some());
}

#[test]
fn challenge_rejects_wrong_server_proof_and_falls_back() {
    let token = "tok";
    // Server sends a bogus proof: fingerprint check must fail and the fallback shapes must run.
    let mock = Mock::start(|req, _| {
        let id = req["id"].clone();
        match req["method"].as_str().unwrap_or("") {
            "auth.challenge" => vec![json!({"id": id, "ok": true, "result": {
                "serverNonce": "cccc", "serverProof": "0".repeat(64)
            }})],
            // Fallback shape 2: auth frame is accepted with the token.
            "auth" => vec![json!({"id": id, "ok": true, "result": {"authenticated": true}})],
            "ping" => vec![json!({"id": id, "ok": true, "result": "pong"})],
            _ => vec![json!({"id": id, "ok": false, "error": "unknown method"})],
        }
    });
    let (mut client, shape) =
        Client::connect_auto(spec("photocraft"), mock.port, Some(token), timeout(), None).unwrap();
    assert_eq!(shape, AuthShape::AuthFrame, "bad server proof must reject challenge");
    assert_eq!(client.request("ping", &json!({})).unwrap(), "pong");

    // With the shape forced, the proof mismatch is a hard error.
    let mock2 = Mock::start(|req, _| {
        let id = req["id"].clone();
        vec![
            json!({"id": id, "ok": true, "result": {"serverNonce": "cccc", "serverProof": "0".repeat(64)}}),
        ]
    });
    let err = Client::connect_shape(
        spec("photocraft"),
        mock2.port,
        Some(token),
        AuthShape::Challenge,
        timeout(),
    )
    .unwrap_err();
    match err {
        BridgeError::Auth(m) => assert!(m.contains("server proof mismatch"), "{m}"),
        other => panic!("wrong error: {other:?}"),
    }
}

// ---------------------------------------------------------------- unknown app fallback (solidcraft)

#[test]
fn unknown_auth_shape_falls_through_to_toplevel_token() {
    let token = "solid-token";
    let mock = Mock::start(move |req, _| {
        let id = req["id"].clone();
        let method = req["method"].as_str().unwrap_or("");
        if method == "auth.challenge" || method == "auth" {
            return vec![
                json!({"id": id, "ok": false, "error": format!("unknown method `{method}`")}),
            ];
        }
        if req["token"] == json!(token) {
            return vec![json!({"id": id, "ok": true, "result": "pong"})];
        }
        vec![
            json!({"id": id, "ok": false, "error": "unauthorized: missing or invalid control token"}),
        ]
    });
    let (mut client, shape) =
        Client::connect_auto(spec("solidcraft"), mock.port, Some(token), timeout(), None).unwrap();
    assert_eq!(shape, AuthShape::TopLevelToken { field: "token" });
    assert_eq!(client.request("ping", &json!({})).unwrap(), "pong");
    let reqs = mock.requests();
    let methods: Vec<&str> = reqs.iter().filter_map(|r| r["method"].as_str()).collect();
    assert_eq!(methods, vec!["auth.challenge", "auth", "ping"]);
}

#[test]
fn no_auth_app_connects_without_token() {
    let mock = Mock::start(|req, _| {
        let id = req["id"].clone();
        vec![json!({"id": id, "ok": true, "result": "pong"})]
    });
    let (mut client, shape) =
        Client::connect_auto(spec("lightcraft"), mock.port, None, timeout(), None).unwrap();
    assert_eq!(shape, AuthShape::None);
    assert_eq!(client.request("ping", &json!({})).unwrap(), "pong");
    let reqs = mock.requests();
    assert!(reqs[0].get("token").is_none());
}

// ---------------------------------------------------------------- framing details

#[test]
fn skips_replies_with_other_ids_and_keeps_order() {
    let mock = Mock::start(|req, _| {
        let id = req["id"].clone();
        vec![
            json!({"id": 999, "ok": true, "result": "stale"}),
            json!({"id": id, "ok": true, "result": "fresh"}),
        ]
    });
    let (mut client, _) =
        Client::connect_auto(spec("lightcraft"), mock.port, None, timeout(), None).unwrap();
    assert_eq!(client.request("noisy", &json!({})).unwrap(), "fresh");
}

#[test]
fn connection_closed_maps_to_io_error() {
    let mock = Mock::start(|_req, _| Vec::new());
    let (mut client, _) =
        Client::connect_auto(spec("lightcraft"), mock.port, None, timeout(), None).unwrap();
    let err = client.request("ping", &json!({})).unwrap_err();
    assert!(matches!(err, BridgeError::Io(_)), "{err:?}");
}

#[test]
fn missing_listener_is_a_clear_error() {
    // Bind then drop to get a port that is almost certainly closed.
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = Client::connect_auto(spec("lightcraft"), port, None, timeout(), None).unwrap_err();
    match err {
        BridgeError::Io(m) => assert!(m.contains("is the app open"), "{m}"),
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn client_times_out_without_reply() {
    let mock = Mock::start(|_req, _| {
        std::thread::sleep(Duration::from_millis(1200));
        Vec::new()
    });
    let started = Instant::now();
    let (mut client, _) =
        Client::connect_auto(spec("lightcraft"), mock.port, None, Duration::from_millis(300), None)
            .unwrap();
    let err = client.request("ping", &json!({})).unwrap_err();
    assert!(matches!(err, BridgeError::Timeout(_)), "{err:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
}

// ---------------------------------------------------------------- table + state

#[test]
fn every_control_app_has_a_usable_profile() {
    for app in craft_bridge::apps::APPS.iter().filter(|a| a.control) {
        assert!(app.default_port > 0, "{}", app.name);
        if app.auth != AuthShape::Unknown {
            assert!(!app.auth.candidates().is_empty(), "{}", app.name);
        }
        if matches!(app.auth, AuthShape::Challenge) {
            assert!(app.challenge_label.is_some(), "{} needs a challenge label", app.name);
            assert!(app.challenge_label.unwrap().ends_with("-control-v1"), "{}", app.name);
        }
    }
}

#[test]
fn state_roundtrip_for_call_resolution() {
    let base = std::env::temp_dir().join(format!("craft-bridge-it-{}", std::process::id()));
    let env = craft_bridge::apps::Env {
        home: base.join("home"),
        cache_dir: base.join("cache"),
        apps_dir: base.join("apps"),
        xdg_runtime_dir: base.join("run"),
        tmpdir: base.join("tmp"),
    };
    std::fs::create_dir_all(env.tokens_dir()).unwrap();
    let tf = env.tokens_dir().join("texturecraft-4630.token");
    craft_bridge::auth::write_token_file(&tf, "it-token").unwrap();
    state::save(
        &state::State {
            app: "texturecraft".into(),
            port: 4630,
            pid: Some(1),
            token_file: Some(tf.clone()),
            token_source: "generated".into(),
            display: None,
            log: None,
            binary: None,
            started: 0,
        },
        &env,
    )
    .unwrap();
    let found = craft_bridge::auth::discover_token(spec("texturecraft"), 4630, &env, None).unwrap();
    assert_eq!(found.token, "it-token");
    assert_eq!(found.source, "state");
    assert_eq!(craft_bridge::resolve_port(spec("texturecraft"), &env, None), 4630);
    assert_eq!(craft_bridge::resolve_port(spec("texturecraft"), &env, Some(1111)), 1111);
    let _ = std::fs::remove_dir_all(base);
}
