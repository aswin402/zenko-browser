//! Cross-platform Owner-Only NDJSON IPC Server & Single-Instance Forwarder for standalone
//! desktop `zenko-browser` and live Zenko Agent attachment:
//! - **Linux & macOS (`cfg(unix)`)**: Owner-only `0o600` UNIX domain socket (`zenko-browser.sock`)
//!   with kernel peer-UID verification (`SO_PEERCRED` on Linux, `getpeereid` on macOS).
//! - **Windows (`cfg(windows)`)**: Owner-only loopback socket (`127.0.0.1:0`) authenticated with
//!   a per-launch 256-bit random bearer token saved in an owner-only ACL metadata file
//!   (`zenko-browser.ipc.json`). Zero open LAN ports, zero busy-polling.

use crate::protocol::{RpcRequest, RpcResponse};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use zenko_browser_core::{
    ZBROWSER_IPC_CONNECT_TIMEOUT_MS, ZBROWSER_IPC_DISPATCH_ID_BASE, ZBROWSER_IPC_MAX_CLIENTS,
    ZBROWSER_IPC_MAX_LINE_BYTES,
};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::io::AsRawFd;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(unix)]
type ClientStream = UnixStream;
#[cfg(windows)]
type ClientStream = std::net::TcpStream;

type ClientWriter = Arc<Mutex<ClientStream>>;

struct PendingRoute {
    orig_id: u64,
    client_id: u64,
    writer: ClientWriter,
}

static STDOUT_ENABLED: AtomicBool = AtomicBool::new(true);
static STDOUT_LOCK: Mutex<()> = Mutex::new(());
static NEXT_DISPATCH_ID: AtomicU64 = AtomicU64::new(ZBROWSER_IPC_DISPATCH_ID_BASE);
static NEXT_CLIENT_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_CLIENTS: AtomicUsize = AtomicUsize::new(0);
static RESPONSE_ROUTES: OnceLock<Mutex<HashMap<u64, PendingRoute>>> = OnceLock::new();
static EVENT_SINKS: OnceLock<Mutex<Vec<(u64, ClientWriter)>>> = OnceLock::new();
static BOUND_SOCKET: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

#[cfg(target_os = "linux")]
fn verify_peer_same_uid(stream: &UnixStream) -> bool {
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` point to valid initialized stack memory for `getsockopt(SO_PEERCRED)`.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred) as *mut libc::c_void,
            &mut len,
        )
    };
    // SAFETY: `geteuid` is thread-safe and infallible on POSIX.
    rc == 0 && cred.uid == unsafe { libc::geteuid() }
}

#[cfg(target_os = "macos")]
fn verify_peer_same_uid(stream: &UnixStream) -> bool {
    let mut euid: libc::uid_t = u32::MAX;
    let mut egid: libc::gid_t = u32::MAX;
    // SAFETY: `getpeereid` writes peer effective UID/GID into valid stack pointers on macOS.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) };
    // SAFETY: `geteuid` is thread-safe and infallible on POSIX.
    rc == 0 && euid == unsafe { libc::geteuid() }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn verify_peer_same_uid(_stream: &UnixStream) -> bool {
    true
}

/// Constant-time equality comparison for IPC bearer tokens (avoids timing side-channels).
#[cfg_attr(unix, allow(dead_code))]
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(windows)]
fn windows_ipc_meta_path(socket_path: &Path) -> PathBuf {
    let parent = socket_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(zenko_browser_core::ZBROWSER_WINDOWS_IPC_META_FILENAME)
}

#[cfg(windows)]
fn generate_ipc_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Reads a single `\n`-delimited NDJSON line with a strict upper bound (`max_bytes`) so an
/// untrusted peer cannot OOM the browser process with an unbounded line.
fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> io::Result<Option<String>> {
    let mut buf: Vec<u8> = Vec::with_capacity(256);
    loop {
        let avail = reader.fill_buf()?;
        if avail.is_empty() {
            return match buf.is_empty() {
                true => Ok(None),
                false => Ok(Some(String::from_utf8_lossy(&buf).into_owned())),
            };
        }
        if let Some(nl) = avail.iter().position(|&b| b == b'\n') {
            if buf.len().saturating_add(nl) > max_bytes {
                reader.consume(nl + 1);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "IPC frame exceeds maximum allowed size",
                ));
            }
            buf.extend_from_slice(&avail[..nl]);
            reader.consume(nl + 1);
            return Ok(Some(String::from_utf8_lossy(&buf).into_owned()));
        }
        let take = avail.len();
        if buf.len().saturating_add(take) > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "IPC frame exceeds maximum allowed size",
            ));
        }
        buf.extend_from_slice(avail);
        reader.consume(take);
    }
}

struct ActiveClientGuard;
impl Drop for ActiveClientGuard {
    fn drop(&mut self) {
        ACTIVE_CLIENTS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn routes_map() -> &'static Mutex<HashMap<u64, PendingRoute>> {
    RESPONSE_ROUTES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn event_sinks() -> &'static Mutex<Vec<(u64, ClientWriter)>> {
    EVENT_SINKS.get_or_init(|| Mutex::new(Vec::new()))
}

fn bound_socket_slot() -> &'static Mutex<Option<PathBuf>> {
    BOUND_SOCKET.get_or_init(|| Mutex::new(None))
}

/// Controls whether stdout receives NDJSON RPC responses/events (`true` in sidecar mode,
/// `false` in standalone desktop mode so launching from a terminal stays clean).
pub fn set_stdout_rpc_enabled(enabled: bool) {
    STDOUT_ENABLED.store(enabled, Ordering::Relaxed);
}

fn write_line_to_stream(writer: &ClientWriter, line: &str) -> bool {
    let Ok(mut stream) = writer.lock() else {
        return false;
    };
    if writeln!(stream, "{line}").is_err() {
        return false;
    }
    stream.flush().is_ok()
}

pub fn send_stdout_line(val: &Value) {
    if !STDOUT_ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Ok(_guard) = STDOUT_LOCK.lock() else {
        return;
    };
    let mut out = io::stdout().lock();
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

/// Broadcasts an asynchronous browser event (`human_takeover_toggled`, `vault_login_saved`,
/// `web_process_terminated`) to stdout (if sidecar) AND every attached IPC client.
pub fn broadcast_event(val: Value) {
    send_stdout_line(&val);
    let Ok(line) = serde_json::to_string(&val) else {
        return;
    };
    let Ok(mut sinks) = event_sinks().lock() else {
        return;
    };
    sinks.retain(|(_, w)| write_line_to_stream(w, &line));
}

/// Routes an `RpcResponse` back to the exact IPC client that issued it, or to stdout
/// for stdin-originated requests.
pub fn send_rpc_response(mut resp: RpcResponse) {
    let routed = routes_map()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&resp.id));
    if let Some(route) = routed {
        resp.id = route.orig_id;
        if let Ok(line) = serde_json::to_string(&resp) {
            let _ = write_line_to_stream(&route.writer, &line);
        }
        return;
    }
    if let Ok(val) = serde_json::to_value(&resp) {
        send_stdout_line(&val);
    }
}

/// Returns `true` if `req_id` originated from an attached IPC client rather than stdin.
pub fn is_socket_request_id(req_id: u64) -> bool {
    req_id >= ZBROWSER_IPC_DISPATCH_ID_BASE
}

/// Unlinks the bound UNIX socket (or Windows IPC metadata file) on clean shutdown.
pub fn cleanup_bound_socket() {
    if let Ok(mut slot) = bound_socket_slot().lock()
        && let Some(path) = slot.take()
    {
        let _ = std::fs::remove_file(path);
    }
}

fn read_reply_for_id<R: BufRead>(reader: &mut R, want_id: u64) -> Option<Value> {
    for _ in 0..8 {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                if let Ok(val) = serde_json::from_str::<Value>(&line)
                    && val.get("id").and_then(Value::as_u64) == Some(want_id)
                {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn forward_urls_over_stream<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    urls: &[String],
) -> io::Result<bool> {
    let mut handshake = String::new();
    if reader.read_line(&mut handshake)? == 0 {
        return Ok(false);
    }
    let Ok(hs_val) = serde_json::from_str::<Value>(&handshake) else {
        return Ok(false);
    };
    if hs_val.get("ready").and_then(Value::as_bool) != Some(true) {
        return Ok(false);
    }

    let mut req_id = 1u64;
    for raw_url in urls {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            continue;
        }
        let frame = json!({
            "id": req_id,
            "method": "open_url",
            "params": { "url": trimmed },
        });
        req_id += 1;
        writeln!(writer, "{frame}")?;
        writer.flush()?;
        let _ = read_reply_for_id(reader, req_id - 1);
    }

    let focus_frame = json!({
        "id": req_id,
        "method": "focus_window",
        "params": {},
    });
    writeln!(writer, "{focus_frame}")?;
    writer.flush()?;
    let _ = read_reply_for_id(reader, req_id);
    Ok(true)
}

fn send_single_rpc_over_stream<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    method: &str,
    params: &Value,
) -> io::Result<Option<Value>> {
    let mut handshake = String::new();
    if reader.read_line(&mut handshake)? == 0 {
        return Ok(None);
    }
    let Ok(hs_val) = serde_json::from_str::<Value>(&handshake) else {
        return Ok(None);
    };
    if hs_val.get("ready").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }
    let frame = json!({
        "id": 1u64,
        "method": method,
        "params": params,
    });
    writeln!(writer, "{frame}")?;
    writer.flush()?;
    Ok(read_reply_for_id(reader, 1))
}

/// Sends a single RPC method + params to an already-running standalone `zenko-browser`
/// instance over its owner-only IPC socket. Returns `Ok(None)` when no live instance is running.
pub fn try_send_rpc_to_existing_instance(
    socket_path: &Path,
    method: &str,
    params: &Value,
) -> io::Result<Option<Value>> {
    #[cfg(unix)]
    {
        let stream = match UnixStream::connect(socket_path) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        let timeout = Duration::from_secs(15);
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        send_single_rpc_over_stream(&mut reader, &mut writer, method, params)
    }
    #[cfg(windows)]
    {
        let meta_path = windows_ipc_meta_path(socket_path);
        let Ok(raw) = std::fs::read_to_string(&meta_path) else {
            return Ok(None);
        };
        let Ok(meta) = serde_json::from_str::<Value>(&raw) else {
            return Ok(None);
        };
        let (Some(addr), Some(token)) = (
            meta.get("addr").and_then(Value::as_str),
            meta.get("token").and_then(Value::as_str),
        ) else {
            return Ok(None);
        };
        let stream = match std::net::TcpStream::connect(addr) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        let timeout = Duration::from_secs(15);
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        let auth = json!({ "auth": token });
        writeln!(writer, "{auth}")?;
        writer.flush()?;
        send_single_rpc_over_stream(&mut reader, &mut writer, method, params)
    }
}

/// Attempts to forward URLs / focus to an already-running standalone `zenko-browser` instance.
/// Returns `Ok(true)` if forwarded cleanly, `Ok(false)` if no live instance is listening.
pub fn try_forward_to_existing_instance(socket_path: &Path, urls: &[String]) -> io::Result<bool> {
    #[cfg(unix)]
    {
        let stream = match UnixStream::connect(socket_path) {
            Ok(s) => s,
            Err(_) => return Ok(false),
        };
        let timeout = Duration::from_millis(ZBROWSER_IPC_CONNECT_TIMEOUT_MS.max(500));
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        forward_urls_over_stream(&mut reader, &mut writer, urls)
    }
    #[cfg(windows)]
    {
        let meta_path = windows_ipc_meta_path(socket_path);
        let Ok(raw) = std::fs::read_to_string(&meta_path) else {
            return Ok(false);
        };
        let Ok(meta) = serde_json::from_str::<Value>(&raw) else {
            return Ok(false);
        };
        let (Some(addr), Some(token)) = (
            meta.get("addr").and_then(Value::as_str),
            meta.get("token").and_then(Value::as_str),
        ) else {
            return Ok(false);
        };
        let stream = match std::net::TcpStream::connect(addr) {
            Ok(s) => s,
            Err(_) => return Ok(false),
        };
        let timeout = Duration::from_millis(ZBROWSER_IPC_CONNECT_TIMEOUT_MS.max(500));
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        let auth = json!({ "auth": token });
        writeln!(writer, "{auth}")?;
        writer.flush()?;
        forward_urls_over_stream(&mut reader, &mut writer, urls)
    }
}

fn spawn_client_reader<F>(
    read_stream: ClientStream,
    writer: ClientWriter,
    dispatch: Arc<F>,
    client_id: u64,
) where
    F: Fn(RpcRequest) + Send + Sync + 'static,
{
    let spawn_res = std::thread::Builder::new()
        .name(format!("zenko-ipc-c{client_id}"))
        .spawn(move || {
            let _client_guard = ActiveClientGuard;
            let mut reader = BufReader::new(read_stream);
            loop {
                let line = match read_bounded_line(&mut reader, ZBROWSER_IPC_MAX_LINE_BYTES) {
                    Ok(Some(l)) => l,
                    Ok(None) => break,
                    Err(e) => {
                        let err_resp = RpcResponse::err(0, format!("IPC rejected: {e}"));
                        if let Ok(err_line) = serde_json::to_string(&err_resp) {
                            let _ = write_line_to_stream(&writer, &err_line);
                        }
                        break;
                    }
                };
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match serde_json::from_str::<RpcRequest>(trimmed) {
                    Ok(mut req) => {
                        let dispatch_id = NEXT_DISPATCH_ID.fetch_add(1, Ordering::Relaxed);
                        let orig_id = req.id;
                        if let Ok(mut map) = routes_map().lock() {
                            map.insert(
                                dispatch_id,
                                PendingRoute {
                                    orig_id,
                                    client_id,
                                    writer: writer.clone(),
                                },
                            );
                        }
                        req.id = dispatch_id;
                        dispatch(req);
                    }
                    Err(e) => {
                        let err_resp = RpcResponse::err(0, format!("invalid RPC JSON: {e}"));
                        if let Ok(err_line) = serde_json::to_string(&err_resp) {
                            let _ = write_line_to_stream(&writer, &err_line);
                        }
                    }
                }
            }
            if let Ok(mut sinks) = event_sinks().lock() {
                sinks.retain(|(id, _)| *id != client_id);
            }
            if let Ok(mut map) = routes_map().lock() {
                map.retain(|_, route| route.client_id != client_id);
            }
        });
    if spawn_res.is_err() {
        ACTIVE_CLIENTS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Binds an owner-only IPC listener (`0600` UNIX socket on Linux/macOS; token-authenticated
/// `127.0.0.1` loopback listener on Windows) and spawns a background acceptor thread that
/// feeds NDJSON `RpcRequest` frames into the main UI event loop.
///
/// Returns `Ok(true)` if bound, `Ok(false)` if another live instance already owns the endpoint.
pub fn start_ipc_socket_server<F>(
    socket_path: &Path,
    ready_payload: Value,
    dispatch_rpc: F,
) -> Result<bool, String>
where
    F: Fn(RpcRequest) + Send + Sync + 'static,
{
    #[cfg(unix)]
    {
        if socket_path.exists() {
            if UnixStream::connect(socket_path).is_ok() {
                return Ok(false);
            }
            let _ = std::fs::remove_file(socket_path);
        }
        if let Some(parent) = socket_path.parent() {
            let _ = std::fs::create_dir_all(parent);
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }

        let listener = UnixListener::bind(socket_path)
            .map_err(|e| format!("failed to bind IPC socket {}: {e}", socket_path.display()))?;
        let _ = std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600));
        if let Ok(mut slot) = bound_socket_slot().lock() {
            *slot = Some(socket_path.to_path_buf());
        }

        let dispatch = Arc::new(dispatch_rpc);
        let ready_line = serde_json::to_string(&ready_payload).unwrap_or_else(|_| "{}".into());

        std::thread::Builder::new()
            .name("zenko-browser-ipc".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    let Ok(stream) = incoming else {
                        break;
                    };
                    if !verify_peer_same_uid(&stream) {
                        continue;
                    }
                    if ACTIVE_CLIENTS.load(Ordering::Acquire) >= ZBROWSER_IPC_MAX_CLIENTS {
                        continue;
                    }
                    let Ok(read_stream) = stream.try_clone() else {
                        continue;
                    };
                    let writer = Arc::new(Mutex::new(stream));
                    if !write_line_to_stream(&writer, &ready_line) {
                        continue;
                    }
                    ACTIVE_CLIENTS.fetch_add(1, Ordering::AcqRel);
                    let client_id = NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut sinks) = event_sinks().lock() {
                        sinks.push((client_id, writer.clone()));
                    }
                    spawn_client_reader(read_stream, writer, dispatch.clone(), client_id);
                }
            })
            .map_err(|e| format!("failed to spawn IPC acceptor thread: {e}"))?;

        Ok(true)
    }

    #[cfg(windows)]
    {
        let meta_path = windows_ipc_meta_path(socket_path);
        if meta_path.exists()
            && let Ok(raw) = std::fs::read_to_string(&meta_path)
            && let Ok(meta) = serde_json::from_str::<Value>(&raw)
            && let Some(addr) = meta.get("addr").and_then(Value::as_str)
            && std::net::TcpStream::connect(addr).is_ok()
        {
            return Ok(false);
        }
        if let Some(parent) = meta_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let bind_addr = format!("{}:0", zenko_browser_core::ZBROWSER_IPC_LOOPBACK_HOST);
        let listener = std::net::TcpListener::bind(&bind_addr)
            .map_err(|e| format!("failed to bind loopback IPC {bind_addr}: {e}"))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read loopback IPC addr: {e}"))?;
        let token = generate_ipc_token();
        let meta_bytes = serde_json::to_vec_pretty(&json!({
            "addr": local_addr.to_string(),
            "token": token,
            "pid": std::process::id(),
        }))
        .map_err(|e| format!("failed to encode IPC metadata: {e}"))?;
        zenko_browser_core::write_owner_only_atomic(&meta_path, &meta_bytes)
            .map_err(|e| format!("failed to persist IPC metadata: {e}"))?;
        if let Ok(mut slot) = bound_socket_slot().lock() {
            *slot = Some(meta_path);
        }

        let dispatch = Arc::new(dispatch_rpc);
        let ready_line = serde_json::to_string(&ready_payload).unwrap_or_else(|_| "{}".into());

        std::thread::Builder::new()
            .name("zenko-browser-ipc".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    let Ok(stream) = incoming else {
                        break;
                    };
                    if ACTIVE_CLIENTS.load(Ordering::Acquire) >= ZBROWSER_IPC_MAX_CLIENTS {
                        continue;
                    }
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                    let Ok(mut auth_reader) = stream.try_clone().map(BufReader::new) else {
                        continue;
                    };
                    let authed = match read_bounded_line(&mut auth_reader, 1024) {
                        Ok(Some(line)) => serde_json::from_str::<Value>(line.trim())
                            .ok()
                            .and_then(|v| v.get("auth").and_then(Value::as_str).map(str::to_string))
                            .is_some_and(|got| constant_time_eq(got.as_bytes(), token.as_bytes())),
                        _ => false,
                    };
                    if !authed {
                        continue;
                    }
                    let _ = stream.set_read_timeout(None);
                    let Ok(read_stream) = stream.try_clone() else {
                        continue;
                    };
                    let writer = Arc::new(Mutex::new(stream));
                    if !write_line_to_stream(&writer, &ready_line) {
                        continue;
                    }
                    ACTIVE_CLIENTS.fetch_add(1, Ordering::AcqRel);
                    let client_id = NEXT_CLIENT_ID.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut sinks) = event_sinks().lock() {
                        sinks.push((client_id, writer.clone()));
                    }
                    spawn_client_reader(read_stream, writer, dispatch.clone(), client_id);
                }
            })
            .map_err(|e| format!("failed to spawn IPC acceptor thread: {e}"))?;

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_server_enforces_owner_only_permissions_routes_replies_and_forwards_tabs() {
        let tmp = std::env::temp_dir().join(format!(
            "zenko_webkit_ipc_test_{}_{}",
            std::process::id(),
            zenko_browser_core::new_id()
        ));
        std::fs::create_dir_all(&tmp).expect("mkdir");
        let sock = tmp.join("zenko-browser.sock");
        let seen_methods = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_clone = seen_methods.clone();

        let bound = start_ipc_socket_server(
            &sock,
            json!({ "ready": true, "backend": zenko_browser_core::current_native_backend_id(), "standalone": true }),
            move |req| {
                if let Ok(mut v) = seen_clone.lock() {
                    v.push(req.method.clone());
                }
                send_rpc_response(RpcResponse::ok(req.id, json!({ "echo": req.method })));
            },
        )
        .expect("bind");
        assert!(bound);

        #[cfg(unix)]
        {
            let mode = std::fs::metadata(&sock)
                .expect("meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "IPC socket must be owner-only 0600");
        }

        let forwarded = try_forward_to_existing_instance(
            &sock,
            &["https://example.com".to_string()],
        )
        .expect("forward");
        assert!(forwarded);

        let methods = seen_methods.lock().expect("lock").clone();
        assert_eq!(methods, vec!["open_url".to_string(), "focus_window".to_string()]);

        cleanup_bound_socket();
        #[cfg(unix)]
        assert!(!sock.exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn bounded_ipc_reader_rejects_oversized_frames() {
        let mut small = io::Cursor::new(b"{\"ok\":true}\n".to_vec());
        let got = read_bounded_line(&mut small, 64).expect("small ok");
        assert_eq!(got.as_deref(), Some("{\"ok\":true}"));

        let mut huge = io::Cursor::new(vec![b'a'; 128]);
        assert!(read_bounded_line(&mut huge, 32).is_err());
        assert!(constant_time_eq(b"secret123", b"secret123"));
        assert!(!constant_time_eq(b"secret123", b"secret124"));
    }
}
