//! The texts of the weather, world clock and countdown widgets at a moment,
//! in each widget's language, digits and calendar ([`super::lingo`]).

use chrono::{DateTime, Datelike as _, Local, NaiveDate, Offset as _, TimeZone as _, Timelike as _, Utc, Weekday};
use mandara_config::desktop_widgets::{CountdownMeasure, CountdownWidget, WeatherWidget, WorldClockWidget};
use mandara_i18n::{fill, tk};
use mandara_services::world_clock as wc;

use super::layout::{CityLine, CountdownStrings, CountdownTileStrings, DailyStrings, HourlyStrings, WeatherStrings};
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
    let (wind_number, wind_unit) = {
        let (written, speed) = crate::plugins::weather::wind_parts(scene.units, f.wind, scene.wind_unit);
        let unit = written.strip_prefix("{speed} ").unwrap_or("").to_string();
        (l.digits(speed), l.word(if unit.is_empty() { tk("km/h") } else { leak_static(&unit) }))
    };
    let today = f.timezone.map_or_else(|| now.date_naive(), |tz| now.with_timezone(&tz).date_naive());
    let days = f.days.iter().filter(|(d, ..)| *d > today).take(w.days() as usize).map(|(d, icon, min, max)| (l.date(d, "%a"), *icon, format!("{} {}", deg(*max), deg(*min)))).collect();
    let today_range = f.days.iter().find(|(date, ..)| *date == today).map(|(_, _, min, max)| (*min, *max));
    let daily: Vec<DailyStrings> = f.days.iter().take(7).map(|(d, icon, min, max)| {
        let is_today = *d == today;
        DailyStrings {
            day: if is_today { l.word(tk("Today")) } else { l.date(d, "%a") },
            weekday: l.date(d, "%a"),
            icon,
            min: deg(*min),
            max: deg(*max),
            min_c: *min,
            max_c: *max,
            precip: l.digits(format!("{}%", if is_today { f.rain_chance } else { 0 })),
            today: is_today,
        }
    }).collect();
    let hourly: Vec<HourlyStrings> = f.hours.iter().take(12).enumerate().map(|(i, (hour, icon, temp))| HourlyStrings {
        label: if i == 0 { l.word(tk("Now")) } else { hour_label(*hour, scene.h24, &l) },
        icon,
        temp: deg(*temp),
        temp_c: *temp,
        precip: String::new(),
    }).collect();
    let (high, low) = if w.high_low {
        today_range.map_or_else(|| {
            f.days.first().map_or((String::new(), String::new()), |(_, _, min, max)| (deg(*max), deg(*min)))
        }, |(min, max)| (deg(max), deg(min)))
    } else {
        (String::new(), String::new())
    };
    let uv = f.uv_index.max(0.0);
    let uv_label_key = if uv < 3.0 { tk("Low") } else if uv < 6.0 { tk("Moderate") } else if uv < 8.0 { tk("High") } else if uv < 11.0 { tk("Very high") } else { tk("Extreme") };
    let uv_text = if (uv - uv.round()).abs() < 0.05 { format!("{}", uv.round() as i32) } else { format!("{uv:.1}") };
    let (aqi, aqi_fraction, aqi_label) = match f.air_quality {
        Some(v) => {
            let key = match u16::from(v) {
                0..=50 => tk("Good"),
                51..=100 => tk("Moderate"),
                101..=150 => tk("Unhealthy for sensitive groups"),
                151..=200 => tk("Unhealthy"),
                201..=255 => tk("Very unhealthy"),
                _ => tk("Hazardous"),
            };
            (l.digits(v.to_string()), (f32::from(v) / 300.0).clamp(0.0, 1.0), l.word(key))
        }
        None => ("—".into(), 0.0, l.word(tk("Unknown"))),
    };
    // A card that has no precipitation switch always shows rain (the Rain
    // Forecast card's whole point), even after the setting was turned off
    // on another layout of the same widget.
    let precipitation = w.precipitation || !w.layout.controls().precipitation;
    let rain = if precipitation { if scene.units.is_imperial() { l.digits(format!("{:.2} in", f.precipitation / 25.4)) } else { l.digits(format!("{:.1} mm", f.precipitation)) } } else { String::new() };
    let rain_chance = if precipitation { l.digits(format!("{}%", f.rain_chance)) } else { String::new() };
    let rain_chance_fraction = if precipitation { f32::from(f.rain_chance) / 100.0 } else { 0.0 };
    let pressure = l.digits(format!("{:.0} hPa", f.pressure));
    let clock = l.digits(if scene.h24 { now.format("%H:%M").to_string() } else { now.format("%-I:%M %p").to_string() });
    let updated = if w.updated { l.digits(l.word(tk("Updated {time}")).replace("{time}", &clock)) } else { String::new() };
    let weekday = l.date(&today, "%A");
    let day_number = l.digits(today.day().to_string());
    let month = l.date(&today, "%B");
    let from_start = (today.weekday().num_days_from_monday() + 7 - scene.week_start % 7) % 7;
    let first = today - chrono::Duration::days(i64::from(from_start));
    let week = (0..7).map(|i| first + chrono::Duration::days(i)).map(|d| (l.date(&d, "%a"), l.digits(d.day().to_string()), d == today)).collect();
    let next_event = if w.events { scene.data.events.iter().find(|e| e.end_ms > now.timestamp_millis()) } else { None }.map(|e| {
        let time = if e.all_day {
            l.word(tk("All day"))
        } else {
            Local.timestamp_millis_opt(e.start_ms).single().map(|t| l.digits(if scene.h24 { t.format("%H:%M").to_string() } else { t.format("%-I:%M %p").to_string() })).unwrap_or_default()
        };
        (time, e.title.clone())
    });
    let phase = super::sky::moon_phase(now.timestamp());
    let phase_key = match ((phase * 8.0).round() as usize) % 8 {
        0 => tk("New moon"),
        1 => tk("Waxing crescent"),
        2 => tk("First quarter"),
        3 => tk("Waxing gibbous"),
        4 => tk("Full moon"),
        5 => tk("Waning gibbous"),
        6 => tk("Last quarter"),
        _ => tk("Waning crescent"),
    };
    let days_to_full = ((0.5 - phase).rem_euclid(1.0) * super::sky::SYNODIC_MONTH_DAYS as f32).round() as i64;
    let moon_next = if days_to_full == 0 {
        l.word(tk("Full moon today"))
    } else if days_to_full == 1 {
        l.word(tk("Full moon in 1 day"))
    } else {
        l.digits(l.word(tk("Full moon in {n} days")).replace("{n}", &days_to_full.to_string()))
    };
    let illum = ((1.0 - (phase * std::f32::consts::TAU).cos()) * 0.5 * 100.0).round() as i32;
    let (sun_progress, sun_is_up) = sun_progress(&f.sunrise, &f.sunset, now, f.is_day);
    let temp = deg(f.temp);
    let temp_full = l.digits(scene.units.format_temperature(f.temp));
    let motion = (w.animate && w.layout.animates() && !scene.reduce_motion).then(|| super::motion_seconds(now.timestamp_millis()));
    WeatherStrings {
        today: today_range,
        icon: f.icon,
        temp,
        condition: if w.condition { l.word(&f.condition) } else { String::new() },
        place: if w.location { f.place.clone() } else { String::new() },
        humidity,
        wind,
        days,
        rtl: l.rtl,
        temp_full,
        temp_c: f.temp,
        feels: deg(f.feels_like),
        high,
        low,
        wind_number,
        wind_unit,
        wind_dir: compass(f.wind_direction, &l),
        wind_degrees: f32::from(f.wind_direction),
        humidity_value: l.digits(f.humidity.to_string()),
        uv: l.digits(uv_text),
        uv_fraction: (uv / 11.0).clamp(0.0, 1.0),
        uv_label: l.word(uv_label_key),
        aqi,
        aqi_fraction,
        aqi_label,
        sunrise: l.digits(f.sunrise.clone()),
        sunset: l.digits(f.sunset.clone()),
        sun_progress,
        sun_is_up,
        rain,
        rain_chance,
        rain_chance_fraction,
        pressure,
        pressure_hpa: f.pressure,
        updated,
        clock,
        weekday,
        day_number,
        month,
        week,
        next_event,
        moon_phase: phase,
        moon_label: l.word(phase_key),
        moon_next,
        moon_illum: l.digits(format!("{illum}%")),
        hourly,
        daily,
        label_sunrise: l.word(tk("Sunrise")),
        label_sunset: l.word(tk("Sunset")),
        label_feels: l.word(tk("Feels like")),
        label_wind: l.word(tk("Wind")),
        label_humidity: l.word(tk("Humidity")),
        label_rain: l.word(tk("Rain")),
        label_pressure: l.word(tk("Pressure")),
        label_uv: l.word(tk("UV index")),
        label_air: l.word(tk("Air quality")),
        label_moon: l.word(tk("Moon")),
        label_aqi: l.word(tk("AQI")),
        detailed: w.details,
        wave_phase: motion.map(gpui_m3::wave::phase).unwrap_or(0.0),
        motion,
    }
}

/// The unit suffix of a wind key as a catalog-friendly static string.
fn leak_static(unit: &str) -> &'static str {
    match unit {
        "m/s" => tk("m/s"),
        "kn" => tk("kn"),
        "mph" => tk("mph"),
        _ => tk("km/h"),
    }
}

/// An hour of the hourly strip: `15` in 24-hour time, `3pm` in 12-hour.
fn hour_label(hour: u32, h24: bool, l: &Lingo) -> String {
    if h24 {
        l.digits(format!("{hour:02}"))
    } else {
        let h = match hour % 12 {
            0 => 12,
            v => v,
        };
        let suffix = l.word(if hour < 12 { tk("am") } else { tk("pm") });
        l.digits(format!("{h}{suffix}"))
    }
}

/// Eight-point compass label for a wind direction in degrees.
fn compass(degrees: u16, l: &Lingo) -> String {
    let key = match ((f32::from(degrees) / 45.0).round() as usize) % 8 {
        0 => tk("N"),
        1 => tk("NE"),
        2 => tk("E"),
        3 => tk("SE"),
        4 => tk("S"),
        5 => tk("SW"),
        6 => tk("W"),
        _ => tk("NW"),
    };
    l.word(key)
}

/// Sun's share of the day's daylight arc and whether it is up now.
fn sun_progress(sunrise: &str, sunset: &str, now: &DateTime<Local>, fallback_up: bool) -> (f32, bool) {
    let parse = |s: &str| -> Option<i64> {
        let mut parts = s.split(':');
        let h: i64 = parts.next()?.parse().ok()?;
        let m: i64 = parts.next()?.parse().ok()?;
        Some(h * 60 + m)
    };
    let now_min = i64::from(now.hour()) * 60 + i64::from(now.minute());
    let (Some(rise), Some(set)) = (parse(sunrise), parse(sunset)) else {
        return (0.5, fallback_up);
    };
    if set <= rise {
        return (0.5, fallback_up);
    }
    let progress = ((now_min - rise) as f32 / (set - rise) as f32).clamp(0.0, 1.0);
    (progress, now_min >= rise && now_min < set)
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
    const SAMPLE_DAYS: [(&str, f32, f32); 6] = [("sun", 19.0, 27.0), ("cloud-sun", 18.0, 25.0), ("rain", 16.0, 21.0), ("sun", 17.0, 24.0), ("cloud-sun", 18.0, 26.0), ("sun", 19.0, 28.0)];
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
        wind_direction: 315,
        uv_index: 6.0,
        precipitation: 0.0,
        pressure: 1012.0,
        air_quality: Some(24),
        rain_chance: 40,
        sunrise: "06:18".into(),
        sunset: "18:42".into(),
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
    use mandara_config::desktop_widgets::WeatherLayout;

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
    fn weather_content_switches_clear_only_their_text() {
        let now = at(2026, 11, 1);
        let scene = WidgetScene {
            forecast: Some(sample_forecast(now.date_naive())),
            data: crate::backdrop::widgets::WidgetData {
                events: vec![crate::backdrop::widgets::EventItem {
                    day: now.date_naive(),
                    last_day: now.date_naive(),
                    start_ms: now.timestamp_millis() + 3_600_000,
                    end_ms: now.timestamp_millis() + 7_200_000,
                    all_day: false,
                    title: "Standup".into(),
                    color: None,
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let full = weather(&WeatherWidget { layout: WeatherLayout::WeatherAndCalendar, ..Default::default() }, &scene, &now);
        assert!(!full.condition.is_empty() && !full.high.is_empty() && !full.low.is_empty() && full.next_event.is_some());
        let off = WeatherWidget { layout: WeatherLayout::WeatherAndCalendar, condition: false, high_low: false, events: false, ..Default::default() };
        let s = weather(&off, &scene, &now);
        assert!(s.condition.is_empty() && s.high.is_empty() && s.low.is_empty() && s.next_event.is_none());
        let quat = weather(&WeatherWidget { layout: WeatherLayout::QuatrefoilNight, precipitation: false, ..Default::default() }, &scene, &now);
        assert!(quat.rain.is_empty() && quat.rain_chance.is_empty() && quat.rain_chance_fraction == 0.0);
        let rain = weather(&WeatherWidget { layout: WeatherLayout::RainForecast, precipitation: false, ..Default::default() }, &scene, &now);
        assert!(!rain.rain.is_empty() && !rain.rain_chance.is_empty(), "Rain Forecast always shows rain");
        let updated = weather(&WeatherWidget { layout: WeatherLayout::WeatherCard3, updated: false, animate: false, ..Default::default() }, &scene, &now);
        assert!(updated.updated.is_empty() && updated.wave_phase == 0.0);
        let place = weather(&WeatherWidget { layout: WeatherLayout::WeatherMosaic, location: false, ..Default::default() }, &scene, &now);
        assert!(place.place.is_empty());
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
