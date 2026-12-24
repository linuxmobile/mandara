//! The texts of the weather, world clock and countdown widgets at a moment,
//! in each widget's language, digits and calendar ([`super::lingo`]).

use chrono::{DateTime, Datelike as _, Local, NaiveDate, Offset as _, Timelike as _, Utc, Weekday};
use mandara_config::desktop_widgets::{CountdownMeasure, CountdownWidget, WeatherWidget, WorldClockWidget};
use mandara_i18n::{fill, tk};
use mandara_services::world_clock as wc;

use super::layout::{CityLine, CountdownStrings, CountdownTileStrings, WeatherStrings};
use super::lingo::{self, Lingo};
use super::{Forecast, WidgetScene};

/// Seconds per hour and minute.
const S_PER_HOUR: i32 = 3600;
const S_PER_MIN: i32 = 60;
/// What joins the parts of a line.
const DOT: &str = " · ";

/// The weather widget's texts (empty strings while there is no forecast).
pub fn weather(w: &WeatherWidget, scene: &WidgetScene, now: &DateTime<Local>) -> WeatherStrings {
    let l = Lingo::of(&w.locale, scene.rtl);
    let Some(f) = scene.forecast.as_ref() else {
        return WeatherStrings { icon: "cloud", temp: "—".into(), condition: l.word(tk("Weather unavailable")), rtl: l.rtl, ..WeatherStrings::default() };
    };
    let deg = |c: f32| l.digits(scene.units.format_degrees(c));
    let humidity = if w.details { l.digits(format!("{}%", f.humidity)) } else { String::new() };
    let wind = if w.details {
        let (written, speed) = crate::plugins::weather::wind_parts(scene.units, f.wind, scene.wind_unit);
        mandara_i18n::tf(written, &[("speed", &l.digits(speed))])
    } else {
        String::new()
    };
    let today = f.timezone.map_or_else(|| now.date_naive(), |tz| now.with_timezone(&tz).date_naive());
    let days = f
        .days
        .iter()
        .filter(|(d, ..)| *d > today)
        .take(w.days() as usize)
        .map(|(d, icon, min, max)| (l.date(d, "%a"), *icon, format!("{} {}", deg(*max), deg(*min))))
        .collect();
    let today_range = f.days.iter().find(|(date, ..)| *date == today).map(|(_, _, min, max)| (*min, *max));
    WeatherStrings {
        today: today_range,
        icon: f.icon,
        temp: deg(f.temp),
        condition: l.word(&f.condition),
        place: if w.location { f.place.clone() } else { String::new() },
        humidity,
        wind,
        days,
        rtl: l.rtl,
    }
}

/// `+2 h`, `−5 h 30 m` (empty when it is the same time here).
fn offset(l: &Lingo, seconds: i32) -> String {
    if seconds == 0 {
        return String::new();
    }
    let sign = if seconds > 0 { "+" } else { "−" };
    let (h, m) = (seconds.abs() / S_PER_HOUR, seconds.abs() % S_PER_HOUR / S_PER_MIN);
    let text = match m {
        0 => format!("{sign}{h} {}", l.word(tk("h"))),
        _ => format!("{sign}{h} {} {m} {}", l.word(tk("h")), l.word(tk("m"))),
    };
    l.digits(text)
}

/// The world clock card's title, in the widget's language.
pub fn world_title(w: &WorldClockWidget, scene: &WidgetScene) -> String {
    Lingo::of(&w.locale, scene.rtl).word(tk("World clock"))
}

/// The world clock's cities at `now`: the first [`WorldClockWidget::max_cities`]
/// that resolve (unknown and repeated names are skipped, so a typo'd city
/// never takes a slot from a real one).
pub fn cities(w: &WorldClockWidget, scene: &WidgetScene, now: &DateTime<Local>) -> Vec<CityLine> {
    let l = Lingo::of(&w.locale, scene.rtl);
    let entries = if w.cities.is_empty() { &scene.world_cities } else { &w.cities };
    let utc = now.with_timezone(&Utc);
    let here = now.offset().fix().local_minus_utc();
    let mut seen = Vec::new();
    entries
        .iter()
        .filter_map(|e| wc::resolve(e))
        .filter(|p| {
            let fresh = !seen.contains(&p.key);
            seen.push(p.key.clone());
            fresh
        })
        .take(w.max_cities())
        .map(|p| {
            let there = utc.with_timezone(&p.tz);
            let shift = there.offset().fix().local_minus_utc() - here;
            let days = (there.date_naive() - now.date_naive()).num_days();
            let mut note = Vec::new();
            if w.offsets {
                note.extend(Some(offset(&l, shift)).filter(|s| !s.is_empty()));
                match days {
                    1 => note.push(l.word(tk("Tomorrow"))),
                    -1 => note.push(l.word(tk("Yesterday"))),
                    _ => {}
                }
            }
            let name = p.name.clone();
            let night = p.coords.is_some_and(|(lat, lon)| wc::sky(wc::solar_altitude(lat, lon, utc)) == wc::Sky::Night);
            let time = if scene.h24 { there.format("%H:%M").to_string() } else { there.format("%-I:%M").to_string() };
            CityLine { name, time: l.digits(time), note: note.join(DOT), night }
        })
        .collect()
}

/// The day a countdown counts to: its date, else the next New Year's Day.
pub fn countdown_target(c: &CountdownWidget, today: NaiveDate) -> NaiveDate {
    NaiveDate::parse_from_str(c.date.trim(), "%Y-%m-%d").ok().unwrap_or_else(|| NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap_or(today))
}

/// Minutes in a day.
const MINUTES_PER_DAY: u32 = 24 * 60;
/// Saturday, the weekend's first day in the `Week` tile's phrase.
const WEEKEND_START: Weekday = Weekday::Sat;

/// `"{n} days to <place>"` with its singular twin.
fn days_to(l: &Lingo, days: i64, day: &'static str, days_key: &'static str, place: &str) -> String {
    let key = if days == 1 { day } else { days_key };
    let place = place.to_string();
    fill(&l.word(key), &[("n", &l.digits(days.abs().to_string())), ("month", &place), ("year", &place)])
}

/// The countdown's tiles at `now`: one per chosen measure.
pub fn countdown(c: &CountdownWidget, scene: &WidgetScene, now: &DateTime<Local>) -> CountdownStrings {
    let l = Lingo::of(&c.locale, scene.rtl);
    let today = now.date_naive();
    let tiles = c.measures().iter().map(|&measure| tile(c, &l, measure, today, now)).collect();
    CountdownStrings { tiles, rtl: l.rtl }
}

/// One tile's texts at `now`.
fn tile(c: &CountdownWidget, l: &Lingo, measure: CountdownMeasure, today: NaiveDate, now: &DateTime<Local>) -> CountdownTileStrings {
    match measure {
        CountdownMeasure::Minutes => {
            let left = MINUTES_PER_DAY - (now.hour() * 60 + now.minute());
            CountdownTileStrings { measure, label: l.word(tk("Minutes left")), big: l.digits(left.to_string()), value: String::new(), sub: String::new() }
        }
        CountdownMeasure::Week => {
            let dow = today.weekday().num_days_from_monday();
            let sat = WEEKEND_START.num_days_from_monday();
            let value = if dow >= sat {
                l.word(tk("Weekend"))
            } else {
                days_to(l, (sat - dow) as i64, tk("{n} day to weekend"), tk("{n} days to weekend"), "")
            };
            CountdownTileStrings { measure, label: l.word(tk("Week")), big: String::new(), value, sub: String::new() }
        }
        CountdownMeasure::Month => {
            let next = NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).filter(|_| today.month() == 12).or_else(|| NaiveDate::from_ymd_opt(today.year(), today.month() + 1, 1)).unwrap_or(today);
            let days = (next - today).num_days();
            let month = l.date(&next, "%B");
            let value = days_to(l, days, tk("{n} day to {month}"), tk("{n} days to {month}"), &month);
            CountdownTileStrings { measure, label: l.word(tk("Month")), big: String::new(), value, sub: String::new() }
        }
        CountdownMeasure::Year => {
            let next = NaiveDate::from_ymd_opt(today.year() + 1, 1, 1).unwrap_or(today);
            let days = (next - today).num_days();
            let value = days_to(l, days, tk("{n} day to {year}"), tk("{n} days to {year}"), &l.digits(next.year().to_string()));
            CountdownTileStrings { measure, label: l.word(tk("Year")), big: String::new(), value, sub: String::new() }
        }
        CountdownMeasure::Date => {
            let target = countdown_target(c, today);
            let days = (target - today).num_days();
            let (value, big) = match days {
                0 => (l.word(tk("Today")), String::new()),
                d if d > 0 => (l.word(tk("Days until")), l.digits(d.to_string())),
                d if c.count_up => (l.word(tk("Days since")), l.digits((-d).to_string())),
                _ => (l.word(tk("Today")), String::new()),
            };
            let label = match c.title.trim() {
                "" if c.date.trim().is_empty() => l.word(tk("New Year")),
                t => t.to_string(),
            };
            let sub = if c.show_date { lingo::dated(l, &target, tk("%-d %B %Y")) } else { String::new() };
            CountdownTileStrings { measure, label, big, value, sub }
        }
    }
}

/// A forecast for previews and Studio's gallery: an example, never shown
/// as the real weather.
/// The preview's hours (Studio's gallery shows the widget's shape).
const SAMPLE_FIRST_HOUR: u32 = 9;
const SAMPLE_HOURS: [(&str, f32); 12] = [("sun", 19.0), ("sun", 21.0), ("sun", 23.0), ("cloud-sun", 24.0), ("cloud-sun", 25.0), ("cloud-sun", 26.0), ("cloud", 25.0), ("cloud", 24.0), ("rain", 22.0), ("rain", 21.0), ("cloud-moon", 20.0), ("cloud-moon", 19.0)];

/// Synthetic weather for labelled previews, anchored to the supplied date.
pub fn sample_forecast(today: NaiveDate) -> Forecast {
    const SAMPLE_DAYS: [(&str, f32, f32); 4] = [("sun", 19.0, 27.0), ("cloud-sun", 18.0, 25.0), ("rain", 16.0, 21.0), ("sun", 17.0, 24.0)];
    Forecast {
        icon: "cloud-sun",
        temp: 23.0,
        feels_like: 24.0,
        humidity: 58,
        wind: 14.0,
        condition: tk("Partly cloudy").to_string(),
        place: mandara_config::desktop::defaults::PLACE.to_string(),
        days: std::iter::once((today, "cloud-sun", 19.0, 26.0)).chain(SAMPLE_DAYS.iter().enumerate().map(|(i, (icon, min, max))| (today + chrono::Days::new(i as u64 + 1), *icon, *min, *max))).collect(),
        hours: SAMPLE_HOURS.iter().enumerate().map(|(i, (icon, t))| ((SAMPLE_FIRST_HOUR + i as u32) % 24, *icon, *t)).collect(),
        kind: 1,
        is_day: true,
        timezone: None,
    }
}

/// `now` at a time zone offset, for tests.
#[cfg(test)]
fn at(y: i32, m: u32, d: u32) -> DateTime<Local> {
    use chrono::TimeZone as _;
    Local.with_ymd_and_hms(y, m, d, 12, 0, 0).single().expect("a local noon")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_ranges_follow_render_time_in_the_forecast_timezone() {
        let first = NaiveDate::from_ymd_opt(2026, 11, 5).unwrap();
        let mut forecast = sample_forecast(first);
        forecast.timezone = Some("America/New_York".parse().unwrap());
        let mut scene = WidgetScene { forecast: Some(forecast), ..Default::default() };
        let now = |value: &str| DateTime::parse_from_rfc3339(value).unwrap().with_timezone(&Local);
        let before = now("2026-11-06T04:59:59Z");
        let after = now("2026-11-06T05:00:00Z");
        let widget = WeatherWidget::default();
        assert_eq!(weather(&widget, &scene, &before).today, Some((19.0, 26.0)));
        assert_eq!(weather(&widget, &scene, &after).today, Some((19.0, 27.0)));
        scene.forecast.as_mut().unwrap().days.retain(|(date, ..)| *date == first);
        assert_eq!(weather(&widget, &scene, &after).today, None, "yesterday's range is never reused offline");
    }

    #[test]
    fn countdowns_count_to_the_date_and_past_it() {
        let scene = WidgetScene::default();
        let c = CountdownWidget { date: "2026-12-25".into(), title: "Holiday".into(), ..Default::default() };
        let date_tile = |w: &CountdownWidget, now: &DateTime<Local>| countdown(w, &scene, now).tiles.into_iter().find(|t| t.measure == CountdownMeasure::Date).expect("the date tile");
        let s = date_tile(&c, &at(2026, 12, 20));
        assert_eq!((s.big.as_str(), s.label.as_str(), s.value.as_str()), ("5", "Holiday", "Days until"));
        assert_eq!(date_tile(&c, &at(2026, 12, 25)).big, "", "on the day: today");
        assert_eq!(date_tile(&c, &at(2026, 12, 27)).big, "2", "then days since");
        let off = CountdownWidget { count_up: false, ..c };
        assert_eq!(date_tile(&off, &at(2026, 12, 27)).big, "");
        // No date: the next New Year.
        assert_eq!(countdown_target(&CountdownWidget::default(), NaiveDate::from_ymd_opt(2026, 3, 1).expect("date")), NaiveDate::from_ymd_opt(2027, 1, 1).expect("date"));
        // No tiles picked (as saved before tiles existed): the date tile alone.
        assert_eq!(countdown(&CountdownWidget::default(), &scene, &at(2026, 12, 20)).tiles.len(), 1);
    }

    #[test]
    fn period_tiles_count_what_is_left_of_the_day_week_month_and_year() {
        fn value_at(c: &CountdownWidget, scene: &WidgetScene, measure: CountdownMeasure, now: &DateTime<Local>) -> String {
            countdown(c, scene, now).tiles.iter().find(|t| t.measure == measure).expect("the tile").value.clone()
        }
        let scene = WidgetScene { rtl: false, ..Default::default() };
        let c = CountdownWidget { tiles: CountdownMeasure::ALL.to_vec(), ..Default::default() };
        // Monday 7 December 2026, at noon (the `at` helper).
        let monday = countdown(&c, &scene, &at(2026, 12, 7)).tiles;
        let get = |m: CountdownMeasure| monday.iter().find(|t| t.measure == m).expect("the tile").clone();
        assert_eq!(get(CountdownMeasure::Minutes).big, "720", "noon: half the day left");
        assert_eq!(get(CountdownMeasure::Week).value, "5 days to weekend");
        assert_eq!(get(CountdownMeasure::Month).value, "25 days to January");
        assert_eq!(get(CountdownMeasure::Year).value, "25 days to 2027");
        // Friday: one day to the weekend, singular.
        assert_eq!(value_at(&c, &scene, CountdownMeasure::Week, &at(2026, 12, 11)), "1 day to weekend");
        // Saturday and Sunday: the weekend itself.
        assert_eq!(value_at(&c, &scene, CountdownMeasure::Week, &at(2026, 12, 12)), "Weekend");
        assert_eq!(value_at(&c, &scene, CountdownMeasure::Week, &at(2026, 12, 13)), "Weekend");
        // The last day of the month and of the year: one day to go.
        assert_eq!(value_at(&c, &scene, CountdownMeasure::Month, &at(2026, 12, 31)), "1 day to January");
        assert_eq!(value_at(&c, &scene, CountdownMeasure::Year, &at(2026, 12, 31)), "1 day to 2027");
        // Every picked measure shows exactly once, in the picked order.
        let picked = CountdownWidget { tiles: vec![CountdownMeasure::Year, CountdownMeasure::Minutes], ..Default::default() };
        let shown: Vec<CountdownMeasure> = countdown(&picked, &scene, &at(2026, 12, 7)).tiles.iter().map(|t| t.measure).collect();
        assert_eq!(shown, [CountdownMeasure::Year, CountdownMeasure::Minutes]);
    }

    #[test]
    fn weather_texts_use_the_forecast_and_the_language() {
        let now = at(2026, 11, 1);
        let scene = WidgetScene { forecast: Some(sample_forecast(now.date_naive())), ..WidgetScene::default() };
        let w = WeatherWidget { locale: mandara_config::desktop_widgets::TextOptions { language: "de".into(), ..Default::default() }, ..Default::default() };
        let s = weather(&w, &scene, &now);
        assert!(!s.rtl && s.temp.starts_with('2'), "{}", s.temp);
        assert!(s.humidity.ends_with('%') && !s.humidity.is_empty(), "humidity as a bare value: {}", s.humidity);
        assert!(s.wind.contains("km/h"), "wind in the scene's units: {}", s.wind);
        assert_eq!(s.days.len(), w.days().min(4) as usize);
        let off = WeatherWidget { details: false, ..Default::default() };
        let hidden = weather(&off, &scene, &now);
        assert!(hidden.humidity.is_empty() && hidden.wind.is_empty(), "details off invents no humidity or wind");
        // As the panel says it: in the unit chosen for wind, halves up.
        use mandara_config::desktop::WindUnit;
        let wind = |wind_unit, kmh| {
            let forecast = Forecast { wind: kmh, ..sample_forecast(now.date_naive()) };
            let scene = WidgetScene { forecast: Some(forecast), wind_unit, ..WidgetScene::default() };
            weather(&WeatherWidget { details: true, ..Default::default() }, &scene, &now).wind
        };
        for (unit, kmh, said) in [(WindUnit::MetersPerSecond, 36.0, "10 m/s"), (WindUnit::Knots, 36.0, "19 kn"), (WindUnit::Auto, 12.5, "13 km/h")] {
            let got = wind(unit, kmh);
            assert_eq!(got, said);
        }
        let none = weather(&WeatherWidget::default(), &WidgetScene::default(), &now);
        assert!(none.days.is_empty() && none.place.is_empty() && none.humidity.is_empty() && none.wind.is_empty());
    }

    #[test]
    fn world_clock_cities_resolve_and_note_their_offsets() {
        let scene = WidgetScene { world_cities: vec!["Tokyo".into(), "Tokyo".into(), "nowhere-at-all".into()], ..WidgetScene::default() };
        let list = cities(&WorldClockWidget::default(), &scene, &Local::now());
        assert_eq!(list.len(), 1, "unknown and repeated cities are left out");
        assert_eq!(list[0].time.len(), 5);
    }

    #[test]
    fn world_clock_shows_only_the_first_max_cities() {
        let many = ["Tokyo", "London", "New York", "Sydney", "Paris", "Berlin"];
        let scene = WidgetScene { world_cities: many.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let now = Local::now();
        let capped = WorldClockWidget { max_cities: 2, ..WorldClockWidget::default() };
        let list = cities(&capped, &scene, &now);
        assert_eq!(list.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), ["Tokyo", "London"], "the cap keeps list order");
        // A cap of zero clamps to one city, never an empty card by accident.
        let zero = WorldClockWidget { max_cities: 0, ..WorldClockWidget::default() };
        assert_eq!(cities(&zero, &scene, &now).len(), 1);
    }
}
