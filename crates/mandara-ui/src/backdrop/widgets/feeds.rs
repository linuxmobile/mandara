//! Widgets fed from outside the shell: GitHub's contribution calendar
//! (online, off until switched on).

use chrono::{Datelike as _, Local};
use mandara_config::desktop_widgets::GithubWidget;
use mandara_config::widget_kinds::{count, ranges};
use mandara_core::shape::Shape;
use mandara_i18n::tk;
use mandara_services::desktop_feeds::ContributionDay;

use super::actions::Action;
use super::empty::{self, Empty, Hint};
use super::frame::shape_of;
use super::layout::{Composition, Hit, HitFeedback, InkRole, Mark, MarkKind, Measure, WidgetShape, face, style};
use super::lingo::Lingo;
use super::Feed;

/// Reference sizes.
const CELL: f32 = 12.0;
const CELL_GAP: f32 = 3.0;
const SMALL: f32 = 12.0;
const GAP: f32 = 10.0;
/// Strength of each contribution level (0 = empty).
const LEVEL_ALPHA: [f32; 5] = [0.1, 0.35, 0.55, 0.78, 1.0];
const DAYS_PER_WEEK: usize = 7;

/// What a feed widget shows instead of its data: switched off (with the
/// setting that fixes it, `off` its hint), on its way, or why it failed
/// (a click asks again).
fn status<T>(feed: &Feed<T>, off: Option<&'static str>, icon: &'static str, title: &'static str, id: &str) -> Option<Empty> {
    if let Some(hint) = off {
        return Some(Empty::new(icon, title, hint).setup(empty::widget_settings(id)));
    }
    match (&feed.value, &feed.error) {
        (Some(_), _) => None,
        (None, Some(e)) => Some(Empty { hint: Hint::Text(e.clone()), click: Some(Action::Refresh), ..Empty::new(icon, tk("Couldn't load it"), tk("Loading…")) }),
        (None, None) => Some(Empty::new(icon, title, tk("Loading…"))),
    }
}

/// Why a GitHub widget can't ask yet: no user, or fetching is off.
pub(super) fn github_off(w: &GithubWidget) -> Option<&'static str> {
    if w.user.trim().is_empty() {
        Some(tk("Add your GitHub user name to see your year"))
    } else if !w.online {
        Some(tk("Allow fetching from GitHub to see your year"))
    } else {
        None
    }
}

/// GitHub's contribution calendar: weeks as columns, a cell per day in
/// the accent by level, the total and the current streak under it.
pub fn github(w: &GithubWidget, id: &str, feed: &Feed<Vec<ContributionDay>>, l: &Lingo, k: f32, m: &mut dyn Measure) -> Composition {
    let px = |v: f32| v * k;
    if let Some(e) = status(feed, github_off(w), "github", tk("GitHub contributions"), id) {
        return empty::layout(&e, w.look.font, l, k, m);
    }
    let days = feed.value.as_deref().unwrap_or_default();
    let weeks = count(w.weeks, ranges::WEEKS) as usize;
    let today = Local::now().date_naive();
    let end_col = today + chrono::Duration::days(i64::from(6 - today.weekday().num_days_from_sunday()));
    let first = end_col - chrono::Duration::days((weeks * DAYS_PER_WEEK) as i64 - 1);
    let (c, g) = (px(CELL), px(CELL_GAP));
    let shape = match shape_of(w.cell, &w.look, k) {
        WidgetShape::Core(Shape::Rect { .. }) => WidgetShape::Core(Shape::Rect { radius: c * 0.25 }),
        s => s,
    };
    let mut marks = Vec::new();
    for d in days.iter().filter(|d| d.date >= first && d.date <= today) {
        let i = (d.date - first).num_days() as usize;
        let (col, row) = (i / DAYS_PER_WEEK, i % DAYS_PER_WEEK);
        let col = if l.rtl { weeks - 1 - col } else { col };
        let ink = if d.level == 0 { InkRole::Fg } else { InkRole::Accent };
        marks.push(Mark::new(MarkKind::Shaped { x: col as f32 * (c + g), y: row as f32 * (c + g), w: c, h: c, shape, width: 0.0 }, ink).dim(LEVEL_ALPHA[usize::from(d.level.min(4))]));
    }
    // The grid's full size even where days are missing.
    marks.push(Mark::new(MarkKind::Rect { x: 0.0, y: 0.0, w: weeks as f32 * (c + g) - g, h: DAYS_PER_WEEK as f32 * (c + g) - g, radius: 0.0, width: 0.0 }, InkRole::Fg).dim(0.0));
    if w.summary {
        let year: u32 = days.iter().map(|d| d.count).sum();
        let streak = days.iter().rev().skip_while(|d| d.date > today || (d.date == today && d.level == 0)).take_while(|d| d.level > 0).count();
        let text = l.digits(l.word(tk("{count} contributions in the last year · {days}-day streak")).replace("{count}", &year.to_string()).replace("{days}", &streak.to_string()));
        let st = style(w.look.font, px(SMALL), face::MEDIUM);
        let (tw, th) = m.measure(&text, &st);
        let y = DAYS_PER_WEEK as f32 * (c + g) + px(GAP) / 2.0;
        marks.push(Mark::new(MarkKind::Text { text, style: st, x: if l.rtl { weeks as f32 * (c + g) - g - tw } else { 0.0 }, y, w: tw, h: th }, InkRole::Fg).dim(face::DIM));
    }
    let mut comp = Composition::of(marks);
    comp.hits.push(Hit { rect: (0.0, 0.0, comp.size.0, comp.size.1), action: Action::Open(format!("https://github.com/{}", w.user.trim())), feedback: HitFeedback::None });
    comp
}

#[cfg(test)]
mod tests {
    use super::super::layout::tests::Fixed;
    use super::*;

    fn l() -> Lingo {
        Lingo::of(&Default::default(), false)
    }

    fn shown(c: &Composition) -> String {
        c.marks.iter().filter_map(|m| if let MarkKind::Text { text, .. } = &m.kind { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn feeds_say_why_they_are_empty_and_lay_out_when_full() {
        let off = github(&GithubWidget::default(), "github-1", &Feed::default(), &l(), 1.0, &mut Fixed);
        assert!(shown(&off).contains("GitHub user name"));
        let today = Local::now().date_naive();
        let days: Vec<ContributionDay> = (0..60).map(|i| ContributionDay { date: today - chrono::Duration::days(i), level: (i % 5) as u8, count: (i % 5) as u32 }).collect();
        let w = GithubWidget { user: "octocat".into(), online: true, ..Default::default() };
        let c = github(&w, "github-1", &Feed { value: Some(days), error: None, loading: false }, &l(), 1.0, &mut Fixed);
        assert!(c.size.0 > 100.0 && c.hits.len() == 1);
    }

    #[test]
    fn empty_feeds_pick_the_state_that_fits() {
        let studio = |c: &Composition| c.hits.iter().find_map(|h| if let Action::Studio(t) = &h.action { Some(t.clone()) } else { None });
        let says = |c: &Composition, words: &str| shown(c).contains(words);
        let c = github(&GithubWidget { user: "octocat".into(), ..Default::default() }, "github-2", &Feed::default(), &l(), 1.0, &mut Fixed);
        assert_eq!(studio(&c).as_deref(), Some("desktop/widgets/github-2"));
        assert!(says(&c, "Allow fetching from GitHub"));
        let on = GithubWidget { user: "octocat".into(), online: true, ..Default::default() };
        let loading = github(&on, "g", &Feed { value: None, error: None, loading: true }, &l(), 1.0, &mut Fixed);
        assert!(studio(&loading).is_none() && says(&loading, "Loading…"));
        let failed = github(&on, "g", &Feed { value: None, error: Some("timed out".into()), loading: false }, &l(), 1.0, &mut Fixed);
        assert!(says(&failed, "timed out") && says(&failed, "Couldn't load it"));
        assert_eq!(failed.hits.last().map(|h| &h.action), Some(&Action::Refresh));
    }
}
