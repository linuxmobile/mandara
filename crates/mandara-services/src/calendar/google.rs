//! Google Calendar through the Noctalia OAuth broker.
//!
//! Google requires an OAuth client, and a desktop shell cannot hold a
//! client secret. The Noctalia project runs a broker
//! (`api.noctalia.dev`) that holds the secret, performs the code/token
//! exchange in the user's browser and refreshes access tokens on
//! request; it stores nothing (see noctalia.dev/privacy). Mandara acts
//! as the broker's `noctalia-shell` client, as agreed with the Noctalia
//! maintainers. The flow:
//!
//! 1. `POST /v1/calendar/oauth/google/start` with the client id returns
//!    an `auth_url` (opened in the browser) and a `poll_token`.
//! 2. `GET …/result` with the poll token answers 202 until the user
//!    approves Google's consent screen, then 200 with the tokens.
//! 3. `POST …/refresh` exchanges the refresh token for a fresh access
//!    token; 400 means the grant was revoked and the account must
//!    reconnect.
//!
//! Access tokens are used in memory for one sync and discarded; only
//! the refresh token is kept (in the keyring, see `credentials`).
//! Calendar data itself is read directly from Google's API.

use std::time::Duration;

use super::{Event, When, http_round_trip, uri_encode};
use chrono::{DateTime, NaiveDate, Utc};

/// The broker's Google OAuth endpoints; it holds the client secret.
const BROKER_BASE: &str = "https://api.noctalia.dev/v1/calendar/oauth/google";
/// The client id Mandara presents to the broker (see the module docs).
const BROKER_CLIENT: &str = "noctalia-shell";
/// Google Calendar API v3 root.
const API_BASE: &str = "https://www.googleapis.com/calendar/v3";
/// How often a connecting account polls the broker result endpoint.
const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Longest a browser approval is waited for (the broker session itself
/// expires sooner; polling notices that as `Expired`).
const MAX_CONNECT_WAIT: Duration = Duration::from_secs(600);
/// Events asked for per calendar (one page; the sync window is months,
/// not years, so one page covers a normal account).
const MAX_EVENTS: u32 = 2500;

/// Tokens from the broker. The refresh token may be absent on a refresh
/// reply (Google only re-issues it on the first consent).
#[derive(Clone, Debug)]
pub struct Tokens {
    pub refresh_token: Option<String>,
    pub access_token: String,
    /// Unix seconds the access token expires (0 when the broker omits it).
    pub expires_at: i64,
}

/// A started browser-authorization session.
#[derive(Clone, Debug)]
pub struct Started {
    pub auth_url: String,
    pub poll_token: String,
    /// Seconds until the broker session expires (0 when omitted).
    pub expires_in: u64,
}

/// One poll of the broker result endpoint.
#[derive(Clone, Debug)]
pub enum Poll {
    Pending,
    Expired,
    Complete(Tokens),
}

/// Refreshing an access token failed: the grant is gone (`Revoked`, the
/// account must reconnect) or the broker/network did not answer.
#[derive(Clone, Debug)]
pub enum RefreshError {
    Revoked,
    Failed(String),
}

/// Fetching events failed: Google rejected the access token (retry
/// once with a fresh one), the grant is revoked, or another error.
#[derive(Clone, Debug)]
pub enum FetchError {
    Unauthorized,
    Revoked,
    Message(String),
}

/// Starts a connect flow: the returned URL opens in the browser.
pub fn start_connect() -> Result<Started, String> {
    let body = serde_json::json!({ "client": BROKER_CLIENT }).to_string();
    let headers = [("Content-Type", "application/json".to_string())];
    let (status, text) = http_round_trip("POST", &format!("{BROKER_BASE}/start"), &headers, body.as_bytes())?;
    if status != 200 {
        return Err(mandara_i18n::tf("The calendar sign-in service answered HTTP {code}", &[("code", &status)]).to_string());
    }
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| mandara_i18n::t("The calendar sign-in service answered something unreadable").to_string())?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str).map(str::to_string);
    Ok(Started {
        auth_url: field("auth_url").ok_or_else(|| mandara_i18n::t("The sign-in service sent no address to open").to_string())?,
        poll_token: field("poll_token").ok_or_else(|| mandara_i18n::t("The sign-in service sent no way to finish sign-in").to_string())?,
        expires_in: value.get("expires_in").and_then(serde_json::Value::as_u64).unwrap_or(0),
    })
}

/// Polls the broker once for a started session.
pub fn poll_once(poll_token: &str) -> Result<Poll, String> {
    let headers = [("Authorization", format!("Bearer {poll_token}"))];
    let (status, text) = http_round_trip("GET", &format!("{BROKER_BASE}/result"), &headers, b"")?;
    match status {
        200 => {
            let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| mandara_i18n::t("The calendar sign-in service answered something unreadable").to_string())?;
            Ok(Poll::Complete(Tokens {
                refresh_token: value.get("refresh_token").and_then(serde_json::Value::as_str).map(str::to_string),
                access_token: value.get("access_token").and_then(serde_json::Value::as_str).map(str::to_string).ok_or_else(|| mandara_i18n::t("Sign-in finished without an access token").to_string())?,
                expires_at: value.get("expires_at").and_then(serde_json::Value::as_i64).unwrap_or(0),
            }))
        }
        202 => Ok(Poll::Pending),
        410 => Ok(Poll::Expired),
        other => Err(mandara_i18n::tf("The calendar sign-in service answered HTTP {code}", &[("code", &other)]).to_string()),
    }
}

/// Exchanges a refresh token for a fresh access token via the broker.
pub fn refresh_access_token(refresh_token: &str) -> Result<Tokens, RefreshError> {
    let body = serde_json::json!({ "refresh_token": refresh_token }).to_string();
    let headers = [("Content-Type", "application/json".to_string())];
    let (status, text) = http_round_trip("POST", &format!("{BROKER_BASE}/refresh"), &headers, body.as_bytes()).map_err(RefreshError::Failed)?;
    match status {
        200 => {
            let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| RefreshError::Failed(mandara_i18n::t("The calendar sign-in service answered something unreadable").into()))?;
            Ok(Tokens {
                refresh_token: value.get("refresh_token").and_then(serde_json::Value::as_str).map(str::to_string),
                access_token: value.get("access_token").and_then(serde_json::Value::as_str).map(str::to_string).ok_or_else(|| RefreshError::Failed(mandara_i18n::t("The sign-in service sent no access token").into()))?,
                expires_at: value.get("expires_at").and_then(serde_json::Value::as_i64).unwrap_or(0),
            })
        }
        400 => Err(RefreshError::Revoked),
        other => Err(RefreshError::Failed(mandara_i18n::tf("The calendar sign-in service answered HTTP {code}", &[("code", &other)]).to_string())),
    }
}

/// The whole connect flow, blocking: starts a session, hands `auth_url`
/// to `open` (the desktop portal, from the caller), then polls until
/// the user approves in the browser or the session expires.
pub fn connect_blocking(open: impl Fn(&str) -> Result<(), String>) -> Result<Tokens, String> {
    let started = start_connect()?;
    open(&started.auth_url)?;
    let budget = if started.expires_in > 0 {
        Duration::from_secs(started.expires_in).min(MAX_CONNECT_WAIT)
    } else {
        MAX_CONNECT_WAIT
    };
    let mut waited = Duration::ZERO;
    loop {
        match poll_once(&started.poll_token)? {
            Poll::Complete(tokens) => return Ok(tokens),
            Poll::Expired => return Err(mandara_i18n::t("Sign-in took too long and expired; try connecting again").into()),
            Poll::Pending => {}
        }
        if waited >= budget {
            return Err(mandara_i18n::t("Sign-in timed out; try connecting again").into());
        }
        std::thread::sleep(POLL_INTERVAL);
        waited += POLL_INTERVAL;
    }
}

fn get_json(url: &str, access_token: &str) -> Result<serde_json::Value, FetchError> {
    let headers = [("Authorization", format!("Bearer {access_token}"))];
    let (status, text) = http_round_trip("GET", url, &headers, b"").map_err(FetchError::Message)?;
    match status {
        200 => serde_json::from_str(&text).map_err(|_| FetchError::Message(mandara_i18n::t("Google answered something unreadable").into())),
        401 => Err(FetchError::Unauthorized),
        other => Err(FetchError::Message(mandara_i18n::tf("Google Calendar answered HTTP {code}", &[("code", &other)]).to_string())),
    }
}

/// One calendar in the account's list, with its reminder defaults.
struct CalendarMeta {
    id: String,
    /// Reminder lead minutes from the calendar's own defaults (popup/
    /// display overrides only), empty when it declares none.
    default_reminders: Vec<u32>,
    /// Ticked in Google Calendar's sidebar.
    sidebar_selected: bool,
}

/// Popup/display lead minutes from a Google reminder list (the event's
/// `reminders.overrides` or a calendar's `defaultReminders`).
fn reminder_list(list: &[serde_json::Value]) -> Vec<u32> {
    list.iter()
        .filter(|o| o.get("method").and_then(serde_json::Value::as_str).is_some_and(|m| m == "popup" || m == "display"))
        .filter_map(|o| o.get("minutes").and_then(serde_json::Value::as_u64))
        .filter_map(|m| u32::try_from(m).ok())
        .collect()
}

fn reminder_minutes(node: Option<&serde_json::Value>) -> Vec<u32> {
    node.and_then(|n| n.get("overrides"))
        .and_then(serde_json::Value::as_array)
        .map(|list| reminder_list(list))
        .unwrap_or_default()
}

fn parse_endpoint(node: &serde_json::Value) -> Option<When> {
    if let Some(date) = node.get("date").and_then(serde_json::Value::as_str) {
        return NaiveDate::parse_from_str(date, "%Y-%m-%d").ok().map(When::Date);
    }
    let text = node.get("dateTime").and_then(serde_json::Value::as_str)?;
    DateTime::parse_from_rfc3339(text).ok().map(|t| When::Instant(t.with_timezone(&Utc)))
}

fn is_declined(item: &serde_json::Value) -> bool {
    item.get("attendees")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|list| list.iter().any(|a| a.get("self").and_then(serde_json::Value::as_bool) == Some(true) && a.get("responseStatus").and_then(serde_json::Value::as_str) == Some("declined")))
}

/// Maps one Google `events` reply to our events (recurrences already
/// expanded by `singleEvents=true`; declined-by-me events stay visible
/// but carry no alarms).
fn parse_events(value: &serde_json::Value, defaults: &[u32]) -> Vec<Event> {
    let Some(items) = value.get("items").and_then(serde_json::Value::as_array) else { return Vec::new() };
    let mut out = Vec::new();
    for item in items {
        if item.get("status").and_then(serde_json::Value::as_str) == Some("cancelled") {
            continue;
        }
        let Some(start) = item.get("start").and_then(parse_endpoint) else { continue };
        let end = item.get("end").and_then(parse_endpoint).unwrap_or(match start {
            When::Date(d) => When::Date(d.succ_opt().unwrap_or(d)),
            instant => instant,
        });
        let mut alarms: Vec<Duration> = Vec::new();
        if !is_declined(item) {
            let own = item.get("reminders");
            let use_default = own.and_then(|r| r.get("useDefault")).and_then(serde_json::Value::as_bool).unwrap_or(true);
            let minutes = if use_default { defaults.to_vec() } else { reminder_minutes(own) };
            alarms = minutes.iter().map(|m| Duration::from_secs(u64::from(*m) * 60)).collect();
        }
        out.push(Event {
            uid: item.get("id").and_then(serde_json::Value::as_str).unwrap_or_default().to_string(),
            summary: item.get("summary").and_then(serde_json::Value::as_str).unwrap_or_default().to_string(),
            location: item.get("location").and_then(serde_json::Value::as_str).unwrap_or_default().to_string(),
            description: item.get("description").and_then(serde_json::Value::as_str).unwrap_or_default().to_string(),
            start,
            end,
            rrule: None,
            exdates: Vec::new(),
            recurrence_id: None,
            alarms,
        });
    }
    out
}

/// The calendars to read: `selected` by id when the account names some,
/// else the ones ticked in Google's sidebar (all, if none is flagged).
fn pick_calendars(metas: &[CalendarMeta], selected: &[String]) -> Vec<usize> {
    if !selected.is_empty() {
        return metas.iter().enumerate().filter(|(_, m)| selected.iter().any(|s| s == &m.id)).map(|(i, _)| i).collect();
    }
    let ticked: Vec<usize> = metas.iter().enumerate().filter(|(_, m)| m.sidebar_selected).map(|(i, _)| i).collect();
    if ticked.is_empty() {
        (0..metas.len()).collect()
    } else {
        ticked
    }
}

/// Reads the selected calendars over `[from, to]` with a fresh access
/// token. Blocking and network-bound.
pub fn fetch_events(access_token: &str, selected: &[String], from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>, FetchError> {
    let list = get_json(&format!("{API_BASE}/users/me/calendarList?maxResults={MAX_EVENTS}"), access_token)?;
    let mut metas: Vec<CalendarMeta> = Vec::new();
    if let Some(items) = list.get("items").and_then(serde_json::Value::as_array) {
        for item in items {
            let Some(id) = item.get("id").and_then(serde_json::Value::as_str) else { continue };
            metas.push(CalendarMeta {
                id: id.to_string(),
                default_reminders: item.get("defaultReminders").and_then(serde_json::Value::as_array).map(|list| reminder_list(list)).unwrap_or_default(),
                sidebar_selected: item.get("selected").and_then(serde_json::Value::as_bool).unwrap_or(false),
            });
        }
    }
    let picked = pick_calendars(&metas, selected);
    if picked.is_empty() {
        return Err(FetchError::Message(if selected.is_empty() {
            mandara_i18n::t("Google offered no calendars to read").into()
        } else {
            mandara_i18n::t("None of the selected Google calendars exist").into()
        }));
    }
    let time_min = uri_encode(&from.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let time_max = uri_encode(&to.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    let mut events = Vec::new();
    let mut failures = 0usize;
    for index in picked {
        let meta = &metas[index];
        let url = format!(
            "{API_BASE}/calendars/{}/events?singleEvents=true&orderBy=startTime&maxResults={MAX_EVENTS}&timeMin={time_min}&timeMax={time_max}",
            uri_encode(&meta.id)
        );
        match get_json(&url, access_token) {
            Ok(value) => events.extend(parse_events(&value, &meta.default_reminders)),
            Err(FetchError::Unauthorized) => return Err(FetchError::Unauthorized),
            Err(_) => failures += 1,
        }
    }
    if failures > 0 && events.is_empty() {
        return Err(FetchError::Message(mandara_i18n::t("Google Calendar did not answer for any calendar").into()));
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_all_day_and_declined_events_map_with_their_reminders() {
        let value = serde_json::json!({
            "items": [
                {"id": "a", "status": "confirmed", "summary": "Long", "location": "Room 1",
                 "start": {"dateTime": "2026-07-01T15:00:00+02:00"}, "end": {"dateTime": "2026-07-01T16:00:00+02:00"},
                 "reminders": {"useDefault": false, "overrides": [{"method": "popup", "minutes": 30}, {"method": "email", "minutes": 60}]}},
                {"id": "b", "status": "confirmed", "summary": "Holiday",
                 "start": {"date": "2026-07-02"}, "end": {"date": "2026-07-03"}},
                {"id": "c", "status": "cancelled", "summary": "Gone",
                 "start": {"dateTime": "2026-07-01T10:00:00Z"}, "end": {"dateTime": "2026-07-01T11:00:00Z"}},
                {"id": "d", "status": "tentative", "summary": "Declined one",
                 "start": {"dateTime": "2026-07-01T10:00:00Z"}, "end": {"dateTime": "2026-07-01T11:00:00Z"},
                 "attendees": [{"self": true, "responseStatus": "declined"}],
                 "reminders": {"useDefault": false, "overrides": [{"method": "popup", "minutes": 5}]}}
            ]
        });
        let events = parse_events(&value, &[10]);
        assert_eq!(events.len(), 3, "cancelled dropped");
        assert_eq!(events[0].summary, "Long");
        assert_eq!(events[0].alarms, vec![Duration::from_secs(30 * 60)], "only the popup reminder, not e-mail");
        // 15:00+02:00 is 13:00 UTC, stored as an instant.
        assert!(matches!(events[0].start, When::Instant(t) if t.to_rfc3339() == "2026-07-01T13:00:00+00:00"));
        assert!(matches!(events[1].start, When::Date(_)), "all-day keeps its date");
        assert!(events[2].alarms.is_empty(), "declined events never remind");
    }

    #[test]
    fn sidebar_ticks_pick_calendars_until_the_account_names_its_own() {
        let metas = vec![
            CalendarMeta { id: "a".into(), default_reminders: vec![], sidebar_selected: true },
            CalendarMeta { id: "b".into(), default_reminders: vec![], sidebar_selected: false },
            CalendarMeta { id: "c".into(), default_reminders: vec![], sidebar_selected: true },
        ];
        assert_eq!(pick_calendars(&metas, &[]), vec![0, 2]);
        assert_eq!(pick_calendars(&metas, &["b".into()]), vec![1]);
        assert_eq!(pick_calendars(&metas, &["missing".into()]), Vec::<usize>::new());
    }
}
