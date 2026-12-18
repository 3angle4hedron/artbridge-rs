//! Per-app adapter table and AppImage inventory for the 19 RUST ADOBE (ArtCraft) apps.
//!
//! Every fact in the table comes from the 2026-12-18 research pass over the installed
//! AppImages (`incoming/rust-adobe/RUST-ADOBE-RESEARCH.md`). Unknowns are marked
//! [`AuthShape::Unknown`] or `None` token sources instead of being guessed silently.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Folder name of the installed suite under `Projects/AI` (or `Desktop/AI`).
pub const APPS_DIR_NAME: &str = "RUST ADOBE";

/// How the control port authenticates a connection (or each request).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthShape {
    /// Token on every request line at the top level (`token` for most, `key` for mailcraft).
    TopLevelToken { field: &'static str },
    /// First frame is `{"method":"auth","params":{"token":...}}` (texturecraft).
    AuthFrame,
    /// `auth.challenge` -> verify server proof -> `auth {proof}` (HMAC-SHA256).
    Challenge,
    /// No auth on `--control` (lightcraft).
    None,
    /// Auth not probed / not documented; the client tries every shape.
    Unknown,
}

impl AuthShape {
    pub fn label(self) -> &'static str {
        match self {
            AuthShape::TopLevelToken { field: "key" } => "key",
            AuthShape::TopLevelToken { .. } => "token",
            AuthShape::AuthFrame => "auth-frame",
            AuthShape::Challenge => "challenge",
            AuthShape::None => "none",
            AuthShape::Unknown => "unknown",
        }
    }

    /// Shapes to try, in order, for a live connection. `None` means "try unauthenticated".
    pub fn candidates(self) -> Vec<AuthShape> {
        let token = AuthShape::TopLevelToken { field: "token" };
        match self {
            AuthShape::Challenge => vec![AuthShape::Challenge, AuthShape::AuthFrame, token],
            AuthShape::AuthFrame => vec![AuthShape::AuthFrame, AuthShape::Challenge, token],
            AuthShape::TopLevelToken { .. } => {
                vec![self, AuthShape::AuthFrame, AuthShape::Challenge]
            }
            AuthShape::None => vec![AuthShape::None],
            AuthShape::Unknown => {
                vec![AuthShape::Challenge, AuthShape::AuthFrame, token, AuthShape::None]
            }
        }
    }
}

/// Which flags confine filesystem paths on the control channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roots {
    /// No root flags documented.
    None,
    /// `--automation-read-root DIR` / `--automation-write-root DIR`.
    Automation,
    /// TextureCraft: `--read-root DIR` / `--write-root DIR`.
    Texture,
}

impl Roots {
    pub fn flags(self) -> Option<(&'static str, &'static str)> {
        match self {
            Roots::None => None,
            Roots::Automation => Some(("--automation-read-root", "--automation-write-root")),
            Roots::Texture => Some(("--read-root", "--write-root")),
        }
    }
}

/// How the app names or exposes its control token file (relative to a home/runtime dir).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenSource {
    /// No token file known (token comes from env, a flag, or the bridge cache only).
    None,
    /// `$XDG_RUNTIME_DIR/<stem>-control-<port>.token` written by the app.
    Runtime { stem: &'static str },
    /// `$TMPDIR/<stem>-control-<port>.token` written by the app.
    Tmp { stem: &'static str },
    /// JSON file under `$HOME` holding `{ "port": N, "token": "..." }`.
    ConfigJson { path: &'static str, field: &'static str },
    /// Plain token file under `$HOME`; `{port}` is substituted.
    ConfigPath { template: &'static str },
    /// `<settings>/control/<port>.token` under `$HOME`; `{settings}` is substituted.
    Settings { template: &'static str },
    /// `<dir>` under `$HOME` holding `control-key.*` files (mailcraft).
    KeyGlob { dir: &'static str },
    /// Token file path is in an env var (soundcraft prints `SOUNDCRAFT_CONTROL_TOKEN_FILE`).
    EnvFile { var: &'static str },
}

/// Which control method executes an app command id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunApi {
    /// `command.run {id, params}` (texturecraft).
    CommandRun,
    /// `engine.execute {command, params}` (cadcraft, photocraft, filmcraft).
    EngineExecute,
    /// Try `command.run`, then `engine.execute` on `unknown method`.
    Try,
}

/// One app's automation profile.
#[derive(Clone, Copy, Debug)]
pub struct AppSpec {
    pub name: &'static str,
    /// Folder name under the apps directory.
    pub dir: &'static str,
    pub aliases: &'static [&'static str],
    pub control: bool,
    pub port_env: Option<&'static str>,
    pub token_env: Option<&'static str>,
    pub token_file_env: Option<&'static str>,
    /// Flag that accepts a token file (e.g. `--control-token-file`).
    pub token_flag: Option<&'static str>,
    pub token_source: TokenSource,
    pub auth: AuthShape,
    pub roots: Roots,
    pub run_api: RunApi,
    pub default_port: u16,
    /// Prefix for the HMAC challenge label, `<prefix> server` / `<prefix> client`.
    pub challenge_label: Option<&'static str>,
    pub cli_verbs: &'static str,
    pub notes: &'static str,
}

const fn app(
    name: &'static str,
    dir: &'static str,
    aliases: &'static [&'static str],
    default_port: u16,
) -> AppSpec {
    AppSpec {
        name,
        dir,
        aliases,
        control: true,
        port_env: None,
        token_env: None,
        token_file_env: None,
        token_flag: None,
        token_source: TokenSource::None,
        auth: AuthShape::Unknown,
        roots: Roots::None,
        run_api: RunApi::Try,
        default_port,
        challenge_label: None,
        cli_verbs: "",
        notes: "",
    }
}

const TOKEN: AuthShape = AuthShape::TopLevelToken { field: "token" };
const KEY: AuthShape = AuthShape::TopLevelToken { field: "key" };

/// The 19-app table. Ports default to 4600 + index; every app can take `--port`.
pub static APPS: [AppSpec; 19] = [
    AppSpec {
        port_env: Some("ANICRAFT_CONTROL_PORT"),
        token_env: Some("ANICRAFT_CONTROL_TOKEN"),
        token_source: TokenSource::ConfigJson {
            path: ".config/anicraft/control.json",
            field: "token",
        },
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        run_api: RunApi::Try,
        challenge_label: Some("anicraft-control-v1"),
        cli_verbs: "info, render, render-seq, gif, apng, webp, export, commands, run",
        notes: "control.json holds {port,token,pid,version}; env ANICRAFT_CONTROL_TOKEN",
        ..app("anicraft", "Ani Craft", &["ani"], 4600)
    },
    AppSpec {
        port_env: Some("CADCRAFT_CONTROL_PORT"),
        token_source: TokenSource::Runtime { stem: "cadcraft" },
        auth: TOKEN,
        roots: Roots::Automation,
        run_api: RunApi::EngineExecute,
        challenge_label: Some("cadcraft-control-v1"),
        cli_verbs: "info, convert, run, commands, sample, mcp",
        notes: "27 control methods (control.methods, measured), 544 commands; token field on every line",
        ..app("cadcraft", "Cad Craft", &["cad"], 4601)
    },
    AppSpec {
        control: false,
        port_env: None,
        token_source: TokenSource::None,
        auth: AuthShape::None,
        run_api: RunApi::Try,
        cli_verbs: "mcp, setup, doctor, commands, capabilities, triage, report, chat, rebuild, ai",
        notes: "no --control port; headless CLI + MCP only",
        ..app(
            "craft-anything",
            "Craft Anything",
            &["craft", "craftanything", "anything"],
            4602,
        )
    },
    AppSpec {
        port_env: Some("DECKCRAFT_CONTROL_PORT"),
        token_env: Some("DECKCRAFT_CONTROL_TOKEN"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("deckcraft-control-v1"),
        cli_verbs: "info, render, render-transition, convert, run, commands, describe, app, mcp",
        notes: "framework auth; token location unprobed, env token generated by the bridge",
        ..app("deckcraft", "Deck Craft", &["deck"], 4603)
    },
    AppSpec {
        port_env: Some("DESIGNCRAFT_CONTROL_PORT"),
        token_env: Some("DESIGNCRAFT_CONTROL_TOKEN"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("designcraft-control-v1"),
        cli_verbs: "script/run, exportPdf, validate-pdf",
        notes: "--help is treated as a file; framework auth",
        ..app("designcraft", "Design Craft", &["design"], 4604)
    },
    AppSpec {
        port_env: Some("EFFECTCRAFT_CONTROL_PORT"),
        token_env: Some("EFFECTCRAFT_CONTROL_TOKEN"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("effectcraft-control-v1"),
        cli_verbs: "info, commands, exec, run, props/get/set, render-frame, render",
        notes: "framework auth; unknown option --help",
        ..app("effectcraft", "Effect Craft", &["effect", "fx"], 4605)
    },
    AppSpec {
        port_env: Some("FIGCRAFT_CONTROL_PORT"),
        token_env: Some("FIGCRAFT_CONTROL_TOKEN"),
        token_source: TokenSource::Settings {
            template: ".config/figcraft/control/{port}.token",
        },
        auth: TOKEN,
        roots: Roots::Automation,
        challenge_label: Some("figcraft-control-v1"),
        cli_verbs: "info, diff, export, convert, render, run, commands, mcp",
        notes: "token file <settings>/control/<port>.token, env FIGCRAFT_CONTROL_TOKEN (>=32 chars)",
        ..app("figcraft", "Fig Craft", &["fig"], 4606)
    },
    AppSpec {
        port_env: Some("FILMCRAFT_CONTROL_PORT"),
        token_env: Some("FILMCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("FILMCRAFT_CONTROL_TOKEN_FILE"),
        auth: TOKEN,
        roots: Roots::Automation,
        run_api: RunApi::EngineExecute,
        cli_verbs: "exec, run, commands, describe, inspect, import, export, mcp",
        notes: "env token only (64 hex); no token -> no listener; 0.21.1 has no ping/control.methods",
        ..app("filmcraft", "Film Craft", &["film"], 4607)
    },
    AppSpec {
        port_env: Some("GRIDCRAFT_CONTROL_PORT"),
        token_env: Some("GRIDCRAFT_CONTROL_TOKEN"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("gridcraft-control-v1"),
        cli_verbs: "info, convert, eval, cat, check, run, commands, functions, mcp, send",
        notes: "framework auth; --help launches the GUI",
        ..app("gridcraft", "Grid Craft", &["grid", "sheet"], 4608)
    },
    AppSpec {
        port_env: Some("LIGHTCRAFT_CONTROL_PORT"),
        auth: AuthShape::None,
        roots: Roots::None,
        run_api: RunApi::Try,
        cli_verbs: "run, mcp (headless snapshots / --headless)",
        notes: "no auth on --control; docs warn to enable only when needed",
        ..app("lightcraft", "Light Craft", &["light"], 4609)
    },
    AppSpec {
        port_env: Some("MAILCRAFT_CONTROL_PORT"),
        token_source: TokenSource::KeyGlob {
            dir: ".config/mailcraft",
        },
        auth: KEY,
        roots: Roots::None,
        cli_verbs: "info, folders, list, show, import, import-pst, mcp",
        notes: "per-request \"key\" (256-bit hex) written to control-key.<instance>; token dir unprobed",
        ..app("mailcraft", "Mail Craft", &["mail"], 4610)
    },
    AppSpec {
        port_env: Some("MATERIALCRAFT_CONTROL_PORT"),
        token_env: Some("MATERIALCRAFT_CONTROL_TOKEN"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("materialcraft-control-v1"),
        cli_verbs: "info, publish, commands, nodes, run, batch, new, cook, export",
        notes: "64-hex token via MATERIALCRAFT_CONTROL_TOKEN; framework auth",
        ..app("materialcraft", "Material Craft", &["material", "mat"], 4611)
    },
    AppSpec {
        port_env: Some("PDFCRAFT_CONTROL_PORT"),
        token_env: Some("PDFCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("PDFCRAFT_CONTROL_TOKEN_FILE"),
        token_flag: Some("--control-token-file"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("pdfcraft-control-v1"),
        cli_verbs: "info, render, text, edit, combine, extract, audit (13 verbs), mcp",
        notes: "--control-token-file / --control-token; 0 = free port",
        ..app("pdfcraft", "Pdf Craft", &["pdf"], 4612)
    },
    AppSpec {
        port_env: Some("PHOTOCRAFT_CONTROL_PORT"),
        token_env: Some("PHOTOCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("PHOTOCRAFT_CONTROL_TOKEN_FILE"),
        token_flag: Some("--control-token-file"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("photocraft-control-v1"),
        cli_verbs: "convert, info, run, batch, droplet, commands, mcp, serve",
        notes: "challenge verified on 0.24.6; also accepts legacy auth {token}; ping is not a method",
        ..app("photocraft", "Photo Craft", &["photo"], 4613)
    },
    AppSpec {
        port_env: None,
        token_source: TokenSource::None,
        auth: AuthShape::Unknown,
        roots: Roots::None,
        cli_verbs: "run, eval/inspect, check, mcp",
        notes: "auth/control wire format not probed; no env token var in strings",
        ..app("solidcraft", "Solid Craft", &["solid"], 4614)
    },
    AppSpec {
        port_env: Some("SOUNDCRAFT_CONTROL_PORT"),
        token_env: Some("SOUNDCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("SOUNDCRAFT_CONTROL_TOKEN_FILE"),
        token_source: TokenSource::EnvFile {
            var: "SOUNDCRAFT_CONTROL_TOKEN_FILE",
        },
        auth: AuthShape::Unknown,
        roots: Roots::Automation,
        cli_verbs: "info, convert, run, script, commands, describe, app, mcp",
        notes: "token file path printed as SOUNDCRAFT_CONTROL_TOKEN_FILE=...; port may be host:port",
        ..app("soundcraft", "Sound Craft", &["sound", "audio"], 4615)
    },
    AppSpec {
        port_env: Some("TEXTURECRAFT_CONTROL_PORT"),
        token_source: TokenSource::Tmp {
            stem: "texturecraft",
        },
        auth: AuthShape::AuthFrame,
        roots: Roots::Texture,
        run_api: RunApi::CommandRun,
        cli_verbs: "info, commands, run, batch, bake, export, render, new, mcp, serve",
        notes: "connection auth frame; token $TMPDIR/texturecraft-control-<port>.token; command.list/command.run",
        ..app("texturecraft", "Texture Craft", &["texture", "tex"], 4616)
    },
    AppSpec {
        port_env: Some("VECTORCRAFT_CONTROL_PORT"),
        token_env: Some("VECTORCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("VECTORCRAFT_CONTROL_TOKEN_FILE"),
        token_flag: Some("--control-token-file"),
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("vectorcraft-control-v1"),
        cli_verbs: "convert, export, render, run, commands, mcp, plugin, connect",
        notes: "--control-token / --control-token-file; automation roots",
        ..app("vectorcraft", "Vector Craft", &["vector", "vec"], 4617)
    },
    AppSpec {
        port_env: Some("WORDCRAFT_CONTROL_PORT"),
        token_env: Some("WORDCRAFT_CONTROL_TOKEN"),
        token_file_env: Some("WORDCRAFT_CONTROL_TOKEN_FILE"),
        token_flag: Some("--control-token-file"),
        token_source: TokenSource::ConfigPath {
            template: ".config/wordcraft/control-key.local-{port}",
        },
        auth: AuthShape::Challenge,
        roots: Roots::Automation,
        challenge_label: Some("wordcraft-control-v1"),
        cli_verbs: "convert, info, text, inspect, render, run",
        notes: "challenge handshake; token flags or <settings>/control-key.local-<port>",
        ..app("wordcraft", "Word Craft", &["word"], 4618)
    },
];

/// Resolve an app name or alias.
pub fn find_app(name: &str) -> Option<&'static AppSpec> {
    let needle = name.trim().to_ascii_lowercase();
    APPS.iter().find(|a| a.name == needle || a.aliases.iter().any(|x| *x == needle))
}

/// Paths the bridge reads: home, cache, AppImage root, runtime dir, temp dir.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub cache_dir: PathBuf,
    pub apps_dir: PathBuf,
    pub xdg_runtime_dir: PathBuf,
    pub tmpdir: PathBuf,
}

impl Env {
    pub fn from_env() -> Env {
        let home =
            std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home"));
        let cache_dir = std::env::var_os("CRAFT_BRIDGE_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache/craft-bridge"));
        let apps_dir =
            std::env::var_os("CRAFT_BRIDGE_APPS_DIR").map(PathBuf::from).unwrap_or_else(|| {
                let primary = home.join("Projects/AI").join(APPS_DIR_NAME);
                if primary.is_dir() {
                    primary
                } else {
                    home.join("Desktop/AI").join(APPS_DIR_NAME)
                }
            });
        let xdg_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let tmpdir =
            std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        Env { home, cache_dir, apps_dir, xdg_runtime_dir, tmpdir }
    }

    pub fn state_dir(&self) -> PathBuf {
        self.cache_dir.join("state")
    }

    pub fn tokens_dir(&self) -> PathBuf {
        self.cache_dir.join("tokens")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.cache_dir.join("logs")
    }

    pub fn apps_cache_dir(&self) -> PathBuf {
        self.cache_dir.join("apps")
    }
}

/// An app located on disk.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Located {
    pub name: String,
    pub dir: String,
    pub version: String,
    pub path: PathBuf,
}

/// Version parsed from `<app>-<ver>-linux-x86_64.AppImage`.
pub fn version_from_filename(name: &str, file_name: &str) -> Option<String> {
    let prefix = format!("{name}-");
    let rest = file_name.strip_prefix(&prefix)?;
    let rest =
        rest.strip_suffix("-linux-x86_64.AppImage").or_else(|| rest.strip_suffix(".AppImage"))?;
    if rest.is_empty() {
        None
    } else {
        Some(rest.to_string())
    }
}

/// Find the AppImage for one app under the apps directory.
pub fn locate_app(spec: &AppSpec, env: &Env) -> Option<Located> {
    let dir = env.apps_dir.join(spec.dir);
    let entries = std::fs::read_dir(&dir).ok()?;
    let prefix = format!("{}-", spec.name);
    let mut best: Option<Located> = None;
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.starts_with(&prefix) || !fname.ends_with(".AppImage") {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let version = version_from_filename(spec.name, &fname).unwrap_or_default();
        let found =
            Located { name: spec.name.to_string(), dir: spec.dir.to_string(), version, path };
        // Highest version wins when several AppImages sit in the folder.
        if best.as_ref().map(|b| b.version < found.version).unwrap_or(true) {
            best = Some(found);
        }
    }
    best
}

/// All installed apps in table order (only those found on disk).
pub fn locate_all(env: &Env) -> Vec<Located> {
    APPS.iter().filter_map(|s| locate_app(s, env)).collect()
}

/// Directory where an AppImage is extracted, and the extracted binary paths.
pub fn extract_dir(located: &Located, env: &Env) -> PathBuf {
    let version = if located.version.is_empty() { "unknown" } else { &located.version };
    env.apps_cache_dir().join(format!("{}-{}", located.name, version)).join("squashfs-root")
}

pub fn binary_path(located: &Located, env: &Env) -> PathBuf {
    extract_dir(located, env).join("usr/bin").join(&located.name)
}

pub fn cli_binary_path(located: &Located, env: &Env) -> PathBuf {
    extract_dir(located, env).join("usr/bin").join(format!("{}-cli", located.name))
}

/// True when two paths point at the same file (best effort, no canonicalize requirement).
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_19_apps_and_unique_names() {
        assert_eq!(APPS.len(), 19);
        let mut names: Vec<&str> = APPS.iter().map(|a| a.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 19);
    }

    #[test]
    fn craft_anything_is_the_only_control_less_app() {
        let no_control: Vec<&str> = APPS.iter().filter(|a| !a.control).map(|a| a.name).collect();
        assert_eq!(no_control, vec!["craft-anything"]);
    }

    #[test]
    fn defaults_cover_everything_except_craft_anything() {
        for a in APPS.iter().filter(|a| a.control) {
            assert!(a.default_port >= 4600 && a.default_port < 4700, "{} port", a.name);
            if a.auth == AuthShape::None {
                assert_eq!(a.name, "lightcraft");
            }
            assert!(a.port_env.is_some() || a.name == "solidcraft", "{} env", a.name);
        }
        assert_eq!(find_app("craft").map(|a| a.name), Some("craft-anything"));
    }

    #[test]
    fn aliases_and_names_resolve() {
        assert_eq!(find_app("texturecraft").unwrap().name, "texturecraft");
        assert_eq!(find_app("texture").unwrap().name, "texturecraft");
        assert_eq!(find_app("CAD").unwrap().name, "cadcraft");
        assert!(find_app("nope").is_none());
    }

    #[test]
    fn auth_shapes_per_app_match_research() {
        let shape = |n: &str| find_app(n).unwrap().auth;
        assert_eq!(shape("cadcraft"), TOKEN);
        assert_eq!(shape("filmcraft"), TOKEN);
        assert_eq!(shape("figcraft"), TOKEN);
        assert_eq!(shape("mailcraft"), KEY);
        assert_eq!(shape("texturecraft"), AuthShape::AuthFrame);
        assert_eq!(shape("photocraft"), AuthShape::Challenge);
        assert_eq!(shape("lightcraft"), AuthShape::None);
        assert_eq!(shape("solidcraft"), AuthShape::Unknown);
        assert_eq!(shape("craft-anything"), AuthShape::None);
    }

    #[test]
    fn version_parsing() {
        assert_eq!(
            version_from_filename("anicraft", "anicraft-0.3.0-linux-x86_64.AppImage").as_deref(),
            Some("0.3.0")
        );
        assert_eq!(
            version_from_filename("texturecraft", "texturecraft-0.7.3-linux-x86_64.AppImage")
                .as_deref(),
            Some("0.7.3")
        );
        assert!(version_from_filename("cadcraft", "other-1.0.AppImage").is_none());
    }

    #[test]
    fn auth_frame_candidates_include_fallbacks() {
        let c = AuthShape::AuthFrame.candidates();
        assert_eq!(c[0], AuthShape::AuthFrame);
        assert!(c.contains(&AuthShape::Challenge));
        assert!(c.contains(&TOKEN));
        assert_eq!(AuthShape::None.candidates(), vec![AuthShape::None]);
    }
}
