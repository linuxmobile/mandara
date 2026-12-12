//! Direct HTTP client for the local OpenCode service (the shared
//! background server every OpenCode client talks to).
//!
//! The service registers itself in
//! `$XDG_STATE_HOME/opencode/service.json` (`{url, password, pid}`) and
//! authenticates loopback HTTP with Basic auth — user `opencode`, the
//! registration password as the token. Talking HTTP directly costs
//! milliseconds per call and, for the event stream, one socket inside
//! this process: no CLI spawns (~200 ms of binary startup each) and no
//! extra daemon. The CLI (`opencode api`) remains the fallback for
//! callers that cannot use this route.
//!
//! Blocking: call off the UI thread. The password is only ever sent to
//! the loopback URL the registration file named, and is never logged.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use ureq::http::StatusCode;

/// A discovered local service: where it listens, its token, its pid.
pub struct ServiceInfo {
    pub base_url: String,
    password: String,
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

/// The registration file of the shared background service.
fn service_file() -> Option<std::path::PathBuf> {
    mandara_config::paths::state_dir().parent().map(|p| p.join("opencode").join("service.json"))
}

/// Discovers the running local service, if any: registration file present,
/// pid alive and really an opencode process (a reused pid must not pass),
/// URL on loopback. Never starts anything.
pub fn discover() -> Option<ServiceInfo> {
    let text = std::fs::read_to_string(service_file()?).ok()?;
    parse_service_info(&text).filter(|info| pid_is_opencode(info.pid))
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
    (pid > 0).then(|| ServiceInfo { base_url, password: password.to_string(), pid })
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
    format!("Basic {}", base64_encode(format!("{AUTH_USER}:{}", info.password).as_bytes()))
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
        let info = ServiceInfo { base_url: "http://127.0.0.1:1".into(), password: "s3cret".into(), pid: 1 };
        assert_eq!(authorization(&info), "Basic b3BlbmNvZGU6czNjcmV0");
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
