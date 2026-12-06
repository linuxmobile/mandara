//! OpenCode Go (Zen) plan meters: `GET https://opencode.ai/zen/go/v1/usage`
//! with a usage-scoped API key (`oc_sk_…`).
//!
//! The answer is three percentages — a rolling five-hour window, the week
//! and the billing month — each with the moment it resets; upstream never
//! reports the amounts behind them. The console's own
//! `/console/api/go/status` answer (money in micro-cents) is parsed too, so
//! a key that only has console access still fills the meters in.
//!
//! One bounded request per poll, no redirects, no key in the address. The
//! key is only ever sent to opencode.ai and is never logged. Blocking:
//! call it off the UI thread.

use std::time::Duration;

use mandara_i18n::{t, tf};
use serde::Serialize;
use ureq::http::{Method, StatusCode};
use serde_json::Value;

use crate::credentials::Secret;
use crate::web_api::{Authorization, Client};

/// The public usage route. It answers a key with usage access only; the
/// console's route needs a full-permission key, so it is not used here.
pub const API: &str = "https://opencode.ai/zen/go/v1/usage";
/// A poll may not hold a worker longer than this.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Meters are a few hundred bytes; the cap only stops abuse.
const MAX_JSON_BYTES: u64 = 64 * 1024;
/// How long to wait after a `429` that carries no `Retry-After`.
pub const DEFAULT_RETRY_SECS: u64 = 900;
/// Above this percentage the next requests may already be refused, so the
/// chip warns and the plugin polls again sooner.
pub const TIGHT_PERCENT: f32 = 90.0;
/// Milliseconds in a second, for an upstream that answers epoch millis.
const MILLIS: f64 = 1000.0;
/// Above this a bare number is epoch milliseconds, not seconds.
const MILLIS_THRESHOLD: f64 = 1.0e12;

/// One of the plan's three limits, in the order upstream names them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The rolling window (five hours), the plan's shortest.
    Rolling,
    Weekly,
    Monthly,
}

impl Kind {
    /// The three limits in the order the panel shows them.
    pub const ALL: [Self; 3] = [Self::Rolling, Self::Weekly, Self::Monthly];

    /// A stable id for commands and settings (`5h`, `week`, `month`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Rolling => "5h",
            Self::Weekly => "week",
            Self::Monthly => "month",
        }
    }
}

/// One limit: how much of it is spent and when it starts over.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Window {
    pub kind: Kind,
    /// Percentage of the limit used, 0–100.
    pub percent: f32,
    /// Upstream says this window now refuses requests.
    pub exhausted: bool,
    /// Unix seconds; `None` when upstream didn't say.
    pub resets_at: Option<i64>,
}

impl Window {
    /// Close enough to the limit that the next requests may be refused.
    pub fn tight(&self) -> bool {
        self.exhausted || self.percent >= TIGHT_PERCENT
    }

    /// How much of the limit is spent, as a fraction (`0.12` for 12 %).
    pub fn fraction(&self) -> f32 {
        self.percent / 100.0
    }

    /// The headroom left, 0–100.
    pub fn remaining(&self) -> f32 {
        (100.0 - self.percent).clamp(0.0, 100.0)
    }

    /// Seconds until this window starts over, when upstream said when.
    pub fn resets_in(&self, now: i64) -> Option<i64> {
        self.resets_at.map(|at| at.saturating_sub(now))
    }
}

/// The result of one poll.
#[derive(Clone, Debug, PartialEq)]
pub enum Fetch {
    /// The plan's meters, 5-hour window first.
    Meters(Vec<Window>),
    /// The key is missing, expired or rejected; the message is the reason.
    Unauthorized(String),
    /// A working key whose workspace has no OpenCode Go plan.
    NoSubscription,
    /// Too many requests: ask again after this many seconds.
    RateLimited(u64),
    Failed(String),
}

/// Unix seconds now.
pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Polls the meters once. `Fetch::Failed` carries a sentence to show.
pub fn fetch(key: &Secret) -> Fetch {
    let request = match Client::request(Method::GET, API, None, Some(Authorization::Bearer(key))) {
        Ok(request) => request,
        Err(error) => return Fetch::Failed(error),
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = match agent.run(request) {
        Ok(response) => response,
        Err(error) => return Fetch::Failed(tf("Couldn't reach opencode.ai: {error}", &[("error", &error)])),
    };
    let status = response.status();
    let retry_after = retry_after(&response);
    let body = match response.body_mut().with_config().limit(MAX_JSON_BYTES).read_to_string() {
        Ok(body) => body,
        Err(error) => return Fetch::Failed(tf("Couldn't read opencode.ai's answer: {error}", &[("error", &error)])),
    };
    interpret(status, &body, retry_after, now_unix())
}

/// Turns one answer into a [`Fetch`]. Split out so the status handling is
/// testable without a network.
pub fn interpret(status: StatusCode, body: &str, retry_after: Option<u64>, now: i64) -> Fetch {
    match status {
        StatusCode::TOO_MANY_REQUESTS => Fetch::RateLimited(retry_after.unwrap_or(DEFAULT_RETRY_SECS)),
        StatusCode::UNAUTHORIZED => Fetch::Unauthorized(reason(body).unwrap_or_else(|| t("OpenCode rejected the API key").to_string())),
        // A valid key without a Go plan is not an error the user can retry.
        StatusCode::FORBIDDEN if is_entitlement_error(body) => Fetch::NoSubscription,
        StatusCode::FORBIDDEN => Fetch::Unauthorized(reason(body).unwrap_or_else(|| t("OpenCode rejected the API key").to_string())),
        status if status.is_success() => parse(body, now),
        status => Fetch::Failed(tf("opencode.ai answered {status}", &[("status", &status.as_u16())])),
    }
}

/// The meters in an answer: the usage route first, the console's own
/// `/console/api/go/status` shape second.
pub fn parse(body: &str, now: i64) -> Fetch {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return Fetch::Failed(t("opencode.ai did not answer with JSON").to_string());
    };
    if let Some(kind) = value.pointer("/error/type").and_then(Value::as_str) {
        return if kind == "EntitlementError" {
            Fetch::NoSubscription
        } else {
            Fetch::Unauthorized(reason(body).unwrap_or_else(|| t("OpenCode rejected the API key").to_string()))
        };
    }
    match usage_windows(&value, now).or_else(|| console_windows(&value)) {
        Some(meters) => Fetch::Meters(meters),
        None => Fetch::Failed(t("opencode.ai's answer carried no usage meters").to_string()),
    }
}

/// `/zen/go/v1/usage`: `usage.{rolling,weekly,monthly}.{percent,resetsAt}`.
fn usage_windows(value: &Value, now: i64) -> Option<Vec<Window>> {
    const KEYS: [(Kind, &str); 3] = [(Kind::Rolling, "rolling"), (Kind::Weekly, "weekly"), (Kind::Monthly, "monthly")];
    let usage = value.get("usage")?.as_object()?;
    let meters: Vec<Window> = KEYS
        .iter()
        .filter_map(|(kind, key)| window_of(*kind, usage.get(*key)?, now))
        .collect();
    (!meters.is_empty()).then_some(meters)
}

/// One usage window. Upstream normally gives `resetsAt`; an older answer
/// gave `resetInSec`, which needs the poll's clock.
fn window_of(kind: Kind, entry: &Value, now: i64) -> Option<Window> {
    let percent = number(entry.get("percent")?)?;
    let resets_at = entry
        .get("resetsAt")
        .and_then(timestamp)
        .or_else(|| entry.get("resetInSec").and_then(number).map(|secs| now + secs as i64));
    // "rate-limited" means the gateway is already refusing this window.
    let exhausted = entry.get("status").and_then(Value::as_str) == Some("rate-limited") || percent >= 100.0;
    Some(Window { kind, percent: percent.clamp(0.0, 100.0), exhausted, resets_at })
}

/// `/console/api/go/status`: `access.meters.{fiveHour,week,month}` with
/// `usedMicroCents` of `limitMicroCents`; the month ends with the period.
fn console_windows(value: &Value) -> Option<Vec<Window>> {
    const KEYS: [(Kind, &str); 3] = [(Kind::Rolling, "fiveHour"), (Kind::Weekly, "week"), (Kind::Monthly, "month")];
    let access = value.get("access")?.as_object()?;
    let meters = access.get("meters")?.as_object()?;
    let period_end = access.get("endsAt").and_then(timestamp);
    let mut out = Vec::with_capacity(KEYS.len());
    for (kind, key) in KEYS {
        let Some(meter) = meters.get(key) else { continue };
        let (Some(used), Some(limit)) = (meter.get("usedMicroCents").and_then(number), meter.get("limitMicroCents").and_then(number)) else {
            continue;
        };
        if limit <= 0.0 {
            continue;
        }
        let resets_at = meter.get("resetsAt").and_then(timestamp).or(if kind == Kind::Monthly { period_end } else { None });
        out.push(Window { kind, percent: (used / limit * 100.0).clamp(0.0, 100.0), exhausted: used >= limit, resets_at });
    }
    (!out.is_empty()).then_some(out)
}

/// A JSON number, or a string holding one (`"0.5"`), as a float.
fn number(value: &Value) -> Option<f32> {
    match value {
        Value::Number(number) => number.as_f64().map(|n| n as f32),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// An RFC 3339 timestamp, epoch seconds or epoch milliseconds → unix seconds.
fn timestamp(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => chrono::DateTime::parse_from_rfc3339(text.trim()).ok().map(|at| at.timestamp()),
        Value::Number(_) => number(value).map(|at| if at > MILLIS_THRESHOLD as f32 { (at as f64 / MILLIS) as i64 } else { at as i64 }),
        _ => None,
    }
}

/// Whether this is the gateway's answer for a key without a Go plan, as
/// opposed to a rejected key.
fn is_entitlement_error(body: &str) -> bool {
    serde_json::from_str::<Value>(body).is_ok_and(|value| value.pointer("/error/type").and_then(Value::as_str) == Some("EntitlementError"))
}

/// The gateway's own sentence for a rejection, when it sent one.
fn reason(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let message = value.pointer("/error/message")?.as_str()?.trim();
    (!message.is_empty()).then(|| message.to_string())
}

/// `Retry-After` in seconds, when the answer carried it.
fn retry_after(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    response.headers().get("retry-after")?.to_str().ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-09-20T00:00:00Z.
    const NOW: i64 = 1_789_862_400;

    fn kinds(meters: &[Window]) -> Vec<&'static str> {
        meters.iter().map(|w| w.kind.id()).collect()
    }

    /// The route's own answer: percentages with absolute reset times.
    #[test]
    fn reads_the_usage_route_meters_in_plan_order() {
        let Fetch::Meters(meters) = parse(
            r#"{"usage":{"rolling":{"status":"ok","percent":12,"resetsAt":"2026-09-20T03:00:00.000Z"},
                "weekly":{"status":"rate-limited","percent":100,"resetsAt":"2026-09-21T00:00:00.000Z"},
                "monthly":{"status":"ok","percent":40,"resetsAt":"2026-10-19T00:00:00.000Z"}}}"#,
            NOW,
        ) else {
            panic!("meters");
        };
        assert_eq!(kinds(&meters), ["5h", "week", "month"]);
        assert_eq!(meters[0].percent, 12.0);
        assert_eq!(meters[0].resets_in(NOW), Some(3 * 3600));
        assert!(!meters[0].tight());
        assert!(meters[1].exhausted && meters[1].tight(), "upstream is refusing this window");
        assert_eq!(meters[2].remaining(), 60.0);
        assert_eq!(meters[2].resets_in(NOW), Some(29 * 86_400));
    }

    /// An older answer gave the reset as a delay rather than a moment.
    #[test]
    fn accepts_a_relative_reset_and_a_missing_window() {
        let Fetch::Meters(meters) = parse(r#"{"usage":{"rolling":{"percent":0.5,"resetInSec":18100},"monthly":{"percent":5,"resetInSec":900}}}"#, NOW) else {
            panic!("meters");
        };
        assert_eq!(kinds(&meters), ["5h", "month"], "an absent week is skipped, not invented");
        assert_eq!(meters[0].resets_at, Some(NOW + 18_100));
        assert_eq!(meters[0].percent, 0.5);
        assert_eq!(meters[0].resets_in(NOW + 100), Some(18_000));
        assert_eq!(meters[1].remaining(), 95.0);
    }

    /// A full-permission key's console answer still fills the panel in.
    #[test]
    fn reads_console_meters_and_the_period_end_for_the_month() {
        let Fetch::Meters(meters) = parse(
            r#"{"product":"go","cancelAtPeriodEnd":true,"access":{"endsAt":"2026-10-19T00:00:00Z","meters":{
                "fiveHour":{"limitMicroCents":100000000,"usedMicroCents":25000000,"resetsAt":"2026-09-20T03:00:00Z"},
                "week":{"limitMicroCents":"100000000","usedMicroCents":"100000000"},
                "month":{"limitMicroCents":100000000,"usedMicroCents":0}}}}"#,
            NOW,
        ) else {
            panic!("meters");
        };
        assert_eq!(kinds(&meters), ["5h", "week", "month"]);
        assert_eq!(meters[0].percent, 25.0);
        assert_eq!(meters[1].percent, 100.0);
        assert!(meters[1].exhausted);
        assert_eq!(meters[1].resets_at, None, "no reset of its own");
        assert_eq!(meters[2].resets_in(NOW), Some(29 * 86_400), "the month resets with the billing period");
    }

    /// A rejected key and a key without the plan are different problems.
    #[test]
    fn tells_a_rejected_key_from_a_missing_subscription() {
        let rejected = interpret(StatusCode::UNAUTHORIZED, r#"{"type":"error","error":{"type":"AuthError","message":"Unauthorized"}}"#, None, NOW);
        assert_eq!(rejected, Fetch::Unauthorized("Unauthorized".into()));
        let unentitled = interpret(StatusCode::FORBIDDEN, r#"{"type":"error","error":{"type":"EntitlementError","message":"OpenCode Go subscription required."}}"#, None, NOW);
        assert_eq!(unentitled, Fetch::NoSubscription);
        assert_eq!(interpret(StatusCode::FORBIDDEN, "<html>Forbidden</html>", None, NOW), Fetch::Unauthorized(t("OpenCode rejected the API key").into()));
        // The envelope inside a 200 is the same story.
        assert_eq!(parse(r#"{"error":{"type":"EntitlementError","message":"x"}}"#, NOW), Fetch::NoSubscription);
    }

    /// Throttling waits as long as upstream asks, and answers that carry
    /// nothing usable fail with a sentence instead of a lie.
    #[test]
    fn throttling_and_unreadable_answers_are_reported() {
        assert_eq!(interpret(StatusCode::TOO_MANY_REQUESTS, "", Some(60), NOW), Fetch::RateLimited(60));
        assert_eq!(interpret(StatusCode::TOO_MANY_REQUESTS, "", None, NOW), Fetch::RateLimited(DEFAULT_RETRY_SECS));
        assert!(matches!(interpret(StatusCode::BAD_GATEWAY, "", None, NOW), Fetch::Failed(_)));
        assert!(matches!(parse("<html>", NOW), Fetch::Failed(_)));
        assert!(matches!(parse("{}", NOW), Fetch::Failed(_)));
        assert!(matches!(parse(r#"{"usage":{"rolling":{"status":"ok"}}}"#, NOW), Fetch::Failed(_)), "no percentage");
        // A percentage outside 0–100 cannot throw a meter off its track.
        let Fetch::Meters(meters) = parse(r#"{"usage":{"rolling":{"percent":180,"resetsAt":"2026-09-20T03:00:00Z"}}}"#, NOW) else {
            panic!("meters");
        };
        assert_eq!((meters[0].percent, meters[0].exhausted), (100.0, true));
    }
}
