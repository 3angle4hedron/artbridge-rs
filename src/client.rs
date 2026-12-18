//! Loopback-only JSON-lines control client for the ArtCraft suite.
//!
//! Connects to `127.0.0.1:<port>` only, performs the app's auth handshake (or tries every
//! known shape for `Unknown` apps), sends one request per line and reads replies until the
//! matching `id` arrives.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

use crate::apps::{AppSpec, AuthShape};
use crate::auth::{challenge_label, challenge_proof, proofs_equal, random_hex};
use crate::protocol::{
    encode_auth_frame, encode_challenge_request, encode_proof_request, encode_request, into_result,
    parse_reply, BridgeError, Reply, MAX_REPLY_LINE,
};

/// The only host the client will ever connect to.
pub const LOOPBACK: &str = "127.0.0.1";

/// A connected control client.
#[derive(Debug)]
pub struct Client {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    auth: AuthShape,
    token: Option<String>,
    timeout: Duration,
    next_id: u64,
}

impl Client {
    fn open_stream(
        port: u16,
        connect_timeout: Duration,
        timeout: Duration,
    ) -> Result<TcpStream, BridgeError> {
        let addr: SocketAddr = format!("{LOOPBACK}:{port}")
            .parse()
            .map_err(|e| BridgeError::Config(format!("bad address for port {port}: {e}")))?;
        let stream = TcpStream::connect_timeout(&addr, connect_timeout).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut
                || e.kind() == std::io::ErrorKind::WouldBlock
            {
                BridgeError::Timeout(format!("connect to {addr} timed out"))
            } else {
                BridgeError::Io(format!("connect to {addr}: {e}"))
            }
        })?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        stream.set_nodelay(true).map_err(|e| BridgeError::Io(format!("set_nodelay: {e}")))?;
        Ok(stream)
    }

    fn from_stream(
        stream: TcpStream,
        auth: AuthShape,
        token: Option<String>,
        timeout: Duration,
    ) -> Result<Client, BridgeError> {
        let reader_stream =
            stream.try_clone().map_err(|e| BridgeError::Io(format!("clone stream: {e}")))?;
        Ok(Client {
            writer: stream,
            reader: BufReader::new(reader_stream),
            auth,
            token,
            timeout,
            next_id: 1,
        })
    }

    fn write_line(&mut self, line: &str) -> Result<(), BridgeError> {
        let mut buf = String::with_capacity(line.len() + 1);
        buf.push_str(line);
        buf.push('\n');
        self.writer
            .write_all(buf.as_bytes())
            .map_err(|e| BridgeError::Io(format!("write: {e}")))?;
        self.writer.flush().map_err(|e| BridgeError::Io(format!("flush: {e}")))?;
        Ok(())
    }

    fn read_line(&mut self) -> Result<String, BridgeError> {
        let mut line = String::new();
        let limit = (MAX_REPLY_LINE + 1) as u64;
        let read = (&mut self.reader).take(limit).read_line(&mut line).map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut
                || e.kind() == std::io::ErrorKind::WouldBlock
            {
                BridgeError::Timeout(format!("no reply within {}s", self.timeout.as_secs()))
            } else {
                BridgeError::Io(format!("read: {e}"))
            }
        })?;
        if read == 0 {
            return Err(BridgeError::Io("connection closed by app".into()));
        }
        if line.len() > MAX_REPLY_LINE {
            return Err(BridgeError::Protocol("reply line exceeds 32 MiB".into()));
        }
        Ok(line)
    }

    fn read_reply_for(&mut self, id: &Value) -> Result<Reply, BridgeError> {
        for _ in 0..64 {
            let line = self.read_line()?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = parse_reply(&line)?;
            if &reply.id == id {
                return Ok(reply);
            }
            // Reply for an earlier/later request: skip it (protocol is in-order, ids matter).
        }
        Err(BridgeError::Protocol("too many replies with a non-matching id".into()))
    }

    /// Send one request and return the raw reply struct.
    pub fn request_raw(&mut self, method: &str, params: &Value) -> Result<Reply, BridgeError> {
        let id = self.next_id;
        self.next_id += 1;
        let top_level = match (self.auth, self.token.as_deref()) {
            (AuthShape::TopLevelToken { field }, Some(token)) => Some((field, token)),
            _ => None,
        };
        let line = encode_request(id, method, params, top_level);
        self.write_line(&line)?;
        self.read_reply_for(&json!(id))
    }

    /// Send one request and return `result` (or a mapped error).
    pub fn request(&mut self, method: &str, params: &Value) -> Result<Value, BridgeError> {
        let reply = self.request_raw(method, params)?;
        into_result(reply)
    }

    /// Perform the auth handshake for `shape` on an open connection.
    pub fn authenticate(&mut self, spec: &AppSpec, shape: AuthShape) -> Result<(), BridgeError> {
        match shape {
            AuthShape::TopLevelToken { .. } => Ok(()),
            AuthShape::None => Ok(()),
            AuthShape::AuthFrame => {
                let token = self
                    .token
                    .clone()
                    .ok_or_else(|| BridgeError::Auth("auth frame needs a token".into()))?;
                let line = encode_auth_frame(&token);
                self.write_line(&line)?;
                let reply = self.read_reply_for(&json!(0))?;
                if reply.ok {
                    Ok(())
                } else {
                    Err(BridgeError::Auth(format!(
                        "auth frame rejected: {}",
                        reply.error.unwrap_or_else(|| "no error text".into())
                    )))
                }
            }
            AuthShape::Challenge => {
                let token = self
                    .token
                    .clone()
                    .ok_or_else(|| BridgeError::Auth("challenge handshake needs a token".into()))?;
                let label = challenge_label(spec);
                let client_nonce = random_hex(16)?;
                let id = self.next_id;
                self.next_id += 1;
                let line = encode_challenge_request(id, &client_nonce);
                self.write_line(&line)?;
                let reply = self.read_reply_for(&json!(id))?;
                if !reply.ok {
                    return Err(BridgeError::Auth(format!(
                        "auth.challenge rejected: {}",
                        reply.error.unwrap_or_else(|| "no error text".into())
                    )));
                }
                let result = reply
                    .result
                    .ok_or_else(|| BridgeError::Auth("auth.challenge returned no result".into()))?;
                let server_nonce =
                    result.get("serverNonce").and_then(Value::as_str).ok_or_else(|| {
                        BridgeError::Auth("auth.challenge result has no serverNonce".into())
                    })?;
                let server_proof =
                    result.get("serverProof").and_then(Value::as_str).ok_or_else(|| {
                        BridgeError::Auth("auth.challenge result has no serverProof".into())
                    })?;
                let expected =
                    challenge_proof(&token, &label, "server", &client_nonce, server_nonce);
                if !proofs_equal(server_proof, &expected) {
                    return Err(BridgeError::Auth(
                        "server proof mismatch: the listener does not hold this token".into(),
                    ));
                }
                let proof = challenge_proof(&token, &label, "client", &client_nonce, server_nonce);
                let id = self.next_id;
                self.next_id += 1;
                let line = encode_proof_request(id, &proof);
                self.write_line(&line)?;
                let reply = self.read_reply_for(&json!(id))?;
                if !reply.ok {
                    return Err(BridgeError::Auth(format!(
                        "auth proof rejected: {}",
                        reply.error.unwrap_or_else(|| "no error text".into())
                    )));
                }
                if let Some(Value::Bool(false)) =
                    reply.result.as_ref().and_then(|r| r.get("authenticated"))
                {
                    return Err(BridgeError::Auth("app replied authenticated:false".into()));
                }
                Ok(())
            }
            AuthShape::Unknown => {
                Err(BridgeError::Auth("Unknown is not a concrete auth shape".into()))
            }
        }
    }

    /// Connect and authenticate with one explicit shape.
    pub fn connect_shape(
        spec: &AppSpec,
        port: u16,
        token: Option<&str>,
        shape: AuthShape,
        timeout: Duration,
    ) -> Result<Client, BridgeError> {
        let connect_timeout = Duration::from_secs(5).min(timeout.max(Duration::from_secs(1)));
        let stream = Self::open_stream(port, connect_timeout, timeout)?;
        let mut client = Client::from_stream(stream, shape, token.map(str::to_string), timeout)?;
        client.authenticate(spec, shape)?;
        Ok(client)
    }

    /// Connect, trying the app's known shape first and the other shapes after it.
    /// `forced` pins one shape (`--auth`); otherwise the table's candidates are used.
    pub fn connect_auto(
        spec: &AppSpec,
        port: u16,
        token: Option<&str>,
        timeout: Duration,
        forced: Option<AuthShape>,
    ) -> Result<(Client, AuthShape), BridgeError> {
        // Pre-flight: fail fast when nothing is listening.
        let probe_timeout = Duration::from_secs(3);
        let addr: SocketAddr = format!("{LOOPBACK}:{port}")
            .parse()
            .map_err(|e| BridgeError::Config(format!("bad address for port {port}: {e}")))?;
        match TcpStream::connect_timeout(&addr, probe_timeout) {
            Ok(s) => drop(s),
            Err(e) => {
                return Err(BridgeError::Io(format!(
                    "connect to {addr}: {e} (is the app open with --control {port}?)"
                )))
            }
        }

        let shapes: Vec<AuthShape> = match forced {
            Some(shape) => vec![shape],
            None => spec.auth.candidates(),
        };
        let is_unknown = spec.auth == AuthShape::Unknown && forced.is_none();
        let mut last_err: Option<BridgeError> = None;
        for shape in shapes {
            if matches!(shape, AuthShape::TopLevelToken { .. }) && token.is_none() {
                last_err = Some(BridgeError::Auth(format!(
                    "shape {} needs a token but none was found",
                    shape.label()
                )));
                continue;
            }
            match Self::connect_shape(spec, port, token, shape, timeout) {
                Ok(mut client) => {
                    if shape == AuthShape::None && is_unknown {
                        // Unauthenticated guess: prove the connection actually answers.
                        match client.request("ping", &json!({})) {
                            Ok(_) | Err(BridgeError::UnknownMethod(_)) => {}
                            Err(BridgeError::App { message, .. })
                                if !crate::protocol::is_auth_error(&message) => {}
                            Err(e) => {
                                last_err = Some(e);
                                continue;
                            }
                        }
                    }
                    return Ok((client, shape));
                }
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err
            .unwrap_or_else(|| BridgeError::Auth("no auth shape could authenticate".into())))
    }
}

/// Connect with the best token available for `spec` on `port` and return the client plus the
/// auth shape that worked.
pub fn connect_for(
    spec: &AppSpec,
    port: u16,
    token: Option<&str>,
    timeout: Duration,
    forced: Option<AuthShape>,
) -> Result<(Client, AuthShape), BridgeError> {
    Client::connect_auto(spec, port, token, timeout, forced)
}
