//! CalDAV accounts, read directly from the server (no broker): discover
//! the user's calendars (current-user-principal, then calendar-home-set,
//! then the collections there), then `REPORT calendar-query` each one
//! with server-side expansion over the sync window. Authentication is
//! HTTP Basic with the account's app password; dialects that need more
//! (OAuth CalDAV, mTLS) are out of scope until a server asks.

use super::{Event, http_round_trip, parse_ics};
use chrono::{DateTime, Utc};

/// Apple's CalDAV discovery root; `provider = "icloud"` accounts use it
/// and ignore their configured location.
pub const ICLOUD_SERVER: &str = "https://caldav.icloud.com/";

/// One discovered calendar collection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    /// Decoded last path segment of the collection URL (what
    /// `calendars = […]` in the config names).
    pub id: String,
    pub name: String,
    pub url: String,
}

fn basic_auth(username: &str, password: &str) -> String {
    use base64::Engine as _;
    let raw = format!("{username}:{password}");
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(raw.as_bytes()))
}

fn propfind_body(props: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\" ?><D:propfind xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\"><D:prop>{props}</D:prop></D:propfind>")
}

fn report_body(from: DateTime<Utc>, to: DateTime<Utc>) -> String {
    let stamp = |t: DateTime<Utc>| t.format("%Y%m%dT%H%M%SZ").to_string();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\" ?><C:calendar-query xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\"><D:prop><C:calendar-data><C:expand start=\"{}\" end=\"{}\"/></C:calendar-data></D:prop><C:filter><C:comp-filter name=\"VCALENDAR\"><C:comp-filter name=\"VEVENT\"><C:time-range start=\"{}\" end=\"{}\"/></C:comp-filter></C:comp-filter></C:filter></C:calendar-query>",
        stamp(from),
        stamp(to),
        stamp(from),
        stamp(to)
    )
}

/// One WebDAV call; an unexpected status names the operation and status
/// (never the credentials).
fn dav(method: &str, url: &str, auth: &str, depth: &str, body: &str) -> Result<String, String> {
    let headers = [("Authorization", auth.to_string()), ("Depth", depth.to_string()), ("Content-Type", "application/xml; charset=utf-8".to_string())];
    let (status, text) = http_round_trip(method, url, &headers, body.as_bytes())?;
    if status == 207 || status == 200 {
        Ok(text)
    } else if status == 401 || status == 403 {
        Err(mandara_i18n::t("The CalDAV server rejected the username or app password").into())
    } else {
        Err(mandara_i18n::tf("The CalDAV server answered HTTP {code}", &[("code", &status)]).to_string())
    }
}

fn local_name<'input>(node: &roxmltree::Node<'_, 'input>) -> &'input str {
    node.tag_name().name()
}

fn descendants_named<'a, 'input>(node: &roxmltree::Node<'a, 'input>, name: &str) -> Vec<roxmltree::Node<'a, 'input>> {
    node.descendants().filter(|n| local_name(n) == name).collect()
}

/// Text of the first descendant element with this local name.
fn descendant_text(node: &roxmltree::Node, name: &str) -> Option<String> {
    descendants_named(node, name).into_iter().next().and_then(|n| n.text()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The `href` text inside the first descendant element with this local
/// name (WebDAV wraps hrefs: `<current-user-principal><href>…`).
fn wrapped_href(node: &roxmltree::Node, name: &str) -> Option<String> {
    descendants_named(node, name).into_iter().next().and_then(|n| descendant_text(&n, "href"))
}

/// Resolves a possibly-relative WebDAV href against the request URL.
fn resolve_href(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.to_string();
    }
    let Some(scheme_end) = base.find("://") else { return href.to_string() };
    let authority_end = base[scheme_end + 3..].find('/').map(|i| scheme_end + 3 + i).unwrap_or(base.len());
    let origin = &base[..authority_end];
    if let Some(path) = href.strip_prefix('/') {
        format!("{origin}/{path}")
    } else {
        let base_path = &base[authority_end..];
        let dir = base_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        format!("{origin}{dir}/{href}")
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() && let Ok(n) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
            out.push(n);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn last_segment(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url).trim_end_matches('/');
    percent_decode(path.rsplit('/').next().unwrap_or(path))
}

/// The calendar collections in one Depth:1 home-set reply: responses
/// whose resourcetype holds a `calendar` element, skipping ones that
/// declare components without `VEVENT`.
fn parse_collections(xml: &str, base: &str) -> Result<Vec<Collection>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| mandara_i18n::tf("The CalDAV server's reply could not be read ({error})", &[("error", &e)]).to_string())?;
    let mut out = Vec::new();
    for response in descendants_named(&doc.root(), "response") {
        let Some(href) = descendant_text(&response, "href") else { continue };
        let is_calendar = descendants_named(&response, "resourcetype").into_iter().any(|rt| rt.children().any(|c| local_name(&c) == "calendar"));
        if !is_calendar {
            continue;
        }
        let declares_components = !descendants_named(&response, "supported-calendar-component-set").is_empty();
        let has_events = descendants_named(&response, "comp").into_iter().any(|c| c.attribute("name").is_some_and(|n| n.eq_ignore_ascii_case("VEVENT")));
        if declares_components && !has_events {
            continue;
        }
        let url = resolve_href(base, &href);
        let id = last_segment(&url);
        let name = descendant_text(&response, "displayname").unwrap_or_else(|| id.clone());
        if !out.iter().any(|c: &Collection| c.url == url) {
            out.push(Collection { id, name, url });
        }
    }
    Ok(out)
}

/// The iCalendar texts in one REPORT multistatus reply.
fn parse_report(xml: &str) -> Result<Vec<String>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| mandara_i18n::tf("The CalDAV server's reply could not be read ({error})", &[("error", &e)]).to_string())?;
    Ok(descendants_named(&doc.root(), "calendar-data").into_iter().filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect())
}

/// Discovers the event calendars reachable from a discovery root:
/// principal first, then its calendar-home-set, then Depth:1 there.
/// Falls back to treating the root itself as the home-set.
fn discover(server: &str, auth: &str) -> Result<Vec<Collection>, String> {
    let mut home = None;
    // current-user-principal, when the server answers one.
    let principal = match dav("PROPFIND", server, auth, "0", &propfind_body("<D:current-user-principal/>")) {
        Ok(xml) => roxmltree::Document::parse(&xml).ok().and_then(|doc| wrapped_href(&doc.root(), "current-user-principal")).map(|href| resolve_href(server, &href)),
        Err(_) => None,
    };
    // The principal names its home-set; the root may name it directly too.
    let mut probes: Vec<String> = Vec::new();
    if let Some(p) = &principal {
        probes.push(p.clone());
    }
    probes.push(server.to_string());
    for probe in &probes {
        if let Ok(xml) = dav("PROPFIND", probe, auth, "0", &propfind_body("<C:calendar-home-set/>")) && let Ok(doc) = roxmltree::Document::parse(&xml) && let Some(href) = wrapped_href(&doc.root(), "calendar-home-set") {
            home = Some(resolve_href(probe, &href));
            break;
        }
    }
    let home = home.unwrap_or_else(|| server.to_string());
    let xml = dav("PROPFIND", &home, auth, "1", &propfind_body("<D:displayname/><D:resourcetype/><C:supported-calendar-component-set/>"))?;
    // A root that is itself one calendar still yields it: its own
    // Depth:1 response carries a calendar resourcetype.
    parse_collections(&xml, &home)
}

/// Syncs `selected` collections (empty = all discovered) over
/// `[from, to]`, server-expanded. Blocking and network-bound.
pub fn load_account(server: &str, username: &str, password: &str, selected: &[String], from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Event>, String> {
    if username.trim().is_empty() {
        return Err(mandara_i18n::t("This CalDAV account has no username").into());
    }
    if password.is_empty() {
        return Err(mandara_i18n::t("This CalDAV account has no app password").into());
    }
    let auth = basic_auth(username.trim(), password);
    let collections = discover(server.trim(), &auth)?;
    if collections.is_empty() {
        return Err(mandara_i18n::t("The CalDAV server offered no calendars").into());
    }
    let wanted: Vec<&Collection> = collections
        .iter()
        .filter(|c| selected.is_empty() || selected.iter().any(|s| s == &c.id || s == &c.url))
        .collect();
    if wanted.is_empty() {
        return Err(mandara_i18n::t("None of the selected calendars exist on this server").into());
    }
    let body = report_body(from, to);
    let mut events = Vec::new();
    let mut failures = 0usize;
    for collection in wanted {
        match dav("REPORT", &collection.url, &auth, "1", &body) {
            Ok(xml) => {
                for text in parse_report(&xml)? {
                    events.extend(parse_ics(&text));
                }
            }
            Err(_) => failures += 1,
        }
    }
    if failures > 0 && events.is_empty() {
        return Err(mandara_i18n::t("The CalDAV server did not answer for any calendar").into());
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">\
        <D:response><D:href>/calendars/me/</D:href><D:propstat><D:prop><D:resourcetype><C:calendar-home-set/></D:resourcetype></D:prop></D:propstat></D:response>\
        <D:response><D:href>/calendars/me/personal/</D:href><D:propstat><D:prop><D:displayname>Personal</D:displayname><D:resourcetype><D:collection/><C:calendar/></D:resourcetype><C:supported-calendar-component-set><C:comp name=\"VEVENT\"/></C:supported-calendar-component-set></D:prop></D:propstat></D:response>\
        <D:response><D:href>/calendars/me/todos/</D:href><D:propstat><D:prop><D:displayname>Tasks</D:displayname><D:resourcetype><D:collection/><C:calendar/></D:resourcetype><C:supported-calendar-component-set><C:comp name=\"VTODO\"/></C:supported-calendar-component-set></D:prop></D:propstat></D:response>\
        <D:response><D:href>/calendars/me/my%20cal/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/><C:calendar/></D:resourcetype></D:prop></D:propstat></D:response></D:multistatus>";

    #[test]
    fn collections_skip_the_home_set_and_todo_only_calendars() {
        let found = parse_collections(HOME, "https://dav.example/calendars/me/").unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].id.as_str(), found[0].name.as_str()), ("personal", "Personal"));
        assert_eq!(found[0].url, "https://dav.example/calendars/me/personal/");
        assert_eq!(found[1].id, "my cal", "percent-decoded last segment");
        assert_eq!(found[1].name, "my cal", "falls back to the id without a displayname");
    }

    #[test]
    fn report_texts_come_out_whole() {
        let xml = "<D:multistatus xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\"><D:response><D:propstat><D:prop><C:calendar-data>BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Hi\nDTSTART:20260101T100000Z\nEND:VEVENT\nEND:VCALENDAR</C:calendar-data></D:prop></D:propstat></D:response></D:multistatus>";
        let texts = parse_report(xml).unwrap();
        assert_eq!(texts.len(), 1);
        let events = parse_ics(&texts[0]);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].summary, "Hi");
    }

    #[test]
    fn hrefs_resolve_against_the_request_url() {
        assert_eq!(resolve_href("https://dav.example/a/b/", "/x/y/"), "https://dav.example/x/y/");
        assert_eq!(resolve_href("https://dav.example/a/b", "c/"), "https://dav.example/a/c/");
        assert_eq!(resolve_href("https://dav.example/a/", "https://other.example/c/"), "https://other.example/c/");
        assert!(report_body(Utc::now(), Utc::now()).contains("<C:expand"));
    }
}
