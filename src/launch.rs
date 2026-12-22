//! Launching an AppImage window with `--control`, token setup, and the headless `-cli` wrapper.

use std::fs::{self, OpenOptions as FsOpenOptions};
use std::net::{SocketAddr, TcpStream};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::apps::{
    binary_path, cli_binary_path, extract_dir, locate_app, AppSpec, Env, Located, Roots,
};
use crate::auth::{
    managed_token_path, random_hex, read_managed_token, read_token_file, write_token_file,
};
use crate::protocol::BridgeError;
use crate::state::{self, State};

/// Options for `craft-bridge open`.
#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    pub port: Option<u16>,
    pub display: Option<String>,
    pub read_root: Option<PathBuf>,
    pub write_root: Option<PathBuf>,
    pub token: Option<String>,
    pub token_file: Option<PathBuf>,
    pub wait_secs: u64,
    pub extra: Vec<String>,
}

/// Result of `craft-bridge open`.
#[derive(Clone, Debug, Serialize)]
pub struct OpenInfo {
    pub app: String,
    pub version: String,
    pub port: u16,
    pub pid: Option<u32>,
    pub display: Option<String>,
    pub auth: String,
    pub token_source: String,
    pub token_file: Option<PathBuf>,
    pub binary: PathBuf,
    pub log: Option<PathBuf>,
    pub ready: bool,
    pub warnings: Vec<String>,
}

/// Extract an AppImage into `<cache>/apps/<app>-<version>/squashfs-root` if not already there.
pub fn ensure_extracted(located: &Located, env: &Env) -> Result<PathBuf, BridgeError> {
    let dir = extract_dir(located, env);
    let bin = dir.join("usr/bin").join(&located.name);
    if bin.is_file() {
        return Ok(dir);
    }
    let parent =
        dir.parent().ok_or_else(|| BridgeError::Config("bad extract dir".into()))?.to_path_buf();
    fs::create_dir_all(&parent)
        .map_err(|e| BridgeError::Io(format!("mkdir {}: {e}", parent.display())))?;
    let output = Command::new(&located.path)
        .arg("--appimage-extract")
        .current_dir(&parent)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| BridgeError::Io(format!("extract {}: {e}", located.path.display())))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(BridgeError::Config(format!(
            "extracting {} failed: {}",
            located.path.display(),
            stderr.trim().chars().take(400).collect::<String>()
        )));
    }
    if !bin.is_file() {
        return Err(BridgeError::Config(format!(
            "extracted {} but {} is missing",
            located.path.display(),
            bin.display()
        )));
    }
    Ok(dir)
}

fn tcp_open(port: u16) -> bool {
    let addr: SocketAddr = match format!("127.0.0.1:{port}").parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

fn wait_for_token(spec: &AppSpec, port: u16, env: &Env) -> Option<(String, PathBuf, &'static str)> {
    read_managed_token(spec, port, env).or_else(|| {
        managed_token_path(spec, port, env)
            .and_then(|p| read_token_file(&p).ok().map(|t| (t, p, "managed-file")))
    })
}

/// Launch the GUI binary with `--control <port>`, writing/reading tokens per the app's auth
/// shape, then wait (bounded by `wait_secs`) until the port answers and a token is known.
pub fn open_app(
    spec: &AppSpec,
    env: &Env,
    opts: &OpenOptions,
    forced_bin: Option<&Path>,
) -> Result<OpenInfo, BridgeError> {
    if !spec.control {
        return Err(BridgeError::Config(format!(
            "{} has no --control port (headless CLI + MCP only); use: craft-bridge cli {} -- <args>",
            spec.name, spec.name
        )));
    }
    let located = locate_app(spec, env).ok_or_else(|| {
        BridgeError::Config(format!(
            "{} AppImage not found under {}",
            spec.name,
            env.apps_dir.display()
        ))
    })?;
    let port = opts.port.unwrap_or(spec.default_port);
    if port == 0 {
        return Err(BridgeError::Config(
            "--port 0 (free port) is not supported by open; pick a port".into(),
        ));
    }

    let dir = match forced_bin {
        Some(b) => b
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .ok_or_else(|| BridgeError::Config("forced binary is not inside usr/bin".into()))?,
        None => ensure_extracted(&located, env)?,
    };
    let binary = forced_bin.map(Path::to_path_buf).unwrap_or_else(|| binary_path(&located, env));
    if !binary.is_file() {
        return Err(BridgeError::Config(format!("binary missing: {}", binary.display())));
    }

    let mut warnings: Vec<String> = Vec::new();

    // Token strategy: explicit -> bridge-generated (flags/env apps) -> app-managed.
    let mut token: Option<String> = None;
    let mut token_file: Option<PathBuf> = None;
    let mut token_source = String::from("app-managed");
    if let Some(tf) = opts.token_file.as_ref() {
        let t = read_token_file(tf)?;
        token = Some(t);
        token_file = Some(tf.clone());
        token_source = "explicit-file".into();
    } else if let Some(t) = opts.token.as_ref() {
        token = Some(t.trim().to_string());
        token_source = "explicit-token".into();
    } else if spec.token_flag.is_some() || spec.token_env.is_some() {
        let generated = random_hex(32)?;
        let tf = env.tokens_dir().join(format!("{}-{}.token", spec.name, port));
        write_token_file(&tf, &generated)?;
        token = Some(generated);
        token_file = Some(tf);
        token_source = "generated".into();
    }

    let mut args: Vec<String> = vec!["--control".into(), port.to_string()];
    if let (Some(flag), Some(tf)) = (spec.token_flag, token_file.as_ref()) {
        args.push(flag.to_string());
        args.push(tf.display().to_string());
    }
    if let Some((read_flag, write_flag)) = spec.roots.flags() {
        if let Some(r) = opts.read_root.as_ref() {
            args.push(read_flag.to_string());
            args.push(r.display().to_string());
        }
        if let Some(w) = opts.write_root.as_ref() {
            args.push(write_flag.to_string());
            args.push(w.display().to_string());
        }
    } else if opts.read_root.is_some() || opts.write_root.is_some() {
        warnings.push(format!(
            "{} has no documented --read-root/--write-root flags; roots ignored",
            spec.name
        ));
    }
    args.extend(opts.extra.iter().cloned());

    let logs_dir = env.logs_dir();
    fs::create_dir_all(&logs_dir)
        .map_err(|e| BridgeError::Io(format!("mkdir {}: {e}", logs_dir.display())))?;
    let log_path = logs_dir.join(format!("{}-{}.log", spec.name, port));
    let log = FsOpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|e| BridgeError::Io(format!("open log {}: {e}", log_path.display())))?;
    let log_err = log.try_clone().map_err(|e| BridgeError::Io(format!("clone log handle: {e}")))?;

    let mut cmd = Command::new(&binary);
    cmd.args(&args)
        .env("APPDIR", &dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err));
    if let Some(display) = opts.display.as_ref() {
        cmd.env("DISPLAY", display);
    }
    if let (Some(var), Some(t)) = (spec.token_env, token.as_ref()) {
        cmd.env(var, t);
    }
    if let (Some(var), Some(tf)) = (spec.token_file_env, token_file.as_ref()) {
        cmd.env(var, tf.display().to_string());
    }
    if matches!(spec.token_source, crate::apps::TokenSource::Tmp { .. }) {
        cmd.env("TMPDIR", &env.tmpdir);
    }
    // Detach: own process group, never ties the caller's terminal to the window.
    #[cfg(unix)]
    cmd.process_group(0);
    // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    #[cfg(windows)]
    cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    let child =
        cmd.spawn().map_err(|e| BridgeError::Io(format!("spawn {}: {e}", binary.display())))?;
    let pid = Some(child.id());
    drop(child);

    let mut st = State {
        app: spec.name.to_string(),
        port,
        pid,
        token_file: token_file.clone(),
        token_source: token_source.clone(),
        display: opts.display.clone(),
        log: Some(log_path.clone()),
        binary: Some(binary.clone()),
        started: state::now_unix(),
    };
    state::save(&st, env)?;

    // Wait for the app: port listening and, for app-managed tokens, the token file.
    let wait = if opts.wait_secs == 0 { 15 } else { opts.wait_secs };
    let deadline = Instant::now() + Duration::from_secs(wait);
    let mut ready = false;
    let mut token_seen = token.is_some();
    while Instant::now() < deadline {
        if !token_seen {
            if let Some((_t, p, src)) = wait_for_token(spec, port, env) {
                token_file = Some(p);
                token_source = src.to_string();
                token_seen = true;
                st.token_file = token_file.clone();
                st.token_source = token_source.clone();
                let _ = state::save(&st, env);
            }
        }
        if token_seen && tcp_open(port) {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if !ready && token_seen && tcp_open(port) {
        ready = true;
    }
    if !token_seen {
        warnings.push(format!(
            "no control token found for {} on port {port}; the app may use a token location this bridge does not know",
            spec.name
        ));
    }
    if !ready {
        warnings
            .push(format!("port {port} did not answer within {wait}s; see {}", log_path.display()));
    }

    Ok(OpenInfo {
        app: spec.name.to_string(),
        version: located.version,
        port,
        pid,
        display: opts.display.clone(),
        auth: spec.auth.label().to_string(),
        token_source,
        token_file,
        binary,
        log: Some(log_path),
        ready,
        warnings,
    })
}

/// Run the headless `<app>-cli` inside the extracted AppImage, inheriting stdio.
pub fn run_cli(spec: &AppSpec, env: &Env, args: &[String]) -> Result<i32, BridgeError> {
    let located = locate_app(spec, env).ok_or_else(|| {
        BridgeError::Config(format!(
            "{} AppImage not found under {}",
            spec.name,
            env.apps_dir.display()
        ))
    })?;
    ensure_extracted(&located, env)?;
    let cli = cli_binary_path(&located, env);
    if !cli.is_file() {
        return Err(BridgeError::Config(format!(
            "{} has no headless binary at {}",
            spec.name,
            cli.display()
        )));
    }
    let status = Command::new(&cli)
        .args(args)
        .env("APPDIR", extract_dir(&located, env))
        .status()
        .map_err(|e| BridgeError::Io(format!("spawn {}: {e}", cli.display())))?;
    Ok(status.code().unwrap_or(1))
}

/// Capture `<app>-cli <args>` output (used as the `methods` fallback when the control port is
/// not open).
pub fn capture_cli(spec: &AppSpec, env: &Env, args: &[String]) -> Result<String, BridgeError> {
    let located = locate_app(spec, env).ok_or_else(|| {
        BridgeError::Config(format!(
            "{} AppImage not found under {}",
            spec.name,
            env.apps_dir.display()
        ))
    })?;
    ensure_extracted(&located, env)?;
    let cli = cli_binary_path(&located, env);
    let output = Command::new(&cli)
        .args(args)
        .env("APPDIR", extract_dir(&located, env))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| BridgeError::Io(format!("spawn {}: {e}", cli.display())))?;
    if !output.status.success() {
        return Err(BridgeError::App {
            message: String::from_utf8_lossy(&output.stderr).trim().chars().take(600).collect(),
            state: None,
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Validate that root paths exist so typos are caught before launching a window.
pub fn check_roots(
    spec: &AppSpec,
    read_root: Option<&Path>,
    write_root: Option<&Path>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if spec.roots == Roots::None && (read_root.is_some() || write_root.is_some()) {
        warnings.push(format!("{} has no documented root flags; roots ignored", spec.name));
    }
    for (label, root) in [("read", read_root), ("write", write_root)] {
        if let Some(p) = root {
            if !p.is_dir() {
                warnings.push(format!("--{label}-root {} is not a directory", p.display()));
            }
        }
    }
    warnings
}
