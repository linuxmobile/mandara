//! Direct HTTP client for the local OpenCode service (the shared
//! background server every OpenCode client talks to).
//!
//! The service registers itself in
//! `$XDG_STATE_HOME/opencode/service.json` (`{url, password, pid}`) and
//! authenticates loopback HTTP with Basic auth — user `opencode`, the
//! registration password as the token. OpenCode clients such as Tern spawn
//! their own `opencode serve` process with `OPENCODE_SERVER_PASSWORD` and a
//! random loopback port instead of writing that file; discovery falls back
//! to those live processes through `/proc` so their sessions still show.
//! Talking HTTP directly costs milliseconds per call and, for the event
//! stream, one socket inside this process: no CLI spawns (~200 ms of binary
//! startup each) and no extra daemon. The CLI (`opencode api`) remains the
//! fallback for callers that cannot use this route.
//!
//! Blocking: call off the UI thread. The password is only ever sent to a
//! loopback URL and is never logged.

use std::fs;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use ureq::http::StatusCode;

/// A discovered local service: where it listens, its token, its pid.
pub struct ServiceInfo {
    pub base_url: String,
    password: String,
    username: String,
    pub pid: i64,
}

/// How long a one-shot request may take (loopback answers in
/// milliseconds; this only bounds a wedged service).
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// The largest answer worth parsing (the model catalog is a few hundred
/// KiB; context answers grow with a session's steps).
const MAX_JSON_BYTES: u64 = 4 * 1024 * 1024;
/// How long one event-stream connection may run before the caller
/// reconnects (and re-reads discovery, in case the service restarted
/// on a new port with a new password).
const STREAM_LIFETIME: Duration = Duration::from_secs(3600);
/// The Basic-auth user the service expects.
const AUTH_USER: &str = "opencode";
/// The environment override OpenCode itself honours for the Basic-auth user.
const ENV_USERNAME: &str = "OPENCODE_SERVER_USERNAME";
/// The password a private `opencode serve` process carries in its environment.
const ENV_PASSWORD: &str = "OPENCODE_SERVER_PASSWORD";
/// Linux procfs, where live private servers describe their command line,
/// environment and open sockets.
const PROC_DIR: &str = "/proc";
const PROC_NET_TCP: &str = "/proc/net/tcp";
/// The `st` field of a listening TCP socket in `/proc/net/tcp`.
const TCP_LISTEN_STATE: &str = "0A";
/// Little-endian loopback (`127.0.0.1`) and wildcard (`0.0.0.0`) addresses
/// in `/proc/net/tcp`'s hex address column.
const TCP_IPV4_LOOPBACK: &str = "0100007F";
const TCP_IPV4_ANY: &str = "00000000";
/// `/proc/<pid>/stat`'s start time is field 22, the 20th token after the
/// parenthesised command name.
const STAT_STARTTIME_INDEX: usize = 19;

/// The registration file of the shared background service.
fn service_file() -> Option<std::path::PathBuf> {
    mandara_config::paths::state_dir().parent().map(|p| p.join("opencode").join("service.json"))
}

/// The Basic-auth user for this machine.
fn auth_user() -> String {
    std::env::var(ENV_USERNAME).ok().filter(|user| !user.is_empty()).unwrap_or_else(|| AUTH_USER.to_string())
}

/// Discovers the running local service, if any: the registered shared
/// service first, then a live private `opencode serve` process. Never starts
/// anything.
pub fn discover() -> Option<ServiceInfo> {
    discover_registered().or_else(discover_running)
}

/// The shared service's registration file, when present and its pid is a
/// live opencode process (a reused pid must not pass).
fn discover_registered() -> Option<ServiceInfo> {
    let text = fs::read_to_string(service_file()?).ok()?;
    parse_service_info(&text).filter(|info| pid_is_opencode(info.pid))
}

/// A live private `opencode serve` process: one carrying its loopback
/// password in `OPENCODE_SERVER_PASSWORD` and owning a loopback listener.
/// Newest process first, so the pane most recently opened wins.
fn discover_running() -> Option<ServiceInfo> {
    let mut candidates: Vec<(u64, i64, String, String)> = Vec::new();
    for entry in fs::read_dir(PROC_DIR).ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i64>().ok()) else {
            continue;
        };
        let cmdline = fs::read(format!("{PROC_DIR}/{pid}/cmdline")).unwrap_or_default();
        if !is_opencode_serve(&cmdline) {
            continue;
        }
        let environ = fs::read(format!("{PROC_DIR}/{pid}/environ")).unwrap_or_default();
        let Some(password) = env_value(&environ, ENV_PASSWORD).filter(|value| !value.is_empty()) else {
            continue;
        };
        let username = env_value(&environ, ENV_USERNAME).filter(|value| !value.is_empty()).unwrap_or_else(auth_user);
        let started = process_start_time(pid).unwrap_or(0);
        candidates.push((started, pid, password, username));
    }
    candidates.sort_by_key(|(started, pid, _, _)| (std::cmp::Reverse(*started), std::cmp::Reverse(*pid)));
    for (_, pid, password, username) in candidates {
        if let Some(port) = listening_port(pid) {
            return Some(ServiceInfo { base_url: format!("http://127.0.0.1:{port}"), password, username, pid });
        }
    }
    None
}

/// Parses a registration file's contents. Pure, for tests.
fn parse_service_info(text: &str) -> Option<ServiceInfo> {
    let value: Value = serde_json::from_str(text).ok()?;
    let base_url = loopback_base(value.get("url")?.as_str()?)?;
    let password = value.get("password")?.as_str()?;
    if password.is_empty() {
        return None;
    }
    let pid = value.get("pid")?.as_i64()?;
    (pid > 0).then(|| ServiceInfo { base_url, password: password.to_string(), username: auth_user(), pid })
}

/// Whether a `/proc/<pid>/cmdline` is an `opencode serve` invocation.
fn is_opencode_serve(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|byte| *byte == 0).filter(|arg| !arg.is_empty());
    let Some(first) = args.next() else {
        return false;
    };
    let exe = String::from_utf8_lossy(first);
    let name = exe.rsplit('/').next().unwrap_or(&exe);
    name.starts_with("opencode") && args.any(|arg| arg == b"serve")
}

/// One `KEY=value` entry from a `/proc/<pid>/environ` blob.
fn env_value(environ: &[u8], key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    environ.split(|byte| *byte == 0).find_map(|entry| {
        let text = String::from_utf8_lossy(entry);
        text.strip_prefix(&prefix).map(str::to_string)
    })
}

/// A process's start time in clock ticks since boot, used to pick the
/// newest private server. `None` when the process vanished.
fn process_start_time(pid: i64) -> Option<u64> {
    let stat = fs::read_to_string(format!("{PROC_DIR}/{pid}/stat")).ok()?;
    let tail = stat.rsplit_once(')')?.1;
    tail.split_whitespace().nth(STAT_STARTTIME_INDEX)?.parse().ok()
}

/// One listening TCP socket read from `/proc/net/tcp`.
struct TcpListener {
    port: u16,
    inode: u64,
    loopback: bool,
}

/// Parses listening IPv4 sockets from a `/proc/net/tcp` table.
fn parse_tcp_listeners(table: &str) -> Vec<TcpListener> {
    let mut listeners = Vec::new();
    for line in table.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let (_slot, Some(local), Some(_remote), Some(state)) = (fields.next(), fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        if state != TCP_LISTEN_STATE {
            continue;
        }
        // tx:rx, tr:tm, retrnsmt, uid, timeout all sit between the state and
        // the socket inode.
        let inode = fields.nth(5).and_then(|field| field.parse::<u64>().ok());
        let parsed = local.rsplit_once(':').and_then(|(address, port)| {
            let port = u16::from_str_radix(port, 16).ok()?;
            let loopback = address.eq_ignore_ascii_case(TCP_IPV4_LOOPBACK);
            let local = loopback || address.eq_ignore_ascii_case(TCP_IPV4_ANY);
            (local && port > 0).then_some((port, loopback))
        });
        if let (Some(inode), Some((port, loopback))) = (inode, parsed) {
            listeners.push(TcpListener { port, inode, loopback });
        }
    }
    listeners
}

/// The loopback port a process listens on, from its open socket inodes.
fn listening_port(pid: i64) -> Option<u16> {
    let mut inodes = Vec::new();
    for entry in fs::read_dir(format!("{PROC_DIR}/{pid}/fd")).ok()?.flatten() {
        let Ok(link) = fs::read_link(entry.path()) else {
            continue;
        };
        let Some(text) = link.to_str() else {
            continue;
        };
        let Some(inode) = text.strip_prefix("socket:[").and_then(|rest| rest.strip_suffix(']')) else {
            continue;
        };
        if let Ok(inode) = inode.parse::<u64>() {
            inodes.push(inode);
        }
    }
    let table = fs::read_to_string(PROC_NET_TCP).ok()?;
    parse_tcp_listeners(&table)
        .into_iter()
        .filter(|listener| inodes.contains(&listener.inode))
        .min_by_key(|listener| (!listener.loopback, listener.port))
        .map(|listener| listener.port)
}

/// The loopback base URL from a registration URL, trailing slash gone.
/// Anything not plainly on this machine is refused.
fn loopback_base(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let host = if let Some(after_bracket) = rest.strip_prefix('[') {
        after_bracket.split(']').next()?
    } else {
        rest.split(['/', ':']).next()?
    };
    (host == "127.0.0.1" || host == "localhost" || host == "::1").then(|| url.trim_end_matches('/').to_string())
}

/// Whether `pid` is a live opencode process (`/proc` is Linux, and so is
/// every Mandara desktop).
fn pid_is_opencode(pid: i64) -> bool {
    if pid <= 0 {
        return false;
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    String::from_utf8_lossy(&cmdline).contains("opencode")
}

/// The Authorization header value for a request.
fn authorization(info: &ServiceInfo) -> String {
    format!("Basic {}", base64_encode(format!("{}:{}", info.username, info.password).as_bytes()))
}

/// A one-shot agent: bounded, no redirects, statuses handed back raw.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

/// One GET against the service, parsed as JSON. `None` on any failure
/// (unreachable, refused, oversized, not JSON) — the caller falls back.
pub fn get(info: &ServiceInfo, path: &str) -> Option<Value> {
    let mut response = agent()
        .get(&format!("{}{path}", info.base_url))
        .header("Authorization", authorization(info))
        .call()
        .ok()?;
    if response.status() != StatusCode::OK {
        return None;
    }
    let body = response.body_mut().with_config().limit(MAX_JSON_BYTES).read_to_string().ok()?;
    serde_json::from_str(&body).ok()
}

/// One POST against the service (an action: interrupt, permission reply).
/// True only on a success status.
pub fn post(info: &ServiceInfo, path: &str, body: Option<&str>) -> bool {
    let request = agent().post(&format!("{}{path}", info.base_url)).header("Authorization", authorization(info));
    let response = match body {
        Some(body) => request.send(body),
        None => request.send(&[][..]),
    };
    response.is_ok_and(|r| r.status().is_success())
}

/// Streams the service's event feed (`GET /api/event`, server-sent
/// events) until the stream ends or `stop` is set, handing each parsed
/// `data:` payload to `sink`. Blocks the calling thread; heartbeats
/// keep it waking regularly so a stop lands within one beat. The
/// caller reconnects (re-discovering first) when this returns.
pub fn stream_events(info: &ServiceInfo, stop: &AtomicBool, sink: &mut dyn FnMut(&Value)) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(STREAM_LIFETIME))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let Ok(mut response) = agent
        .get(&format!("{}/api/event", info.base_url))
        .header("Authorization", authorization(info))
        .header("Accept", "text/event-stream")
        .call()
    else {
        return;
    };
    if response.status() != StatusCode::OK {
        return;
    }
    let reader = BufReader::new(response.body_mut().as_reader());
    for line in reader.lines() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(line) = line else { return };
        let Some(data) = line.strip_prefix("data:") else { continue };
        if let Ok(value) = serde_json::from_str::<Value>(data.trim()) {
            sink(&value);
        }
    }
}

/// Whether an event is worth a reconcile poll: session-lifecycle,
/// usage, tool, permission and form events, minus the high-volume
/// deltas that stream a reply token by token.
pub fn event_is_relevant(value: &Value) -> bool {
    let Some(ty) = value.get("type").and_then(|v| v.as_str()) else {
        return false;
    };
    if ty.is_empty() || ty == "server.connected" || ty.ends_with(".delta") {
        return false;
    }
    const SKIP: [&str; 2] = ["session.step.streamed", "session.message.content.updated"];
    !SKIP.contains(&ty)
        && (ty.starts_with("session.") || ty.starts_with("permission.") || ty.starts_with("form.") || ty.starts_with("experimental.job."))
}

/// Standard-alphabet base64 (the Authorization header's encoding).
/// Hand-rolled: six lines of bit packing beats a new dependency.
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn registration_parses_and_refuses_non_loopback() {
        let ok = parse_service_info(r#"{"id":"x","version":"2.5.0","url":"http://127.0.0.1:4096","pid":42,"password":"s3cret"}"#).expect("valid");
        assert_eq!((ok.base_url.as_str(), ok.pid, ok.password.as_str()), ("http://127.0.0.1:4096", 42, "s3cret"));
        assert!(parse_service_info(r#"{"url":"https://example.com","pid":1,"password":"p"}"#).is_none(), "remote refused");
        assert!(parse_service_info(r#"{"url":"http://127.0.0.1:1","pid":0,"password":"p"}"#).is_none(), "no pid");
        assert!(parse_service_info(r#"{"url":"http://127.0.0.1:1","pid":1,"password":""}"#).is_none(), "no password");
        assert_eq!(loopback_base("http://[::1]:4096/").as_deref(), Some("http://[::1]:4096"));
    }

    #[test]
    fn basic_auth_encodes_the_discovered_shape() {
        // `opencode:<password>` — the shape the service accepts (200);
        // bare passwords and empty users answer 401.
        let info = ServiceInfo { base_url: "http://127.0.0.1:1".into(), password: "s3cret".into(), username: "opencode".into(), pid: 1 };
        assert_eq!(authorization(&info), "Basic b3BlbmNvZGU6czNjcmV0");
    }

    #[test]
    fn private_servers_are_found_by_their_environment_and_listener() {
        assert!(is_opencode_serve(b"/usr/bin/opencode\0serve\0--port\x000\0"));
        assert!(is_opencode_serve(b"opencode\0serve\0--service\0"));
        assert!(!is_opencode_serve(b"/usr/bin/opencode\0"));
        assert!(!is_opencode_serve(b"/usr/bin/mandara\0serve\0"));
        assert_eq!(env_value(b"PATH=/bin\0OPENCODE_SERVER_PASSWORD=s3cret\0", ENV_PASSWORD).as_deref(), Some("s3cret"));
        assert_eq!(env_value(b"OPENCODE_SERVER_PASSWORD=\0", ENV_PASSWORD).as_deref(), Some(""));
        assert_eq!(env_value(b"OTHER=1\0", ENV_PASSWORD), None);

        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
             0: 0100007F:CBDF 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 1858 1 0 0 0 0\n\
             1: 0100007F:C0DE 0100007F:1F90 01 00000000:00000000 00:00000000 00000000 1000 0 1127285 1 0 0 0 0\n\
             2: 00000000:14EB 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 3042 1 0 0 0 0\n\
             3: 0200007F:1234 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 999 1 0 0 0 0\n";
        let listeners = parse_tcp_listeners(table);
        assert_eq!(listeners.len(), 2);
        assert_eq!((listeners[0].port, listeners[0].inode, listeners[0].loopback), (0xCBDF, 1858, true));
        assert_eq!((listeners[1].port, listeners[1].inode, listeners[1].loopback), (0x14EB, 3042, false));
    }

    #[test]
    fn event_relevance_keeps_lifecycle_and_drops_deltas() {
        let relevant = |ty: &str| event_is_relevant(&json!({ "type": ty }));
        assert!(relevant("session.usage.updated"));
        assert!(relevant("session.tool.called"));
        assert!(relevant("session.idle"));
        assert!(relevant("session.retry.scheduled"));
        assert!(relevant("permission.asked"));
        assert!(!relevant("session.text.delta"));
        assert!(!relevant("session.reasoning.delta"));
        assert!(!relevant("session.step.streamed"));
        assert!(!relevant("server.connected"));
        assert!(!relevant("tui.toast.show"));
        assert!(!event_relevant_empty());
    }

    fn event_relevant_empty() -> bool {
        event_is_relevant(&json!({}))
    }
}
