//! `craft-bridge` CLI: inventory, open, call, methods, run, shot, cli.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use base64::Engine as _;
use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde_json::{json, Value};

use craft_bridge::apps::{find_app, locate_app, AppSpec, AuthShape, Env, Roots, RunApi};
use craft_bridge::auth::{discover_token, managed_token_path};
use craft_bridge::client::Client;
use craft_bridge::launch::{capture_cli, check_roots, open_app, run_cli, OpenOptions};
use craft_bridge::protocol::BridgeError;
use craft_bridge::{find_screenshot_base64, parse_auth_shape, resolve_port};

#[derive(Parser, Debug)]
#[command(
    name = "craft-bridge",
    version,
    about = "Bridge and control client for the 19 RUST ADOBE (ArtCraft) apps",
    long_about = "Inventory the installed RUST ADOBE AppImages, open one with --control and its token, \
call the loopback JSON-lines control protocol with the app's auth shape, and run the headless \
<app>-cli inside the AppImage. Loopback only; tokens stay in 0600 files."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Clone, Debug)]
struct Common {
    /// Control port (default: last opened state, then <APP>_CONTROL_PORT, then the table default)
    #[arg(long)]
    port: Option<u16>,
    /// Token value (prefer --token-file or bridge discovery; argv is visible in ps)
    #[arg(long)]
    token: Option<String>,
    /// Token file to read
    #[arg(long = "token-file")]
    token_file: Option<PathBuf>,
    /// Auth shape override: auto|token|key|frame|challenge|none
    #[arg(long, default_value = "auto")]
    auth: String,
    /// Reply timeout in seconds
    #[arg(long, default_value_t = 60)]
    timeout: u64,
    /// Override the AppImage root directory
    #[arg(long = "apps-dir")]
    apps_dir: Option<PathBuf>,
    /// Print a JSON envelope instead of the bare result
    #[arg(long)]
    json: bool,
}

impl Common {
    fn env(&self) -> Env {
        let mut env = Env::from_env();
        if let Some(d) = self.apps_dir.as_ref() {
            env.apps_dir = d.clone();
        }
        env
    }

    fn forced_auth(&self) -> Result<Option<AuthShape>, BridgeError> {
        parse_auth_shape(&self.auth)
    }

    fn duration(&self) -> Duration {
        Duration::from_secs(self.timeout.max(1))
    }
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Inventory: every app, version, path, control support, auth shape, CLI verbs
    Apps {
        /// Print JSON instead of a table
        #[arg(long)]
        json: bool,
        /// Override the AppImage root directory
        #[arg(long = "apps-dir")]
        apps_dir: Option<PathBuf>,
    },
    /// Launch an app with --control <port> and set up its token per the app's auth shape
    Open {
        app: String,
        #[arg(long)]
        port: Option<u16>,
        /// DISPLAY for the window (e.g. :0 or :97 for Xvfb)
        #[arg(long)]
        display: Option<String>,
        /// Confine the app to this read root (when the app supports roots)
        #[arg(long = "read-root")]
        read_root: Option<PathBuf>,
        /// Confine the app to this write root (when the app supports roots)
        #[arg(long = "write-root")]
        write_root: Option<PathBuf>,
        /// Explicit token (default: generated for flag/env apps, read for app-managed apps)
        #[arg(long)]
        token: Option<String>,
        /// Token file to pass to the app (--control-token-file) or read
        #[arg(long = "token-file")]
        token_file: Option<PathBuf>,
        /// Seconds to wait for the port and token (default 15)
        #[arg(long, default_value_t = 15)]
        wait: u64,
        /// Override the AppImage root directory
        #[arg(long = "apps-dir")]
        apps_dir: Option<PathBuf>,
        /// Extra args passed to the app after the control flags
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        extra: Vec<String>,
    },
    /// Call one control method: craft-bridge call <app> <method> [--params JSON]
    Call {
        app: String,
        method: String,
        #[arg(long)]
        params: Option<String>,
        #[command(flatten)]
        common: Common,
    },
    /// List control methods (control.methods / command.list / engine.commands, else -cli commands)
    Methods {
        app: String,
        #[command(flatten)]
        common: Common,
    },
    /// Run an app command id through command.run or engine.execute
    Run {
        app: String,
        command: String,
        #[arg(long)]
        args: Option<String>,
        #[command(flatten)]
        common: Common,
    },
    /// Save ui.screenshot (base64 PNG) to a file
    Shot {
        app: String,
        #[arg(long)]
        out: PathBuf,
        /// Screenshot method name (default ui.screenshot)
        #[arg(long)]
        method: Option<String>,
        #[command(flatten)]
        common: Common,
    },
    /// Run the headless <app>-cli inside the AppImage, no display needed
    Cli {
        app: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

struct Session {
    spec: &'static AppSpec,
    port: u16,
    client: Client,
    shape: AuthShape,
}

fn resolve_session(app: &str, common: &Common) -> Result<Session, BridgeError> {
    let spec = find_app(app).ok_or_else(|| {
        BridgeError::Config(format!("unknown app `{app}`; run `craft-bridge apps` for the list"))
    })?;
    let env = common.env();
    let port = resolve_port(spec, &env, common.port);
    let forced = common.forced_auth()?;
    let token = match common.token.as_ref() {
        Some(t) => Some(t.trim().to_string()),
        None => discover_token(spec, port, &env, common.token_file.as_deref()).map(|t| t.token),
    };
    let needs_token = matches!(
        spec.auth,
        AuthShape::TopLevelToken { .. } | AuthShape::AuthFrame | AuthShape::Challenge
    ) && forced != Some(AuthShape::None);
    if token.is_none() && needs_token {
        return Err(BridgeError::Config(format!(
            "no control token for {} on port {port} (looked at env, bridge state/cache and the app's token file); \
open it with `craft-bridge open {}` or pass --token-file",
            spec.name, spec.name
        )));
    }
    let (client, shape) =
        Client::connect_auto(spec, port, token.as_deref(), common.duration(), forced)?;
    Ok(Session { spec, port, client, shape })
}

fn print_result(result: &Value, common: &Common, app: &str, method: &str, session: &Session) {
    if common.json {
        let envelope = json!({
            "app": app,
            "port": session.port,
            "method": method,
            "auth": session.shape.label(),
            "result": result,
        });
        println!("{}", serde_json::to_string_pretty(&envelope).unwrap_or_default());
    } else if let Some(s) = result.as_str() {
        println!("{s}");
    } else {
        println!("{}", serde_json::to_string_pretty(result).unwrap_or_default());
    }
}

fn parse_json_arg(raw: &str, what: &str) -> Result<Value, BridgeError> {
    serde_json::from_str(raw)
        .map_err(|e| BridgeError::Config(format!("{what} is not valid JSON: {e}")))
}

#[derive(Serialize)]
struct AppEntry {
    name: &'static str,
    dir: &'static str,
    version: Option<String>,
    path: Option<PathBuf>,
    installed: bool,
    control: bool,
    auth: &'static str,
    port_env: Option<&'static str>,
    token_env: Option<&'static str>,
    token_file_flag: Option<&'static str>,
    token_path: Option<PathBuf>,
    default_port: u16,
    roots: &'static str,
    run_api: &'static str,
    cli_verbs: &'static str,
    cli_path: Option<PathBuf>,
    extracted: bool,
    notes: &'static str,
}

fn inventory(env: &Env) -> Vec<AppEntry> {
    craft_bridge::apps::APPS
        .iter()
        .map(|spec| {
            let located = locate_app(spec, env);
            let extracted = located
                .as_ref()
                .map(|l| craft_bridge::apps::binary_path(l, env).is_file())
                .unwrap_or(false);
            let token_path = managed_token_path(spec, spec.default_port, env);
            let roots = match spec.roots {
                Roots::None => "none",
                Roots::Automation => "automation",
                Roots::Texture => "read/write",
            };
            let run_api = match spec.run_api {
                RunApi::CommandRun => "command.run",
                RunApi::EngineExecute => "engine.execute",
                RunApi::Try => "command.run|engine.execute",
            };
            AppEntry {
                name: spec.name,
                dir: spec.dir,
                version: located.as_ref().map(|l| l.version.clone()),
                path: located.as_ref().map(|l| l.path.clone()),
                installed: located.is_some(),
                control: spec.control,
                auth: spec.auth.label(),
                port_env: spec.port_env,
                token_env: spec.token_env,
                token_file_flag: spec.token_flag,
                token_path,
                default_port: spec.default_port,
                roots,
                run_api,
                cli_verbs: spec.cli_verbs,
                cli_path: located.as_ref().map(|l| craft_bridge::apps::cli_binary_path(l, env)),
                extracted,
                notes: spec.notes,
            }
        })
        .collect()
}

fn cmd_apps(as_json: bool, apps_dir: Option<PathBuf>) -> Result<i32, BridgeError> {
    let mut env = Env::from_env();
    if let Some(d) = apps_dir {
        env.apps_dir = d;
    }
    let rows = inventory(&env);
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "apps_dir": env.apps_dir,
                "count": rows.len(),
                "installed": rows.iter().filter(|r| r.installed).count(),
                "apps": rows,
            }))
            .unwrap_or_default()
        );
        return Ok(0);
    }
    println!(
        "{:<15} {:<8} {:<7} {:<11} {:<11} PATH",
        "APP", "VERSION", "CONTROL", "AUTH", "DEFAULT"
    );
    for r in &rows {
        println!(
            "{:<15} {:<8} {:<7} {:<11} {:<11} {}",
            r.name,
            r.version.as_deref().unwrap_or("-"),
            if r.control { "yes" } else { "no" },
            r.auth,
            r.default_port,
            r.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(not installed)".into())
        );
    }
    println!(
        "\napps dir: {}  (installed {}/{})",
        env.apps_dir.display(),
        rows.iter().filter(|r| r.installed).count(),
        rows.len()
    );
    Ok(0)
}

fn cmd_open(app: &str, opts: OpenOptions, apps_dir: Option<PathBuf>) -> Result<i32, BridgeError> {
    let spec = find_app(app).ok_or_else(|| {
        BridgeError::Config(format!("unknown app `{app}`; run `craft-bridge apps` for the list"))
    })?;
    let mut env = Env::from_env();
    if let Some(d) = apps_dir {
        env.apps_dir = d;
    }
    let mut warnings = check_roots(spec, opts.read_root.as_deref(), opts.write_root.as_deref());
    let info = open_app(spec, &env, &opts, None)?;
    let mut value =
        serde_json::to_value(&info).map_err(|e| BridgeError::Protocol(e.to_string()))?;
    if let Some(arr) = value.get_mut("warnings").and_then(Value::as_array_mut) {
        for w in warnings.drain(..) {
            arr.push(Value::String(w));
        }
    }
    println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
    Ok(if info.ready { 0 } else { 3 })
}

fn cmd_call(
    app: &str,
    method: &str,
    params: Option<&str>,
    common: &Common,
) -> Result<i32, BridgeError> {
    let params = match params {
        Some(raw) => parse_json_arg(raw, "--params")?,
        None => json!({}),
    };
    let mut session = resolve_session(app, common)?;
    let result = session.client.request(method, &params)?;
    print_result(&result, common, session.spec.name, method, &session);
    Ok(0)
}

fn methods_from_control(session: &mut Session) -> Result<(&'static str, Value), BridgeError> {
    let candidates = ["control.methods", "command.list", "engine.commands"];
    let mut last: Option<BridgeError> = None;
    for method in candidates {
        match session.client.request(method, &json!({})) {
            Ok(result) => return Ok((method, result)),
            Err(BridgeError::UnknownMethod(e)) => {
                last = Some(BridgeError::UnknownMethod(e));
                continue;
            }
            Err(BridgeError::App { message, .. })
                if craft_bridge::protocol::is_unknown_method(&message) =>
            {
                last = Some(BridgeError::UnknownMethod(message));
                continue;
            }
            Err(BridgeError::Unauthorized(e)) => return Err(BridgeError::Unauthorized(e)),
            Err(e) => {
                last = Some(e);
                continue;
            }
        }
    }
    Err(last.unwrap_or_else(|| BridgeError::UnknownMethod("no method list answered".into())))
}

fn cmd_methods(app: &str, common: &Common) -> Result<i32, BridgeError> {
    let spec = find_app(app).ok_or_else(|| {
        BridgeError::Config(format!("unknown app `{app}`; run `craft-bridge apps` for the list"))
    })?;
    let env = common.env();
    match resolve_session(app, common)
        .and_then(|mut s| methods_from_control(&mut s).map(|r| (s.port, r)))
    {
        Ok((port, (source, methods))) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "app": spec.name,
                    "port": port,
                    "source": source,
                    "methods": methods,
                }))
                .unwrap_or_default()
            );
            Ok(0)
        }
        Err(control_err) => {
            // Fallback: the headless CLI lists its commands without a display.
            match capture_cli(spec, &env, &["commands".to_string()]) {
                Ok(text) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "app": spec.name,
                            "source": "cli:commands",
                            "methods": text,
                            "control_error": control_err.to_string(),
                        }))
                        .unwrap_or_default()
                    );
                    Ok(0)
                }
                Err(cli_err) => Err(BridgeError::App {
                    message: format!(
                        "control failed ({control_err}) and `-cli commands` failed ({cli_err})"
                    ),
                    state: None,
                }),
            }
        }
    }
}

fn cmd_run(
    app: &str,
    command: &str,
    args: Option<&str>,
    common: &Common,
) -> Result<i32, BridgeError> {
    let params = match args {
        Some(raw) => parse_json_arg(raw, "--args")?,
        None => json!({}),
    };
    let mut session = resolve_session(app, common)?;
    let (api, result) = match session.spec.run_api {
        RunApi::CommandRun => (
            "command.run",
            session.client.request("command.run", &json!({ "id": command, "params": params }))?,
        ),
        RunApi::EngineExecute => (
            "engine.execute",
            session
                .client
                .request("engine.execute", &json!({ "command": command, "params": params }))?,
        ),
        RunApi::Try => match session
            .client
            .request("command.run", &json!({ "id": command, "params": params }))
        {
            Ok(v) => ("command.run", v),
            Err(BridgeError::UnknownMethod(_)) => (
                "engine.execute",
                session
                    .client
                    .request("engine.execute", &json!({ "command": command, "params": params }))?,
            ),
            Err(e) => return Err(e),
        },
    };
    if common.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "app": session.spec.name,
                "port": session.port,
                "api": api,
                "command": command,
                "result": result,
            }))
            .unwrap_or_default()
        );
    } else if let Some(s) = result.as_str() {
        println!("{s}");
    } else {
        println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    }
    Ok(0)
}

fn cmd_shot(
    app: &str,
    out: &PathBuf,
    method: Option<&str>,
    common: &Common,
) -> Result<i32, BridgeError> {
    let method = method.unwrap_or("ui.screenshot");
    let mut session = resolve_session(app, common)?;
    let result = session.client.request(method, &json!({}))?;
    // Two reply shapes exist: base64 `png` (texturecraft, photocraft) and a `path` the app
    // wrote itself (cadcraft ui.screenshot writes a PNG and returns its path).
    let bytes: Vec<u8> = match find_screenshot_base64(&result) {
        Some(b64) => base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| BridgeError::Protocol(format!("screenshot base64 decode failed: {e}")))?,
        None => {
            let path = result
                .get("path")
                .and_then(Value::as_str)
                .or_else(|| result.get("file").and_then(Value::as_str))
                .ok_or_else(|| {
                    let text = result.to_string();
                    BridgeError::Protocol(format!(
                        "{} returned no base64 PNG or path (result: {})",
                        method,
                        text.chars().take(300).collect::<String>()
                    ))
                })?;
            std::fs::read(path)
                .map_err(|e| BridgeError::Io(format!("read screenshot {path}: {e}")))?
        }
    };
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| BridgeError::Io(format!("mkdir {}: {e}", parent.display())))?;
    }
    std::fs::write(out, &bytes)
        .map_err(|e| BridgeError::Io(format!("write {}: {e}", out.display())))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "app": session.spec.name,
            "port": session.port,
            "method": method,
            "out": out,
            "bytes": bytes.len(),
        }))
        .unwrap_or_default()
    );
    Ok(0)
}

fn run_cmd(cmd: Cmd) -> Result<i32, BridgeError> {
    match cmd {
        Cmd::Apps { json, apps_dir } => cmd_apps(json, apps_dir),
        Cmd::Open {
            app,
            port,
            display,
            read_root,
            write_root,
            token,
            token_file,
            wait,
            apps_dir,
            extra,
        } => {
            let opts = OpenOptions {
                port,
                display,
                read_root,
                write_root,
                token,
                token_file,
                wait_secs: wait,
                extra,
            };
            cmd_open(&app, opts, apps_dir)
        }
        Cmd::Call { app, method, params, common } => {
            cmd_call(&app, &method, params.as_deref(), &common)
        }
        Cmd::Methods { app, common } => cmd_methods(&app, &common),
        Cmd::Run { app, command, args, common } => {
            cmd_run(&app, &command, args.as_deref(), &common)
        }
        Cmd::Shot { app, out, method, common } => cmd_shot(&app, &out, method.as_deref(), &common),
        Cmd::Cli { app, args } => {
            let spec = find_app(&app).ok_or_else(|| {
                BridgeError::Config(format!(
                    "unknown app `{app}`; run `craft-bridge apps` for the list"
                ))
            })?;
            let env = Env::from_env();
            let mut argv = args;
            if argv.first().map(String::as_str) == Some("--") {
                argv.remove(0);
            }
            run_cli(spec, &env, &argv)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run_cmd(cli.cmd) {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("craft-bridge: {e}");
            ExitCode::from(1)
        }
    }
}
