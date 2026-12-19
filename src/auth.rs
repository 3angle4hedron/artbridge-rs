//! Auth primitives: HMAC-SHA256 challenge proofs, token files (0600), token discovery.

use std::fs::{self, OpenOptions};
#[cfg(unix)]
use std::io::Read;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::apps::{AppSpec, Env, TokenSource};
use crate::protocol::BridgeError;
use crate::state;

type HmacSha256 = Hmac<Sha256>;

/// Lowercase hex HMAC-SHA256.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(message);
    hex::encode(mac.finalize().into_bytes())
}

/// The exact message signed in the challenge handshake:
/// `<label> <role>\n<clientNonce>\n<serverNonce>`.
pub fn challenge_message(
    label: &str,
    role: &str,
    client_nonce: &str,
    server_nonce: &str,
) -> String {
    format!("{label} {role}\n{client_nonce}\n{server_nonce}")
}

/// Proof for the challenge handshake. `role` is `server` (what the app must send) or
/// `client` (what we send back in `auth {proof}`).
pub fn challenge_proof(
    token: &str,
    label: &str,
    role: &str,
    client_nonce: &str,
    server_nonce: &str,
) -> String {
    hmac_sha256_hex(
        token.as_bytes(),
        challenge_message(label, role, client_nonce, server_nonce).as_bytes(),
    )
}

/// Constant-time comparison for two ASCII hex strings (case-insensitive).
pub fn proofs_equal(a: &str, b: &str) -> bool {
    let a = a.trim().to_ascii_lowercase();
    let b = b.trim().to_ascii_lowercase();
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Random lowercase hex from the OS CSPRNG (`/dev/urandom` on unix, `getrandom` elsewhere).
pub fn random_hex(bytes: usize) -> Result<String, BridgeError> {
    let mut buf = vec![0u8; bytes];
    #[cfg(unix)]
    {
        let mut f = fs::File::open("/dev/urandom")
            .map_err(|e| BridgeError::Io(format!("open /dev/urandom: {e}")))?;
        f.read_exact(&mut buf).map_err(|e| BridgeError::Io(format!("read /dev/urandom: {e}")))?;
    }
    #[cfg(not(unix))]
    {
        getrandom::getrandom(&mut buf)
            .map_err(|e| BridgeError::Io(format!("getrandom: {e}")))?;
    }
    Ok(hex::encode(buf))
}

/// Challenge label prefix for an app (`photocraft-control-v1` etc.).
pub fn challenge_label(spec: &AppSpec) -> String {
    spec.challenge_label.map(str::to_string).unwrap_or_else(|| format!("{}-control-v1", spec.name))
}

/// Trim a token read from a file (drops newline, whitespace, optional quotes).
pub fn clean_token(raw: &str) -> String {
    raw.trim().trim_matches('"').trim_matches('\'').trim().to_string()
}

/// Read a token file (max 4 KiB) and clean it.
pub fn read_token_file(path: &Path) -> Result<String, BridgeError> {
    let meta =
        fs::metadata(path).map_err(|e| BridgeError::Io(format!("{}: {e}", path.display())))?;
    if meta.len() > 4096 {
        return Err(BridgeError::Config(format!(
            "token file {} is unexpectedly large ({} bytes)",
            path.display(),
            meta.len()
        )));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| BridgeError::Io(format!("{}: {e}", path.display())))?;
    let token = clean_token(&raw);
    if token.is_empty() {
        return Err(BridgeError::Config(format!("token file {} is empty", path.display())));
    }
    Ok(token)
}

/// Write a token file with mode 0600 (parent directories 0700).
pub fn write_token_file(path: &Path, token: &str) -> Result<(), BridgeError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| BridgeError::Io(format!("mkdir {}: {e}", parent.display())))?;
        #[cfg(unix)]
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    let mut opts = OpenOptions::new();
    opts.create(true).write(true).truncate(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut f = opts
        .open(path)
        .map_err(|e| BridgeError::Io(format!("open {}: {e}", path.display())))?;
    writeln!(f, "{token}")
        .map_err(|e| BridgeError::Io(format!("write {}: {e}", path.display())))?;
    // Existing files keep their old mode through OpenOptions; force 0600.
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|e| BridgeError::Io(format!("chmod {}: {e}", path.display())))?;
    Ok(())
}

/// A token plus where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenFound {
    pub token: String,
    pub path: Option<PathBuf>,
    pub source: String,
}

fn read_control_json(path: &Path, field: &str, port: Option<u16>) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    if let Some(p) = port {
        if let Some(found_port) = value.get("port").and_then(|v| v.as_u64()) {
            if found_port != p as u64 {
                return None;
            }
        }
    }
    let token = value.get(field)?.as_str()?;
    let token = clean_token(token);
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

fn expand_template(template: &str, name: &str, port: u16) -> String {
    template.replace("{port}", &port.to_string()).replace("{settings}", &format!(".config/{name}"))
}

fn find_key_glob(dir: &Path, port: u16) -> Option<PathBuf> {
    let suffix = format!("local-{port}");
    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let fname = p.file_name()?.to_string_lossy().to_string();
            if p.is_file() && fname.starts_with("control-key") {
                Some(p)
            } else {
                None
            }
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    if let Some(exact) = candidates
        .iter()
        .find(|p| p.file_name().map(|n| n.to_string_lossy().ends_with(&suffix)).unwrap_or(false))
    {
        return Some(exact.clone());
    }
    candidates.sort_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    candidates.pop()
}

/// Expected path for an app-managed token file, if the app has a fixed location.
pub fn managed_token_path(spec: &AppSpec, port: u16, env: &Env) -> Option<PathBuf> {
    match spec.token_source {
        TokenSource::Runtime { stem } => {
            Some(env.xdg_runtime_dir.join(format!("{stem}-control-{port}.token")))
        }
        TokenSource::Tmp { stem } => Some(env.tmpdir.join(format!("{stem}-control-{port}.token"))),
        TokenSource::ConfigJson { path, .. } => Some(env.home.join(path)),
        TokenSource::ConfigPath { template } => {
            Some(env.home.join(expand_template(template, spec.name, port)))
        }
        TokenSource::Settings { template } => {
            Some(env.home.join(expand_template(template, spec.name, port)))
        }
        TokenSource::EnvFile { .. } => None,
        TokenSource::KeyGlob { .. } => None,
        TokenSource::None => None,
    }
}

/// Read whatever token file belongs to this app/port, using known locations.
pub fn read_managed_token(
    spec: &AppSpec,
    port: u16,
    env: &Env,
) -> Option<(String, PathBuf, &'static str)> {
    match spec.token_source {
        TokenSource::Runtime { stem } => {
            let p = env.xdg_runtime_dir.join(format!("{stem}-control-{port}.token"));
            read_token_file(&p).ok().map(|t| (t, p, "runtime-token"))
        }
        TokenSource::Tmp { stem } => {
            let p = env.tmpdir.join(format!("{stem}-control-{port}.token"));
            read_token_file(&p).ok().map(|t| (t, p, "tmp-token"))
        }
        TokenSource::ConfigJson { path, field } => {
            let p = env.home.join(path);
            read_control_json(&p, field, Some(port)).map(|t| (t, p, "config-json"))
        }
        TokenSource::ConfigPath { template } => {
            let p = env.home.join(expand_template(template, spec.name, port));
            read_token_file(&p).ok().map(|t| (t, p, "config-token"))
        }
        TokenSource::Settings { template } => {
            let p = env.home.join(expand_template(template, spec.name, port));
            read_token_file(&p).ok().map(|t| (t, p, "settings-token"))
        }
        TokenSource::KeyGlob { dir } => {
            let p = find_key_glob(&env.home.join(dir), port)?;
            read_token_file(&p).ok().map(|t| (t, p, "control-key"))
        }
        TokenSource::EnvFile { var } => {
            let p = PathBuf::from(std::env::var_os(var)?);
            read_token_file(&p).ok().map(|t| (t, p, "env-token-file"))
        }
        TokenSource::None => None,
    }
}

/// Discover a token for `spec` on `port`, in priority order:
/// explicit file, env var, bridge state file, bridge token cache, app-managed token file.
pub fn discover_token(
    spec: &AppSpec,
    port: u16,
    env: &Env,
    explicit_file: Option<&Path>,
) -> Option<TokenFound> {
    if let Some(path) = explicit_file {
        if let Ok(token) = read_token_file(path) {
            return Some(TokenFound {
                token,
                path: Some(path.to_path_buf()),
                source: "explicit-file".into(),
            });
        }
    }
    if let Some(var) = spec.token_env {
        if let Ok(raw) = std::env::var(var) {
            let token = clean_token(&raw);
            if !token.is_empty() {
                return Some(TokenFound { token, path: None, source: format!("env:{var}") });
            }
        }
    }
    if let Some(var) = spec.token_file_env {
        if let Ok(raw) = std::env::var(var) {
            let p = PathBuf::from(clean_token(&raw));
            if let Ok(token) = read_token_file(&p) {
                return Some(TokenFound {
                    token,
                    path: Some(p),
                    source: format!("env-file:{var}"),
                });
            }
        }
    }
    if let Some(st) = state::load(spec.name, env) {
        if st.port == port {
            if let Some(tf) = st.token_file.as_ref() {
                if let Ok(token) = read_token_file(tf) {
                    return Some(TokenFound {
                        token,
                        path: Some(tf.clone()),
                        source: "state".into(),
                    });
                }
            }
        }
    }
    let cached = env.tokens_dir().join(format!("{}-{}.token", spec.name, port));
    if let Ok(token) = read_token_file(&cached) {
        return Some(TokenFound { token, path: Some(cached), source: "bridge-cache".into() });
    }
    if let Some((token, path, source)) = read_managed_token(spec, port, env) {
        return Some(TokenFound { token, path: Some(path), source: source.into() });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_env(tag: &str) -> (Env, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "craft-bridge-test-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir_all(base.join("home")).unwrap();
        fs::create_dir_all(base.join("cache")).unwrap();
        fs::create_dir_all(base.join("run")).unwrap();
        fs::create_dir_all(base.join("tmp")).unwrap();
        let env = Env {
            home: base.join("home"),
            cache_dir: base.join("cache"),
            apps_dir: base.join("apps"),
            xdg_runtime_dir: base.join("run"),
            tmpdir: base.join("tmp"),
        };
        (env, base)
    }

    #[test]
    fn hmac_rfc4231_case_2() {
        // RFC 4231 test case 2: key "Jefe", data "what do ya want for nothing?"
        let mac = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(mac, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn challenge_message_and_proof() {
        let label = "photocraft-control-v1";
        let msg = challenge_message(label, "server", "aa", "bb");
        assert_eq!(msg, "photocraft-control-v1 server\naa\nbb");
        let p = challenge_proof(
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            label,
            "client",
            "aa",
            "bb",
        );
        assert_eq!(
            p,
            hmac_sha256_hex(
                b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                b"photocraft-control-v1 client\naa\nbb"
            )
        );
        let s = challenge_proof("tok", label, "server", "aa", "bb");
        assert_ne!(s, p);
        assert_ne!(s, challenge_proof("tok", label, "server", "aa", "bc"));
        assert!(proofs_equal(&s.to_uppercase(), &s));
        assert!(!proofs_equal(&s, &p));
    }

    #[test]
    fn token_file_roundtrip_is_0600() {
        let (env, base) = tmp_env("tokfile");
        let p = env.cache_dir.join("tokens/cadcraft-4601.token");
        write_token_file(&p, "abc123").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert_eq!(read_token_file(&p).unwrap(), "abc123");
        // Re-writing keeps 0600 and replaces content.
        write_token_file(&p, "def456").unwrap();
        assert_eq!(read_token_file(&p).unwrap(), "def456");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn random_hex_has_expected_shape() {
        let a = random_hex(32).unwrap();
        let b = random_hex(32).unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        assert_eq!(random_hex(16).unwrap().len(), 32);
    }

    #[test]
    fn discovers_runtime_token_for_cadcraft() {
        let (env, base) = tmp_env("runtime");
        let spec = crate::apps::find_app("cadcraft").unwrap();
        let p = env.xdg_runtime_dir.join("cadcraft-control-4601.token");
        fs::write(&p, "deadbeef\n").unwrap();
        let found = discover_token(spec, 4601, &env, None).unwrap();
        assert_eq!(found.token, "deadbeef");
        assert_eq!(found.path.as_deref(), Some(p.as_path()));
        assert_eq!(found.source, "runtime-token");
        assert!(read_managed_token(spec, 4602, &env).is_none());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn discovers_tmp_token_for_texturecraft() {
        let (env, base) = tmp_env("tmp");
        let spec = crate::apps::find_app("texturecraft").unwrap();
        let p = env.tmpdir.join("texturecraft-control-4616.token");
        fs::write(&p, "cafebabe").unwrap();
        let found = discover_token(spec, 4616, &env, None).unwrap();
        assert_eq!(found.token, "cafebabe");
        assert_eq!(found.source, "tmp-token");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn discovers_anicraft_control_json_by_port() {
        let (env, base) = tmp_env("anijson");
        let spec = crate::apps::find_app("anicraft").unwrap();
        let p = env.home.join(".config/anicraft/control.json");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, r#"{"port":4600,"token":"12ab","pid":10,"version":"0.3.0"}"#).unwrap();
        let found = discover_token(spec, 4600, &env, None).unwrap();
        assert_eq!(found.token, "12ab");
        assert_eq!(found.source, "config-json");
        // Wrong port in the file: not a token for this port.
        assert!(read_managed_token(spec, 4601, &env).is_none());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn discovers_wordcraft_local_key() {
        let (env, base) = tmp_env("word");
        let spec = crate::apps::find_app("wordcraft").unwrap();
        let p = env.home.join(".config/wordcraft/control-key.local-4618");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "wordtoken").unwrap();
        let found = discover_token(spec, 4618, &env, None).unwrap();
        assert_eq!(found.token, "wordtoken");
        assert_eq!(found.source, "config-token");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn discovers_mailcraft_control_key_glob() {
        let (env, base) = tmp_env("mail");
        let spec = crate::apps::find_app("mailcraft").unwrap();
        let dir = env.home.join(".config/mailcraft");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("control-key.other"), "old").unwrap();
        fs::write(dir.join("control-key.local-4610"), "newkey").unwrap();
        let found = discover_token(spec, 4610, &env, None).unwrap();
        assert_eq!(found.token, "newkey");
        assert_eq!(found.source, "control-key");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn explicit_file_beats_everything() {
        let (env, base) = tmp_env("explicit");
        let spec = crate::apps::find_app("photocraft").unwrap();
        let app_tok = env.tokens_dir().join("photocraft-4613.token");
        write_token_file(&app_tok, "cached").unwrap();
        let explicit = base.join("my.token");
        fs::write(&explicit, "explicit-token").unwrap();
        let found = discover_token(spec, 4613, &env, Some(&explicit)).unwrap();
        assert_eq!(found.token, "explicit-token");
        assert_eq!(found.source, "explicit-file");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn falls_back_to_bridge_cache_file() {
        let (env, base) = tmp_env("cache");
        let spec = crate::apps::find_app("filmcraft").unwrap();
        let p = env.tokens_dir().join("filmcraft-4607.token");
        write_token_file(&p, "64-hex-token").unwrap();
        let found = discover_token(spec, 4607, &env, None).unwrap();
        assert_eq!(found.token, "64-hex-token");
        assert_eq!(found.source, "bridge-cache");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn clean_token_strips_quotes_and_newlines() {
        assert_eq!(clean_token("  \"abc\"\n"), "abc");
        assert_eq!(clean_token("'x'"), "x");
    }
}
