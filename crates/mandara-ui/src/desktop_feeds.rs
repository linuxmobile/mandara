//! The feed behind the GitHub contributions widget, fetched off the UI
//! thread and cached: network answers on disk too (a restart doesn't ask
//! again), kept for its time to live. Nothing is asked for while no such
//! widget is placed, or while the desktop can't be seen.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use gpui::{App, Global};
use mandara_services::desktop_feeds::{self as feeds, ContributionDay};

use crate::backdrop::widgets::Feed;

/// How long answers stay fresh.
const GITHUB_TTL: Duration = Duration::from_secs(6 * 3600);
/// After a failure, wait this long before asking again.
const RETRY: Duration = Duration::from_secs(900);

struct Entry<T> {
    value: Option<T>,
    error: Option<String>,
    at: Option<Instant>,
    loading: bool,
}

impl<T> Default for Entry<T> {
    fn default() -> Self {
        Self { value: None, error: None, at: None, loading: false }
    }
}

impl<T: Clone> Entry<T> {
    fn feed(&self) -> Feed<T> {
        Feed { value: self.value.clone(), error: self.error.clone(), loading: self.loading }
    }

    /// Due for a new fetch (never fetched, stale, or a failure long ago).
    fn due(&self, ttl: Duration) -> bool {
        !self.loading && self.at.is_none_or(|t| t.elapsed() >= if self.error.is_some() { RETRY } else { ttl })
    }
}

#[derive(Default)]
struct Feeds {
    github: HashMap<String, Entry<Vec<ContributionDay>>>,
}

impl Global for Feeds {}

fn state(cx: &mut App) -> &mut Feeds {
    if !cx.has_global::<Feeds>() {
        cx.set_global(Feeds::default());
    }
    cx.global_mut::<Feeds>()
}

/// Runs `work` in the background and stores its answer with `store`.
fn spawn<T: Send + 'static>(cx: &mut App, work: impl FnOnce() -> Result<T, String> + Send + 'static, store: impl FnOnce(&mut Feeds, Result<T, String>) + 'static) {
    cx.spawn(async move |cx| {
        let result = cx.background_executor().spawn(async move { work() }).await;
        cx.update(|cx| {
            store(state(cx), result);
            crate::backdrop::refresh(cx);
        });
    })
    .detach();
}

fn finish<T>(e: &mut Entry<T>, r: Result<T, String>) {
    e.loading = false;
    e.at = Some(Instant::now());
    match r {
        Ok(v) => {
            e.value = Some(v);
            e.error = None;
        }
        Err(err) => e.error = Some(err),
    }
}

fn disk(name: &str) -> std::path::PathBuf {
    feeds::cache_dir().join(name)
}

/// The GitHub calendar of `user` (`fetch`: may ask github.com now).
pub fn github(user: &str, fetch: bool, cx: &mut App) -> Feed<Vec<ContributionDay>> {
    let user = user.trim().to_string();
    let s = state(cx);
    let e = s.github.entry(user.clone()).or_default();
    if e.value.is_none()
        && e.at.is_none()
        && let Some(days) = read_github(&user)
    {
        e.value = Some(days);
    }
    if fetch && e.due(GITHUB_TTL) {
        e.loading = true;
        let u = user.clone();
        spawn(
            cx,
            move || {
                let days = feeds::github_contributions(&u)?;
                write_github(&u, &days);
                Ok(days)
            },
            {
                let user = user.clone();
                move |f, r| finish(f.github.entry(user).or_default(), r)
            },
        );
    }
    state(cx).github.get(&user).map(Entry::feed).unwrap_or_default()
}

fn github_file(user: &str) -> std::path::PathBuf {
    disk(&format!("github-{user}.json"))
}

fn read_github(user: &str) -> Option<Vec<ContributionDay>> {
    if !feeds::valid_github_user(user) {
        return None;
    }
    let raw: Vec<(String, u8, u32)> = serde_json::from_slice(&std::fs::read(github_file(user)).ok()?).ok()?;
    Some(raw.into_iter().filter_map(|(d, level, count)| Some(ContributionDay { date: NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()?, level, count })).collect())
}

fn write_github(user: &str, days: &[ContributionDay]) {
    let raw: Vec<(String, u8, u32)> = days.iter().map(|d| (d.date.to_string(), d.level, d.count)).collect();
    if let Ok(json) = serde_json::to_vec(&raw) {
        let _ = std::fs::create_dir_all(feeds::cache_dir());
        let _ = mandara_config::write_atomic(&github_file(user), &json);
    }
}

/// Forgets what the feed fetched, so the next look asks again (a
/// widget's Refresh).
pub fn refresh(cx: &mut App) {
    let s = state(cx);
    for e in s.github.values_mut() {
        e.at = None;
    }
    crate::backdrop::refresh(cx);
}
