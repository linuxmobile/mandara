//! The weather widget collection: forty-four Material 3 Expressive faces
//! built from the shared painted marks. Each face sizes itself from
//! reference pixels scaled by `k` (the widget's placement scale), fits its
//! text to its cells and mirrors its reading order in right-to-left
//! languages.

use std::f32::consts::{PI, TAU};

use mandara_config::desktop_widgets::{FontRole, WeatherLayout, WeatherWidget};
use mandara_core::shape::Shape;

use super::layout::{
    Composition, DailyStrings, HourlyStrings, InkRole, Mark, MarkKind, Measure, TextStyle, WeatherStrings, face, fit, style,
};

/// Reference corner lengths and gaps, in reference px at 1080 px.
const CARD_R: f32 = 32.0;
const TILE_R: f32 = 22.0;
const ALPHA_MUTED: f32 = 0.7;
/// Opacity and geometry of the vertical forecast tower's travelling wave
/// (reference px): four long loops across the card, measured from the
/// reference screenshot, so it reads at the same weight as the other cards.
const WAVE_ALPHA: f32 = 0.3;
const TOWER_WAVE_AMP: f32 = 2.5;
const TOWER_WAVE_WAVELENGTH: f32 = 40.0;
const TOWER_WAVE_STROKE: f32 = 3.0;

/// The weather collection's tonal turn from the theme accent toward the
/// indigo-lavender palette the cards are drawn in.
const WEATHER_TURN: u16 = 80;

fn tint() -> InkRole {
    InkRole::Tint(WEATHER_TURN)
}

fn soft() -> InkRole {
    InkRole::Soft(WEATHER_TURN)
}

fn mist() -> InkRole {
    InkRole::Mist(WEATHER_TURN)
}

fn deep() -> InkRole {
    InkRole::Deep(WEATHER_TURN)
}

fn cloud() -> InkRole {
    InkRole::Cloud
}

fn panel() -> InkRole {
    InkRole::Panel
}

fn on_panel() -> InkRole {
    InkRole::OnPanel
}

fn rect(out: &mut Vec<Mark>, x: f32, y: f32, w: f32, h: f32, radius: f32, ink: InkRole) {
    out.push(Mark::new(MarkKind::Rect { x, y, w, h, radius, width: 0.0 }, ink).flat());
}

fn rect_a(out: &mut Vec<Mark>, x: f32, y: f32, w: f32, h: f32, radius: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Rect { x, y, w, h, radius, width: 0.0 }, ink).flat().dim(alpha));
}

fn shaped_a(out: &mut Vec<Mark>, x: f32, y: f32, w: f32, h: f32, shape: Shape, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Shaped { x, y, w, h, shape, width: 0.0 }, ink).flat().dim(alpha));
}

fn disc_a(out: &mut Vec<Mark>, cx: f32, cy: f32, r: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Disc { c: (cx, cy), r }, ink).flat().dim(alpha));
}

fn arc_a(out: &mut Vec<Mark>, cx: f32, cy: f32, r: f32, width: f32, start: f32, sweep: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Arc { c: (cx, cy), r, width, start, sweep }, ink).flat().dim(alpha));
}

fn line_a(out: &mut Vec<Mark>, a: (f32, f32), b: (f32, f32), width: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Line { a, b, width }, ink).flat().dim(alpha));
}

fn icon_a(out: &mut Vec<Mark>, name: &'static str, x: f32, y: f32, size: f32, ink: InkRole, alpha: f32) {
    out.push(Mark::new(MarkKind::Icon { name, x, y, size }, ink).flat().dim(alpha));
}

/// Marks an animated drawing live; still previews and motion-off cards keep
/// it on the static plane.
fn live_if(mark: Mark, anim: Option<f32>) -> Mark {
    if anim.is_some() { mark.live() } else { mark }
}

/// Transparent live mark that reserves a repaint area: its bounds stay fixed
/// through the animation so the live plane never clips a moving frame.
fn reserve_live(out: &mut Vec<Mark>, x: f32, y: f32, w: f32, h: f32) {
    out.push(Mark::new(MarkKind::Rect { x, y, w, h, radius: 0.0, width: 0.0 }, InkRole::Fg).dim(0.0).live());
}

/// A slow sine oscillator at `anim` seconds, period in seconds, phase in radians.
fn osc(anim: Option<f32>, period: f32, phase: f32) -> f32 {
    anim.map_or(0.0, |t| ((t / period) * TAU + phase).sin())
}

fn cloud_art(out: &mut Vec<Mark>, cx: f32, cy: f32, w: f32, alpha: f32, anim: Option<f32>) {
    let cx = cx + osc(anim, 5.0, 0.0) * w * 0.018;
    let cy = cy + osc(anim, 4.0, 1.2) * w * 0.010;
    let parts = [(-0.25_f32, 0.08_f32, 0.19_f32), (0.0, -0.06, 0.26), (0.24, 0.06, 0.20)];
    // A soft blue rim keeps the white cloud legible on pale tinted cards.
    for (dx, y, r) in parts {
        out.push(live_if(Mark::new(MarkKind::Disc { c: (cx + dx * w, cy + y * w + w * 0.035), r: (r + 0.035) * w }, panel()).flat().dim(0.22 * alpha), anim));
    }
    out.push(live_if(Mark::new(MarkKind::Rect { x: cx - 0.465 * w, y: cy + 0.02 * w + w * 0.035, w: 0.93 * w, h: 0.33 * w, radius: 0.165 * w, width: 0.0 }, panel()).flat().dim(0.22 * alpha), anim));
    for (dx, y, r) in parts {
        out.push(live_if(Mark::new(MarkKind::Disc { c: (cx + dx * w, cy + y * w), r: r * w }, InkRole::Fluff).flat().dim(alpha), anim));
    }
    out.push(live_if(Mark::new(MarkKind::Rect { x: cx - 0.43 * w, y: cy + 0.04 * w, w: 0.86 * w, h: 0.28 * w, radius: 0.14 * w, width: 0.0 }, InkRole::Fluff).flat().dim(alpha), anim));
}

fn sun_blob(out: &mut Vec<Mark>, cx: f32, cy: f32, w: f32, alpha: f32, anim: Option<f32>) {
    let d = w * (1.0 + 0.025 * osc(anim, 4.0, 0.0));
    let spin = anim.map_or(0.0, |t| (t / 18.0 * TAU).to_degrees());
    let center = (d / 2.0, d / 2.0);
    let pts = Shape::Cookie { lobes: 8, depth: 0.06 }.outline(d, d).into_iter().map(|p| {
        let r = mandara_core::shape::rotate(p, center, spin);
        (cx - d / 2.0 + r.0, cy - d / 2.0 + r.1)
    }).collect();
    out.push(live_if(Mark::new(MarkKind::Poly { pts }, InkRole::Sun).flat().dim(alpha), anim));
}

fn moon_crescent(out: &mut Vec<Mark>, cx: f32, cy: f32, r: f32, ink: InkRole, cut: InkRole, alpha: f32, anim: Option<f32>) {
    if anim.is_some() {
        reserve_live(out, cx - r * 1.45, cy - r * 1.45, r * 2.9, r * 2.9);
    }
    let cy = cy + osc(anim, 3.6, 0.0) * r * 0.05;
    out.push(live_if(Mark::new(MarkKind::Disc { c: (cx, cy), r }, ink).flat().dim(alpha), anim));
    out.push(live_if(Mark::new(MarkKind::Disc { c: (cx + r * 0.42, cy - r * 0.16), r: r * 0.90 }, cut).flat(), anim));
}

fn animated_icon(out: &mut Vec<Mark>, name: &'static str, x: f32, y: f32, size: f32, ink: InkRole, alpha: f32, anim: Option<f32>) {
    if anim.is_some() {
        let pad = size * 0.06;
        reserve_live(out, x - pad, y - pad, size + 2.0 * pad, size + 2.0 * pad);
    }
    let bob = osc(anim, 3.2, 0.0) * size * 0.035;
    let side = size * (1.0 + 0.02 * osc(anim, 4.0, 0.8));
    out.push(live_if(
        Mark::new(MarkKind::Icon { name, x: x + (size - side) / 2.0, y: y + (size - side) / 2.0 + bob, size: side }, ink).flat().dim(alpha),
        anim,
    ));
}

fn weather_art(out: &mut Vec<Mark>, name: &'static str, x: f32, y: f32, size: f32, alpha: f32, anim: Option<f32>) {
    let (cx, cy) = (x + size / 2.0, y + size / 2.0);
    if anim.is_some() {
        let pad = size * 0.06;
        reserve_live(out, x - pad, y - pad, size + 2.0 * pad, size + 2.0 * pad);
    }
    match name {
        "sun" => sun_blob(out, cx, cy, size * 0.86, alpha, anim),
        "cloud-sun" => {
            sun_blob(out, x + size * 0.36, y + size * 0.31, size * 0.65, alpha, anim);
            cloud_art(out, x + size * 0.60, y + size * 0.59, size * 0.69, alpha, anim);
        }
        "cloud-moon" => {
            animated_icon(out, "moon", x + size * 0.50, y + size * 0.06, size * 0.40, panel(), alpha, anim);
            cloud_art(out, x + size * 0.42, y + size * 0.58, size * 0.72, alpha, anim);
        }
        "cloud" => cloud_art(out, cx, cy + size * 0.02, size * 0.84, alpha, anim),
        "rain" | "drizzle" => {
            cloud_art(out, cx, y + size * 0.40, size * 0.84, alpha, anim);
            for (i, k) in [-0.22_f32, 0.0, 0.22].into_iter().enumerate() {
                let phase = anim.map_or(0.0, |t| (t / 0.8 + i as f32 * 0.31).rem_euclid(1.0));
                let start_y = if anim.is_some() { y + size * (0.60 + 0.22 * phase) } else { y + size * 0.68 };
                let drop_alpha = if anim.is_some() { alpha * (0.35 + 0.65 * (1.0 - phase)) } else { alpha };
                out.push(live_if(Mark::new(MarkKind::Line { a: (cx + k * size, start_y), b: (cx + k * size - size * 0.06, start_y + size * 0.13), width: size * 0.09 }, panel()).flat().dim(drop_alpha), anim));
            }
        }
        "snow" => {
            cloud_art(out, cx, y + size * 0.40, size * 0.84, alpha, anim);
            for (i, k) in [-0.22_f32, 0.0, 0.22].into_iter().enumerate() {
                let phase = anim.map_or(0.0, |t| (t / 1.5 + i as f32 * 0.33).rem_euclid(1.0));
                let yy = if anim.is_some() { y + size * (0.70 + 0.20 * phase) } else { y + size * 0.83 };
                let xx = cx + k * size + osc(anim, 2.4, i as f32 * 1.7) * size * 0.05;
                out.push(live_if(Mark::new(MarkKind::Disc { c: (xx, yy), r: size * 0.07 }, panel()).flat().dim(alpha), anim));
            }
        }
        "fog" => {
            for i in 0..3 {
                let shift = osc(anim, 3.6, i as f32 * 0.9) * size * 0.05;
                let yy = y + size * (0.30 + i as f32 * 0.20);
                out.push(live_if(Mark::new(MarkKind::Line { a: (x + size * 0.18 + shift, yy), b: (x + size * 0.82 + shift, yy), width: size * 0.08 }, panel()).flat().dim(alpha), anim));
            }
        }
        "bolt" => {
            cloud_art(out, cx, y + size * 0.40, size * 0.84, alpha, anim);
            let wobble = osc(anim, 1.8, 0.0) * size * 0.012;
            let opacity = if anim.is_some() { alpha * (0.82 + 0.18 * osc(anim, 1.5, 0.0)) } else { alpha };
            let pts = vec![(x + size * 0.56, y + size * 0.62), (x + size * 0.38, y + size * 0.82), (x + size * 0.55, y + size * 0.82), (x + size * 0.44, y + size * 1.0), (x + size * 0.72, y + size * 0.72), (x + size * 0.55, y + size * 0.72)]
                .into_iter().map(|(px, py)| (px + wobble, py)).collect();
            out.push(live_if(Mark::new(MarkKind::Poly { pts }, InkRole::Sun).flat().dim(opacity), anim));
        }
        "moon" => animated_icon(out, "moon", x + size * 0.12, y + size * 0.12, size * 0.76, panel(), alpha, anim),
        _ => animated_icon(out, name, x, y, size, panel(), alpha, anim),
    }
}

/// Places text in the `[x, x + width]` region, aligned from the reading
/// start (`0`), centre (`0.5`) or end (`1`). Text is cut with an ellipsis
/// when it does not fit.
fn label_a(
    out: &mut Vec<Mark>,
    m: &mut dyn Measure,
    value: &str,
    st: TextStyle,
    x: f32,
    y: f32,
    width: f32,
    ink: InkRole,
    align: f32,
    rtl: bool,
    alpha: f32,
) -> (f32, f32) {
    let value = fit(value, &st, width.max(0.0), m);
    let (w, h) = m.measure(&value, &st);
    let a = if rtl { 1.0 - align } else { align };
    let tx = x + (width - w).max(0.0) * a;
    out.push(Mark::new(MarkKind::Text { text: value, style: st, x: tx, y, w, h }, ink).flat().dim(alpha));
    (w, h)
}

#[allow(clippy::too_many_arguments)]
fn label(
    out: &mut Vec<Mark>,
    m: &mut dyn Measure,
    value: &str,
    st: TextStyle,
    x: f32,
    y: f32,
    width: f32,
    ink: InkRole,
    align: f32,
    rtl: bool,
) -> (f32, f32) {
    label_a(out, m, value, st, x, y, width, ink, align, rtl, 1.0)
}

fn mx(x: f32, w: f32, total: f32, rtl: bool) -> f32 {
    if rtl { total - x - w } else { x }
}

fn day_of(s: &WeatherStrings, i: usize) -> DailyStrings {
    s.daily.get(i).cloned().unwrap_or_else(|| DailyStrings { icon: s.icon, ..DailyStrings::default() })
}

fn hour_of(s: &WeatherStrings, i: usize) -> HourlyStrings {
    s.hourly.get(i).cloned().unwrap_or_else(|| HourlyStrings { label: String::new(), icon: s.icon, temp: s.temp.clone(), temp_c: s.temp_c, precip: String::new() })
}

fn sun_position(s: &WeatherStrings) -> f32 {
    s.sun_progress.clamp(0.0, 1.0)
}

/// Forty-four weather faces. Hero keeps its own painter (`layout.rs`).
pub fn weather_widget(w: &WeatherWidget, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Composition {
    let role = w.look.font;
    let days = w.days();
    let marks = match w.layout {
        WeatherLayout::Hero => Vec::new(),
        WeatherLayout::WeatherClockBar => weather_clock_bar(role, s, k, m),
        WeatherLayout::VerticalForecastTower => vertical_forecast_tower(role, s, k, m, days),
        WeatherLayout::WeatherForecast4Days => weather_forecast4(role, s, k, m, days),
        WeatherLayout::WeatherAndCalendar => weather_and_calendar(role, s, k, m),
        WeatherLayout::MaterialWeatherCard => material_weather_card(role, s, k, m, true),
        WeatherLayout::MaterialWeatherCompact => material_weather_card(role, s, k, m, false),
        WeatherLayout::WeatherForecastWeekly => weather_forecast_weekly(role, s, k, m),
        WeatherLayout::MaterialWeatherRounded => material_weather_rounded(role, s, k, m),
        WeatherLayout::MaterialAirQuality => material_metric(role, s, k, m, MetricKind::Air),
        WeatherLayout::WeatherForecastHourly => weather_forecast_hourly(role, s, k, m),
        WeatherLayout::MaterialUvIndex => material_metric(role, s, k, m, MetricKind::Uv),
        WeatherLayout::MaterialSunrise => material_sun_card(role, s, k, m, false),
        WeatherLayout::MaterialWeatherBar => material_weather_bar(role, s, k, m),
        WeatherLayout::MaterialSunset => material_sun_card(role, s, k, m, true),
        WeatherLayout::MaterialSunriseSunset => material_sunrise_sunset(role, s, k, m),
        WeatherLayout::MaterialWeatherForecast4Days => material_forecast4(role, s, k, m, days),
        WeatherLayout::CloverAirQuality => clover_metric(role, s, k, m, MetricKind::Air),
        WeatherLayout::CloverUvIndex => clover_metric(role, s, k, m, MetricKind::Uv),
        WeatherLayout::TriCellRibbon => tri_cell_ribbon(role, s, k, m),
        WeatherLayout::QuatrefoilNight => quatrefoil_night(role, s, k, m),
        WeatherLayout::ConditionsBento => conditions_bento(role, s, k, m),
        WeatherLayout::FourHourStrip => four_hour_strip(role, s, k, m),
        WeatherLayout::TriHourSquare => tri_hour_square(role, s, k, m),
        WeatherLayout::Moonphase => moonphase_card(role, s, k, m),
        WeatherLayout::WeatherCard3 => weather_card3(role, s, k, m),
        WeatherLayout::WindSpeedDirection => wind_speed_direction(role, s, k, m),
        WeatherLayout::MaterialWeatherPill => material_weather_pill(role, s, k, m),
        WeatherLayout::WeatherBento => weather_bento(role, s, k, m),
        WeatherLayout::HourlyCurve => hourly_curve(role, s, k, m),
        WeatherLayout::DailyRangeStrip => daily_range_strip(role, s, k, m, days),
        WeatherLayout::WeatherForecast7Days => weather_forecast7(role, s, k, m, days),
        WeatherLayout::WeatherSummary => weather_summary(role, s, k, m),
        WeatherLayout::FeelsLikeTile => feels_like_tile(role, s, k, m),
        WeatherLayout::WindCompass => wind_compass(role, s, k, m),
        WeatherLayout::RainForecast => rain_forecast(role, s, k, m),
        WeatherLayout::PressureCard => pressure_card(role, s, k, m),
        WeatherLayout::MoonriseCard => moonrise_card(role, s, k, m),
        WeatherLayout::SunriseArc => sun_arc(role, s, k, m, false),
        WeatherLayout::SunsetArc => sun_arc(role, s, k, m, true),
        WeatherLayout::WeatherMosaic => weather_mosaic(role, s, k, m),
        WeatherLayout::ForecastTimeline => forecast_timeline(role, s, k, m, days),
        WeatherLayout::AirQualityBars => air_quality_bars(role, s, k, m),
        WeatherLayout::UvDial => uv_dial(role, s, k, m),
    };
    Composition::of(marks)
}

fn weather_clock_bar(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(380.0), px(92.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(26.0), tint());
    let lx = mx(px(8.0), px(214.0), w, s.rtl);
    rect(&mut out, lx, px(8.0), px(214.0), px(76.0), px(38.0), panel());
    label(&mut out, m, &s.clock, style(role, px(31.0), face::SEMIBOLD), lx, px(26.0), px(214.0), on_panel(), 0.5, s.rtl);
    let rx = mx(px(230.0), px(142.0), w, s.rtl);
    rect(&mut out, rx, px(8.0), px(142.0), px(76.0), px(38.0), cloud());
    let badge_x = if s.rtl { rx + px(142.0) - px(56.0) } else { rx + px(8.0) };
    shaped_a(&mut out, badge_x, px(23.0), px(46.0), px(46.0), Shape::Cookie { lobes: 8, depth: 0.08 }, soft(), 1.0);
    weather_art(&mut out, s.icon, badge_x + px(6.0), px(29.0), px(34.0), 1.0, s.motion);
    let tx = if s.rtl { rx + px(6.0) } else { rx + px(58.0) };
    label(&mut out, m, &s.temp, style(role, px(18.0), face::BOLD), tx, px(18.0), px(80.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(12.0), face::MEDIUM), tx, px(42.0), px(82.0), deep(), 0.0, s.rtl, 0.72);
    out
}

fn vertical_forecast_tower(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let rows = days.clamp(1, 4);
    let (w, h) = (px(190.0), px(116.0 + rows as f32 * 46.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(24.0), tint());
    label_a(&mut out, m, &s.place, style(role, px(10.0), face::MEDIUM), px(14.0), px(14.0), px(120.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    label(&mut out, m, &s.temp, style(role, px(34.0), face::BOLD), px(14.0), px(30.0), px(120.0), deep(), 0.0, s.rtl);
    let ix = mx(px(128.0), px(48.0), w, s.rtl);
    weather_art(&mut out, s.icon, ix, px(24.0), px(48.0), 1.0, s.motion);
    label_a(&mut out, m, &s.condition, style(role, px(10.0), face::REGULAR), px(14.0), px(76.0), px(150.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    let wave_w = px(162.0);
    let wave_wavelength = px(TOWER_WAVE_WAVELENGTH);
    out.push(
        Mark::new(MarkKind::Wave { x: px(14.0), y: px(103.0), w: wave_w, amp: px(TOWER_WAVE_AMP), waves: wave_w / wave_wavelength, width: px(TOWER_WAVE_STROKE), phase: s.wave_phase }, deep())
            .flat()
            .dim(WAVE_ALPHA)
            .live(),
    );
    for i in 0..rows as usize {
        let d = day_of(s, i);
        let y = px(116.0) + i as f32 * px(46.0);
        rect(&mut out, px(14.0), y, px(162.0), px(40.0), px(13.0), cloud());
        let day_x = if s.rtl { px(14.0) + px(162.0) - px(52.0) } else { px(14.0) + px(10.0) };
        label_a(&mut out, m, &d.weekday, style(role, px(10.0), face::MEDIUM), day_x, y + px(13.0), px(42.0), deep(), 0.0, s.rtl, 0.82);
        let ix = if s.rtl { px(14.0) + px(162.0) - px(66.0) } else { px(14.0) + px(58.0) };
        weather_art(&mut out, d.icon, ix, y + px(9.0), px(22.0), 1.0, None);
        let min_x = px(14.0) + px(162.0) - px(70.0);
        let max_x = px(14.0) + px(162.0) - px(36.0);
        label_a(&mut out, m, &d.min, style(role, px(10.0), face::MEDIUM), min_x, y + px(14.0), px(30.0), deep(), 1.0, s.rtl, 0.75);
        label(&mut out, m, &d.max, style(role, px(10.0), face::SEMIBOLD), max_x, y + px(14.0), px(28.0), deep(), 1.0, s.rtl);
    }
    out
}

fn weather_forecast4(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let rows = days.clamp(1, 4);
    let (w, h) = (px(230.0), px(14.0 + rows as f32 * 54.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(26.0), tint());
    for i in 0..rows as usize {
        let d = day_of(s, i);
        let y = px(12.0) + i as f32 * px(54.0);
        let selected = if i == 0 { s.daily.first().is_none_or(|x| x.today) } else { d.today };
        let (bg, ink) = if selected { (panel(), on_panel()) } else { (cloud(), deep()) };
        rect(&mut out, px(12.0), y, px(206.0), px(46.0), px(23.0), bg);
        let ix = if s.rtl { px(12.0) + px(206.0) - px(52.0) } else { px(12.0) + px(16.0) };
        weather_art(&mut out, d.icon, ix, y + px(10.0), px(26.0), 1.0, if i == 0 { s.motion } else { None });
        let day_region = (px(12.0) + px(58.0), px(100.0));
        label(&mut out, m, &d.day, style(role, px(14.0), face::SEMIBOLD), day_region.0, y + px(12.0), day_region.1, ink, 0.0, s.rtl);
        let max_region = if s.rtl { (px(12.0) + px(14.0), px(34.0)) } else { (px(12.0) + px(206.0) - px(78.0), px(34.0)) };
        let min_region = if s.rtl { (px(12.0) + px(52.0), px(30.0)) } else { (px(12.0) + px(206.0) - px(36.0), px(30.0)) };
        label(&mut out, m, &d.max, style(role, px(13.0), face::SEMIBOLD), max_region.0, y + px(13.0), max_region.1, ink, 1.0, s.rtl);
        label_a(&mut out, m, &d.min, style(role, px(12.0), face::MEDIUM), min_region.0, y + px(14.0), min_region.1, ink, 1.0, s.rtl, if selected { 0.8 } else { 0.65 });
    }
    out
}

fn weather_and_calendar(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(440.0), px(220.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(30.0), tint());
    let panel_x = mx(px(14.0), px(150.0), w, s.rtl);
    rect(&mut out, panel_x, px(14.0), px(150.0), px(192.0), px(24.0), panel());
    label(&mut out, m, &s.weekday, style(role, px(14.0), face::SEMIBOLD), panel_x, px(34.0), px(150.0), on_panel(), 0.5, s.rtl);
    label(&mut out, m, &s.day_number, style(role, px(72.0), face::BOLD), panel_x, px(66.0), px(150.0), on_panel(), 0.5, s.rtl);
    label_a(&mut out, m, &s.month, style(role, px(16.0), face::REGULAR), panel_x, px(150.0), px(150.0), on_panel(), 0.5, s.rtl, 0.85);
    let right_x = if s.rtl { px(16.0) } else { px(180.0) };
    let right_w = px(246.0);
    let icon_x = if s.rtl { right_x + right_w - px(62.0) } else { right_x };
    weather_art(&mut out, s.icon, icon_x, px(18.0), px(58.0), 1.0, s.motion);
    let temp_x = if s.rtl { right_x } else { right_x + px(62.0) };
    label(&mut out, m, &s.temp, style(role, px(36.0), face::BOLD), temp_x, px(22.0), px(86.0), deep(), 0.0, s.rtl);
    let stack_x = if s.rtl { right_x } else { right_x + px(152.0) };
    let stack_w = px(94.0);
    if !s.condition.is_empty() {
        label(&mut out, m, &s.condition, style(role, px(12.0), face::SEMIBOLD), stack_x, px(20.0), stack_w, deep(), 1.0, s.rtl);
    }
    if !s.high.is_empty() && !s.low.is_empty() {
        let hl = format!("H {}  L {}", s.high, s.low);
        label_a(&mut out, m, &hl, style(role, px(10.0), face::MEDIUM), stack_x, px(42.0), stack_w, deep(), 1.0, s.rtl, 0.72);
    }
    let week_y = px(88.0);
    rect(&mut out, right_x, week_y, right_w, px(60.0), px(20.0), cloud());
    let cell_w = right_w / 7.0;
    for (i, (name, day, today)) in s.week.iter().take(7).enumerate() {
        let col = if s.rtl { 6 - i } else { i };
        let cx = right_x + col as f32 * cell_w;
        if *today {
            rect(&mut out, cx + px(3.0), week_y + px(6.0), cell_w - px(6.0), px(48.0), px(16.0), panel());
        }
        let ink = if *today { on_panel() } else { deep() };
        label_a(&mut out, m, name, style(role, px(9.0), face::MEDIUM), cx, week_y + px(10.0), cell_w, ink, 0.5, s.rtl, 0.7);
        label(&mut out, m, day, style(role, px(12.0), face::SEMIBOLD), cx, week_y + px(29.0), cell_w, ink, 0.5, s.rtl);
    }
    if let Some((time, title)) = &s.next_event {
        let y = px(164.0);
        rect(&mut out, right_x, y, right_w, px(36.0), px(18.0), soft());
        let dot_x = if s.rtl { right_x + right_w - px(18.0) } else { right_x + px(14.0) };
        disc_a(&mut out, dot_x, y + px(18.0), px(4.0), panel(), 1.0);
        let text_x = if s.rtl { right_x + px(12.0) } else { right_x + px(28.0) };
        label(&mut out, m, &format!("{time}  {title}"), style(role, px(11.0), face::SEMIBOLD), text_x, y + px(11.0), right_w - px(42.0), deep(), 0.0, s.rtl);
    }
    out
}

fn material_weather_card(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, with_place: bool) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(210.0), px(210.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(26.0), tint());
    let icon_size = if with_place { px(92.0) } else { px(96.0) };
    weather_art(&mut out, s.icon, (w - icon_size) / 2.0, px(if with_place { 20.0 } else { 16.0 }), icon_size, 1.0, s.motion);
    let (temp_size, temp_y) = if with_place { (px(34.0), px(112.0)) } else { (px(46.0), px(116.0)) };
    label(&mut out, m, &s.temp_full, style(role, temp_size, face::BOLD), px(14.0), temp_y, w - px(28.0), deep(), 0.5, s.rtl);
    if with_place {
        if !s.place.is_empty() {
            label(&mut out, m, &s.place, style(role, px(18.0), face::MEDIUM), px(14.0), px(160.0), w - px(28.0), deep(), 0.5, s.rtl);
        }
    } else if !s.condition.is_empty() {
        label_a(&mut out, m, &s.condition, style(role, px(12.0), face::MEDIUM), px(14.0), px(176.0), w - px(28.0), deep(), 0.5, s.rtl, 0.75);
    }
    out
}

fn weather_forecast_weekly(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(420.0), px(210.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(30.0), tint());
    let left_x = mx(px(14.0), px(150.0), w, s.rtl);
    rect(&mut out, left_x, px(14.0), px(150.0), px(182.0), px(24.0), panel());
    label(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), left_x, px(30.0), px(150.0), on_panel(), 0.5, s.rtl);
    weather_art(&mut out, s.icon, left_x + px(48.0), px(52.0), px(54.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(36.0), face::BOLD), left_x, px(112.0), px(150.0), on_panel(), 0.5, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(11.0), face::REGULAR), left_x, px(160.0), px(150.0), on_panel(), 0.5, s.rtl, 0.85);
    let grid_x = if s.rtl { px(14.0) } else { px(176.0) };
    let grid_w = px(230.0);
    let cell_w = (grid_w - px(16.0)) / 3.0;
    let cell_h = (px(182.0) - px(10.0)) / 2.0;
    for i in 0..6 {
        let d = day_of(s, i);
        let col = if s.rtl { 2 - (i % 3) } else { i % 3 };
        let row = i / 3;
        let x = grid_x + col as f32 * (cell_w + px(8.0));
        let y = px(14.0) + row as f32 * (cell_h + px(10.0));
        rect(&mut out, x, y, cell_w, cell_h, px(18.0), cloud());
        label_a(&mut out, m, &d.weekday, style(role, px(10.0), face::MEDIUM), x, y + px(10.0), cell_w, deep(), 0.5, s.rtl, 0.7);
        weather_art(&mut out, d.icon, x + (cell_w - px(28.0)) / 2.0, y + px(24.0), px(28.0), 1.0, None);
        label(&mut out, m, &d.max, style(role, px(14.0), face::SEMIBOLD), x, y + px(58.0), cell_w, deep(), 0.5, s.rtl);
    }
    out
}

fn weather_forecast_hourly(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(420.0), px(180.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(30.0), tint());
    weather_art(&mut out, s.icon, px(20.0), px(14.0), px(42.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(32.0), face::BOLD), px(72.0), px(8.0), px(130.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.place, style(role, px(14.0), face::SEMIBOLD), px(250.0), px(14.0), px(150.0), deep(), 1.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(11.0), face::MEDIUM), px(250.0), px(38.0), px(150.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
    let strip_x = px(16.0);
    let strip_w = w - px(32.0);
    let gap = px(6.0);
    let col_w = (strip_w - gap * 5.0) / 6.0;
    for i in 0..6 {
        let hr = hour_of(s, i);
        let x = strip_x + i as f32 * (col_w + gap);
        let (bg, ink) = if i == 0 { (panel(), on_panel()) } else { (cloud(), deep()) };
        rect(&mut out, x, px(76.0), col_w, px(90.0), px(22.0), bg);
        label_a(&mut out, m, &hr.label, style(role, px(9.0), face::MEDIUM), x, px(84.0), col_w, ink, 0.5, s.rtl, 0.72);
        weather_art(&mut out, hr.icon, x + (col_w - px(26.0)) / 2.0, px(104.0), px(26.0), 1.0, None);
        label(&mut out, m, &hr.temp, style(role, px(11.0), face::SEMIBOLD), x, px(142.0), col_w, ink, 0.5, s.rtl);
    }
    out
}

fn material_weather_rounded(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(230.0), px(230.0));
    let mut out = Vec::new();
    shaped_a(&mut out, px(8.0), px(8.0), w - px(16.0), h - px(16.0), Shape::Cookie { lobes: 8, depth: 0.12 }, tint(), 1.0);
    weather_art(&mut out, s.icon, (w - px(68.0)) / 2.0, px(46.0), px(68.0), 1.0, s.motion);
    label(&mut out, m, &s.temp_full, style(role, px(42.0), face::BOLD), px(14.0), px(126.0), w - px(28.0), deep(), 0.5, s.rtl);
    if !s.condition.is_empty() {
        label_a(&mut out, m, &s.condition, style(role, px(13.0), face::MEDIUM), px(14.0), px(184.0), w - px(28.0), deep(), 0.5, s.rtl, 0.72);
    }
    out
}

#[derive(Copy, Clone)]
enum MetricKind {
    Air,
    Uv,
}

fn material_metric(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, kind: MetricKind) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(200.0), px(220.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), soft());
    rect(&mut out, 0.0, 0.0, w, px(112.0), px(28.0), tint());
    rect(&mut out, 0.0, px(84.0), w, px(28.0), 0.0, tint());
    let (value, label_text, short, icon) = match kind {
        MetricKind::Air => (&s.aqi, &s.aqi_label, &s.label_aqi, "wind"),
        MetricKind::Uv => (&s.uv, &s.uv_label, &s.label_uv, "sun"),
    };
    animated_icon(&mut out, icon, px(18.0), px(16.0), px(26.0), panel(), 1.0, s.motion);
    if s.detailed {
        label(&mut out, m, label_text, style(role, px(17.0), face::SEMIBOLD), px(18.0), px(48.0), px(164.0), deep(), 0.0, s.rtl);
        label_a(&mut out, m, short, style(role, px(10.0), face::MEDIUM), px(120.0), px(22.0), px(62.0), deep(), 1.0, s.rtl, 0.6);
    }
    if !s.place.is_empty() {
        label_a(&mut out, m, &s.place, style(role, px(12.0), face::MEDIUM), px(18.0), px(74.0), px(164.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    }
    label(&mut out, m, value, style(role, px(44.0), face::BOLD), px(20.0), px(132.0), px(160.0), deep(), 0.0, s.rtl);
    out
}

fn material_sun_card(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, sunset: bool) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(200.0), px(210.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    let (title, time) = if sunset { (&s.label_sunset, &s.sunset) } else { (&s.label_sunrise, &s.sunrise) };
    let clip = Shape::Rect { radius: px(28.0) }.outline(w, h);
    if sunset {
        if s.detailed {
            label_a(&mut out, m, title, style(role, px(14.0), face::MEDIUM), px(14.0), px(22.0), w - px(28.0), deep(), 0.5, s.rtl, 0.85);
        }
        label(&mut out, m, time, style(role, px(30.0), face::BOLD), px(14.0), px(44.0), w - px(28.0), deep(), 0.5, s.rtl);
        sun_fan(&mut out, w / 2.0, h, px(184.0), px(100.0), &clip, s.motion);
    } else {
        fan_down(&mut out, w / 2.0, 0.0, px(184.0), px(100.0), &clip, s.motion);
        if s.detailed {
            label_a(&mut out, m, title, style(role, px(14.0), face::MEDIUM), px(14.0), px(136.0), w - px(28.0), deep(), 0.5, s.rtl, 0.85);
        }
        label(&mut out, m, time, style(role, px(30.0), face::BOLD), px(14.0), px(158.0), w - px(28.0), deep(), 0.5, s.rtl);
    }
    out
}

/// Sutherland-Hodgman clip of `subject` against the convex polygon `clip`.
fn clip_polygon(subject: &[(f32, f32)], clip: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if subject.is_empty() || clip.len() < 3 {
        return subject.to_vec();
    }
    let area: f32 = clip.iter().zip(clip.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let mut output = subject.to_vec();
    for i in 0..clip.len() {
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let input = std::mem::take(&mut output);
        if input.is_empty() {
            break;
        }
        let inside = |p: (f32, f32)| sign * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) >= 0.0;
        let intersect = |p: (f32, f32), q: (f32, f32)| -> (f32, f32) {
            let r = (q.0 - p.0, q.1 - p.1);
            let s = (b.0 - a.0, b.1 - a.1);
            let denom = r.0 * s.1 - r.1 * s.0;
            if denom.abs() < 1e-6 {
                return q;
            }
            let t = ((a.0 - p.0) * s.1 - (a.1 - p.1) * s.0) / denom;
            (p.0 + t * r.0, p.1 + t * r.1)
        };
        let mut prev = *input.last().unwrap_or(&(0.0, 0.0));
        let mut prev_in = inside(prev);
        for &cur in &input {
            let cur_in = inside(cur);
            if cur_in {
                if !prev_in {
                    output.push(intersect(prev, cur));
                }
                output.push(cur);
            } else if prev_in {
                output.push(intersect(prev, cur));
            }
            prev = cur;
            prev_in = cur_in;
        }
    }
    output
}

/// Layered scalloped sun flower centred on the card edge and clipped to the
/// card. Each layer breathes and turns at its own slow rate when animated.
fn flower_fan(out: &mut Vec<Mark>, cx: f32, edge: f32, max_w: f32, max_h: f32, clip: &[(f32, f32)], anim: Option<f32>) {
    if anim.is_some() {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in clip {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        if x1 > x0 && y1 > y0 {
            reserve_live(out, x0, y0, x1 - x0, y1 - y0);
        }
    }
    let layers = [(1.0_f32, 0.55_f32, soft(), TAU / 18.0), (0.80, 1.0, soft(), -TAU / 24.0), (0.58, 1.0, panel(), TAU / 15.0)];
    for (scale, alpha, ink, turn) in layers {
        let breathe = 1.0 + if anim.is_some() { 0.015 * osc(anim, 4.0, scale * 2.0) } else { 0.0 };
        let s = scale * breathe;
        let (w, h) = (max_w * s, max_h * s);
        let angle = anim.map_or(0.0, |t| (t * turn).to_degrees());
        let center = (w / 2.0, h);
        let pts: Vec<(f32, f32)> = Shape::Cookie { lobes: 12, depth: 0.10 }
            .outline(w, h * 2.0)
            .into_iter()
            .map(|p| {
                let r = mandara_core::shape::rotate(p, center, angle);
                (cx - w / 2.0 + r.0, edge - h + r.1)
            })
            .collect();
        let clipped = clip_polygon(&pts, clip);
        if clipped.len() >= 3 {
            out.push(live_if(Mark::new(MarkKind::Poly { pts: clipped }, ink).flat().dim(alpha), anim));
        }
    }
}

/// Layered scalloped sun flower rising from the foot of a sun card.
fn sun_fan(out: &mut Vec<Mark>, cx: f32, base: f32, max_w: f32, max_h: f32, clip: &[(f32, f32)], anim: Option<f32>) {
    flower_fan(out, cx, base, max_w, max_h, clip, anim);
}

/// Layered scalloped sun flower hanging from the top of a sun card.
fn fan_down(out: &mut Vec<Mark>, cx: f32, top: f32, max_w: f32, max_h: f32, clip: &[(f32, f32)], anim: Option<f32>) {
    flower_fan(out, cx, top, max_w, max_h, clip, anim);
}

fn material_weather_bar(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(420.0), px(110.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(55.0), tint());
    let fx = mx(px(14.0), px(72.0), w, s.rtl);
    shaped_a(&mut out, fx, px(19.0), px(72.0), px(72.0), Shape::Cookie { lobes: 8, depth: 0.09 }, soft(), 1.0);
    weather_art(&mut out, s.icon, fx + px(13.0), px(32.0), px(46.0), 1.0, s.motion);
    let tx = if s.rtl { px(96.0) } else { px(104.0) };
    label(&mut out, m, &s.temp_full, style(role, px(32.0), face::BOLD), tx, px(24.0), px(150.0), deep(), 0.0, s.rtl);
    let pin_x = if s.rtl { px(96.0) + px(126.0) - px(14.0) } else { px(104.0) };
    icon_a(&mut out, "map-pin", pin_x, px(70.0), px(14.0), deep(), ALPHA_MUTED);
    let place_x = if s.rtl { px(96.0) } else { px(104.0) + px(18.0) };
    label_a(&mut out, m, &s.place, style(role, px(12.0), face::MEDIUM), place_x, px(68.0), px(150.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    let cond_x = if s.rtl { px(16.0) } else { px(274.0) };
    label(&mut out, m, &s.condition, style(role, px(14.0), face::SEMIBOLD), cond_x, px(42.0), px(130.0), deep(), if s.rtl { 0.0 } else { 1.0 }, s.rtl);
    out
}

fn material_sunrise_sunset(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(210.0), px(230.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    rect(&mut out, px(10.0), px(114.0), w - px(20.0), px(106.0), px(22.0), soft());
    if s.detailed {
        label(&mut out, m, &s.label_sunrise, style(role, px(12.0), face::MEDIUM), px(20.0), px(22.0), px(132.0), deep(), 0.0, s.rtl);
    }
    label(&mut out, m, &s.sunrise, style(role, px(24.0), face::BOLD), px(20.0), px(40.0), px(132.0), deep(), 0.0, s.rtl);
    let clip = Shape::Rect { radius: px(28.0) }.outline(w, h);
    fan_down(&mut out, w - px(52.0), 0.0, px(96.0), px(62.0), &clip, s.motion);
    if s.detailed {
        label(&mut out, m, &s.label_sunset, style(role, px(12.0), face::MEDIUM), px(20.0), px(134.0), px(132.0), deep(), 0.0, s.rtl);
    }
    label(&mut out, m, &s.sunset, style(role, px(24.0), face::BOLD), px(20.0), px(152.0), px(132.0), deep(), 0.0, s.rtl);
    sun_fan(&mut out, w - px(52.0), px(208.0), px(96.0), px(62.0), &clip, s.motion);
    out
}

fn material_forecast4(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let rows = days.clamp(1, 4) as usize;
    let (w, h) = (px(440.0), px(200.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    let left_x = mx(px(14.0), px(136.0), w, s.rtl);
    rect_a(&mut out, left_x, px(14.0), px(136.0), px(172.0), px(22.0), soft(), 0.45);
    weather_art(&mut out, s.icon, left_x + px(45.0), px(26.0), px(46.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(36.0), face::BOLD), left_x, px(84.0), px(136.0), deep(), 0.5, s.rtl);
    label(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), left_x, px(128.0), px(136.0), deep(), 0.5, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(10.0), face::REGULAR), left_x, px(150.0), px(136.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
    let rows_x = if s.rtl { px(14.0) } else { px(166.0) };
    let rows_w = px(258.0);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in 0..rows {
        let d = day_of(s, i);
        lo = lo.min(d.min_c);
        hi = hi.max(d.max_c);
    }
    let span = (hi - lo).max(1.0);
    let at = |x: f32, w: f32| if s.rtl { rows_x + rows_w - px(x) - px(w) } else { rows_x + px(x) };
    for i in 0..rows {
        let d = day_of(s, i);
        let y = px(20.0) + i as f32 * px(42.0);
        label(&mut out, m, &d.day, style(role, px(12.0), face::SEMIBOLD), at(0.0, 50.0), y + px(4.0), px(50.0), deep(), 0.0, s.rtl);
        weather_art(&mut out, d.icon, at(56.0, 22.0), y, px(22.0), 1.0, None);
        label_a(&mut out, m, &d.min, style(role, px(11.0), face::MEDIUM), at(82.0, 32.0), y + px(5.0), px(32.0), deep(), 1.0, s.rtl, 0.7);
        let track_x = at(120.0, 100.0);
        let track_w = px(100.0);
        rect_a(&mut out, track_x, y + px(12.0), track_w, px(5.0), px(2.5), soft(), 0.55);
        let a = (d.min_c - lo) / span;
        let b = (d.max_c - lo) / span;
        let bx = if s.rtl { track_x + track_w - b * track_w } else { track_x + a * track_w };
        let fill_w = ((b - a).max(0.06)) * track_w;
        rect(&mut out, bx, y + px(12.0), fill_w, px(5.0), px(2.5), panel());
        if !s.rtl { rect(&mut out, bx + fill_w * 0.42, y + px(12.0), fill_w * 0.58, px(5.0), px(2.5), InkRole::Sun); } else { rect(&mut out, bx, y + px(12.0), fill_w * 0.58, px(5.0), px(2.5), InkRole::Sun); }
        label(&mut out, m, &d.max, style(role, px(11.0), face::SEMIBOLD), at(230.0, 28.0), y + px(5.0), px(28.0), deep(), 1.0, s.rtl);
        if i + 1 < 4 {
            line_a(&mut out, (at(0.0, 258.0), y + px(35.0)), (at(0.0, 258.0) + px(258.0), y + px(35.0)), px(0.75), deep(), 0.08);
        }
    }
    out
}

fn clover_metric(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, kind: MetricKind) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(230.0), px(230.0));
    let mut out = Vec::new();
    shaped_a(&mut out, px(6.0), px(6.0), w - px(12.0), h - px(12.0), Shape::Cookie { lobes: 8, depth: 0.13 }, mist(), 1.0);
    let (value, category, fraction, short) = match kind {
        MetricKind::Air => {
            let good = s.aqi.parse::<f32>().map(|v| (1.0 - v / 100.0).clamp(0.08, 1.0)).unwrap_or(0.5);
            (&s.aqi, &s.aqi_label, good, &s.label_aqi)
        }
        MetricKind::Uv => (&s.uv, &s.uv_label, s.uv_fraction, &s.label_uv),
    };
    let (cx, cy) = (w / 2.0, h / 2.0);
    let r = px(74.0);
    arc_a(&mut out, cx, cy, r, px(9.0), 0.0, TAU, panel(), 0.22);
    arc_a(&mut out, cx, cy, r, px(9.0), -PI / 2.0, TAU * fraction.clamp(0.04, 1.0), panel(), 1.0);
    if let Some(t) = s.motion {
        let end = -PI / 2.0 + TAU * fraction.clamp(0.04, 1.0);
        let pulse = 1.0 + 0.20 * (t * TAU / 2.0).sin();
        out.push(Mark::new(MarkKind::Disc { c: (cx + r * end.cos(), cy + r * end.sin()), r: px(4.5) * pulse }, panel()).flat().dim(0.9).live());
        reserve_live(&mut out, cx - r - px(10.0), cy - r - px(10.0), (r + px(10.0)) * 2.0, (r + px(10.0)) * 2.0);
    }
    if s.detailed {
        label_a(&mut out, m, short, style(role, px(10.0), face::MEDIUM), cx - px(66.0), cy - px(48.0), px(132.0), deep(), 0.5, s.rtl, 0.65);
    }
    label(&mut out, m, value, style(role, px(34.0), face::BOLD), cx - px(66.0), cy - px(30.0), px(132.0), deep(), 0.5, s.rtl);
    if s.detailed {
        label_a(&mut out, m, category, style(role, px(11.0), face::SEMIBOLD), cx - px(66.0), cy + px(22.0), px(132.0), deep(), 0.5, s.rtl, 0.75);
    }
    out
}

fn tri_cell_ribbon(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(430.0), px(120.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(60.0), tint());
    let circle_x = mx(px(14.0), px(92.0), w, s.rtl);
    rect_a(&mut out, circle_x, px(14.0), px(92.0), px(92.0), px(46.0), soft(), 0.45);
    weather_art(&mut out, s.icon, circle_x + px(18.0), px(32.0), px(56.0), 1.0, s.motion);
    let mid_x = if s.rtl { px(110.0) } else { px(116.0) };
    label(&mut out, m, &s.temp, style(role, px(38.0), face::BOLD), mid_x, px(16.0), px(128.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.condition, style(role, px(14.0), face::SEMIBOLD), mid_x, px(64.0), px(140.0), deep(), 0.0, s.rtl);
    if !s.high.is_empty() && !s.low.is_empty() {
        let hl = format!("H {} L {}", s.high, s.low);
        label_a(&mut out, m, &hl, style(role, px(10.0), face::MEDIUM), mid_x, px(88.0), px(140.0), deep(), 0.0, s.rtl, 0.72);
    }
    let right_x = mx(px(286.0), px(132.0), w, s.rtl);
    rect(&mut out, right_x, px(15.0), px(132.0), px(90.0), px(28.0), cloud());
    for j in 0..2 {
        let hr = hour_of(s, 2 + j * 2);
        let col_x = right_x + j as f32 * px(66.0);
        label_a(&mut out, m, &hr.label, style(role, px(9.0), face::MEDIUM), col_x, px(24.0), px(66.0), deep(), 0.5, s.rtl, 0.65);
        weather_art(&mut out, hr.icon, col_x + px(21.0), px(44.0), px(24.0), 1.0, None);
        label(&mut out, m, &hr.temp, style(role, px(11.0), face::SEMIBOLD), col_x, px(76.0), px(66.0), deep(), 0.5, s.rtl);
    }
    out
}

fn quatrefoil_night(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(230.0), px(230.0));
    let mut out = Vec::new();
    shaped_a(&mut out, px(8.0), px(8.0), w - px(16.0), h - px(16.0), Shape::Cookie { lobes: 4, depth: 0.15 }, soft(), 1.0);
    label(&mut out, m, &s.temp, style(role, px(36.0), face::BOLD), px(36.0), px(74.0), px(120.0), deep(), 0.0, s.rtl);
    let mx = if s.rtl { px(38.0) } else { px(156.0) };
    moon_crescent(&mut out, mx + px(20.0), px(94.0), px(20.0), panel(), soft(), 1.0, s.motion);
    let twinkle = 1.0 + if s.motion.is_some() { 0.35 * osc(s.motion, 1.6, 0.0) } else { 0.0 };
    out.push(live_if(Mark::new(MarkKind::Disc { c: (mx + px(34.0), px(80.0)), r: px(3.0) * twinkle }, InkRole::Sun).flat(), s.motion));
    label(&mut out, m, &s.condition, style(role, px(14.0), face::SEMIBOLD), px(26.0), px(138.0), w - px(52.0), deep(), 0.5, s.rtl);
    let foot = [s.place.as_str(), s.rain_chance.as_str()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
    if !foot.is_empty() {
        label_a(&mut out, m, &foot, style(role, px(9.0), face::MEDIUM), px(26.0), px(162.0), w - px(52.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
    }
    out
}

fn conditions_bento(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let mut tiles: Vec<(&'static str, &str, &str)> = Vec::new();
    if !s.rain_chance.is_empty() {
        tiles.push(("droplet", s.rain_chance.as_str(), s.label_rain.as_str()));
    }
    if s.detailed {
        tiles.push(("wind", s.wind_number.as_str(), s.wind_unit.as_str()));
    }
    let n = tiles.len();
    let (w, h) = (px(210.0), px(if n == 0 { 112.0 } else { 220.0 }));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    label(&mut out, m, &s.temp, style(role, px(34.0), face::BOLD), px(18.0), px(16.0), px(130.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.place, style(role, px(13.0), face::SEMIBOLD), px(18.0), px(60.0), px(128.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(11.0), face::REGULAR), px(18.0), px(80.0), px(132.0), deep(), 0.0, s.rtl, 0.75);
    let ix = mx(px(134.0), px(58.0), w, s.rtl);
    weather_art(&mut out, s.icon, ix, px(16.0), px(54.0), 1.0, s.motion);
    if n > 0 {
        let gap = px(10.0);
        let tile_w = (w - px(36.0) - gap * (n as f32 - 1.0)) / n as f32;
        for (j, (icon_name, value, sub)) in tiles.iter().enumerate() {
            let col = if s.rtl { n - 1 - j } else { j };
            let x = px(18.0) + col as f32 * (tile_w + gap);
            let y = px(116.0);
            rect(&mut out, x, y, tile_w, px(90.0), px(18.0), cloud());
            icon_a(&mut out, icon_name, x + px(12.0), y + px(10.0), px(18.0), panel(), 1.0);
            label(&mut out, m, value, style(role, px(19.0), face::BOLD), x + px(12.0), y + px(34.0), tile_w - px(24.0), deep(), 0.0, s.rtl);
            label_a(&mut out, m, sub, style(role, px(10.0), face::MEDIUM), x + px(12.0), y + px(64.0), tile_w - px(24.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
        }
    }
    out
}

fn four_hour_strip(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(if s.detailed { 430.0 } else { 104.0 }), px(110.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(55.0), tint());
    let cx = mx(px(12.0), px(80.0), w, s.rtl);
    rect(&mut out, cx, px(15.0), px(80.0), px(80.0), px(40.0), panel());
    weather_art(&mut out, s.icon, cx + px(26.0), px(24.0), px(28.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(18.0), face::BOLD), cx, px(56.0), px(80.0), on_panel(), 0.5, s.rtl);
    if !s.detailed {
        return out;
    }
    let strip_x = if s.rtl { px(12.0) } else { px(104.0) };
    let strip_w = px(312.0);
    rect(&mut out, strip_x, px(12.0), strip_w, px(86.0), px(43.0), cloud());
    let col_w = strip_w / 4.0;
    for j in 0..4 {
        let hr = hour_of(s, 2 + j);
        let col = if s.rtl { 3 - j } else { j };
        let x = strip_x + col as f32 * col_w;
        label_a(&mut out, m, &hr.label, style(role, px(9.0), face::MEDIUM), x, px(22.0), col_w, deep(), 0.5, s.rtl, 0.65);
        weather_art(&mut out, hr.icon, x + (col_w - px(24.0)) / 2.0, px(38.0), px(24.0), 1.0, None);
        label(&mut out, m, &hr.temp, style(role, px(11.0), face::SEMIBOLD), x, px(72.0), col_w, deep(), 0.5, s.rtl);
    }
    out
}

fn tri_hour_square(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(210.0), px(if s.detailed { 230.0 } else { 124.0 }));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    rect(&mut out, px(14.0), px(14.0), w - px(28.0), px(96.0), px(22.0), cloud());
    label(&mut out, m, &s.temp, style(role, px(34.0), face::BOLD), px(28.0), px(24.0), px(100.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(11.0), face::MEDIUM), px(28.0), px(60.0), px(110.0), deep(), 0.0, s.rtl, 0.8);
    let ix = mx(px(140.0), px(42.0), w, s.rtl);
    weather_art(&mut out, s.icon, ix, px(34.0), px(42.0), 1.0, s.motion);
    if !s.detailed {
        return out;
    }
    let col_w = (w - px(28.0) - px(16.0)) / 3.0;
    for j in 0..3 {
        let hr = hour_of(s, 2 + j);
        let col = if s.rtl { 2 - j } else { j };
        let x = px(14.0) + col as f32 * (col_w + px(8.0));
        let y = px(120.0);
        rect(&mut out, x, y, col_w, px(96.0), px(18.0), cloud());
        label_a(&mut out, m, &hr.label, style(role, px(9.0), face::MEDIUM), x, y + px(10.0), col_w, deep(), 0.5, s.rtl, 0.65);
        weather_art(&mut out, hr.icon, x + (col_w - px(22.0)) / 2.0, y + px(24.0), px(22.0), 1.0, None);
        label(&mut out, m, &hr.temp, style(role, px(11.0), face::SEMIBOLD), x, y + px(58.0), col_w, deep(), 0.5, s.rtl);
    }
    out
}

fn moonphase_card(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(210.0), px(210.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    moon_crescent(&mut out, w / 2.0, px(78.0), px(48.0), panel(), tint(), 1.0, s.motion);
    label(&mut out, m, &s.moon_label, style(role, px(15.0), face::SEMIBOLD), px(12.0), px(142.0), w - px(24.0), deep(), 0.5, s.rtl);
    if s.detailed {
        rect_a(&mut out, px(32.0), px(170.0), w - px(64.0), px(28.0), px(14.0), soft(), 0.6);
        label_a(&mut out, m, &s.moon_next, style(role, px(10.0), face::MEDIUM), px(32.0), px(178.0), w - px(64.0), deep(), 0.5, s.rtl, 0.85);
    }
    out
}

fn weather_card3(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(440.0), px(220.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(28.0), tint());
    let left_x = mx(px(14.0), px(194.0), w, s.rtl);
    rect(&mut out, left_x, px(14.0), px(194.0), px(192.0), px(24.0), panel());
    label(&mut out, m, &s.place, style(role, px(13.0), face::SEMIBOLD), left_x + px(16.0), px(28.0), px(140.0), on_panel(), 0.0, s.rtl);
    weather_art(&mut out, s.icon, left_x + px(134.0), px(28.0), px(48.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(54.0), face::BOLD), left_x + px(16.0), px(54.0), px(150.0), on_panel(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(12.0), face::REGULAR), left_x + px(16.0), px(134.0), px(162.0), on_panel(), 0.0, s.rtl, 0.85);
    if !s.updated.is_empty() {
        label_a(&mut out, m, &s.updated, style(role, px(9.0), face::MEDIUM), left_x + px(16.0), px(158.0), px(162.0), on_panel(), 0.0, s.rtl, ALPHA_MUTED);
    }
    let grid_x = if s.rtl { px(14.0) } else { px(222.0) };
    let grid_w = px(204.0);
    let mut values: Vec<(&str, &str, bool)> = vec![(s.label_feels.as_str(), s.feels.as_str(), true)];
    if !s.wind.is_empty() {
        values.push((s.label_wind.as_str(), s.wind.as_str(), false));
    }
    if !s.humidity.is_empty() {
        values.push((s.label_humidity.as_str(), s.humidity.as_str(), false));
    }
    if !s.rain.is_empty() {
        values.push((s.label_rain.as_str(), s.rain.as_str(), true));
    }
    let n = values.len();
    let cols = if n > 1 { 2 } else { 1 };
    let rows = n.div_ceil(cols);
    let gap = px(8.0);
    let cell_w = (grid_w - gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = (px(192.0) - gap * (rows as f32 - 1.0)) / rows.max(1) as f32;
    for (i, (title, value, soft_tile)) in values.iter().enumerate() {
        let slot = if s.rtl { cols - 1 - (i % cols) } else { i % cols };
        let x = grid_x + slot as f32 * (cell_w + gap);
        let y = px(14.0) + (i / cols) as f32 * (cell_h + gap);
        if *soft_tile {
            rect_a(&mut out, x, y, cell_w, cell_h, px(20.0), soft(), 0.58);
        } else {
            rect(&mut out, x, y, cell_w, cell_h, px(20.0), cloud());
        }
        label_a(&mut out, m, title, style(role, px(9.0), face::MEDIUM), x + px(10.0), y + px(12.0), cell_w - px(20.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
        label(&mut out, m, value, style(role, px(14.0), face::SEMIBOLD), x + px(10.0), y + px(36.0), cell_w - px(20.0), deep(), 0.0, s.rtl);
    }
    out
}

fn arrow_poly(cx: f32, cy: f32, length: f32, width: f32, degrees: f32, ink: InkRole) -> Mark {
    let a = (degrees - 90.0).to_radians();
    let (sx, sy) = (a.cos(), a.sin());
    let (px, py) = (-sy, sx);
    let tip = (cx + sx * length, cy + sy * length);
    let tail = (cx - sx * length * 0.35, cy - sy * length * 0.35);
    let left = (tail.0 + px * width, tail.1 + py * width);
    let right = (tail.0 - px * width, tail.1 - py * width);
    let notch = (cx + sx * length * 0.15, cy + sy * length * 0.15);
    Mark::new(MarkKind::Poly { pts: vec![tip, left, notch, right] }, ink).flat()
}

fn wind_speed_direction(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(200.0), px(220.0));
    let mut out = Vec::new();
    shaped_a(&mut out, px(10.0), px(10.0), w - px(20.0), h - px(20.0), Shape::Arch, soft(), 1.0);
    let (cx, cy) = (w / 2.0, px(72.0));
    disc_a(&mut out, cx, cy, px(28.0), cloud(), 1.0);
    let degrees = s.wind_degrees + if s.motion.is_some() { osc(s.motion, 3.2, 0.0) * 12.0 } else { 0.0 };
    out.push(live_if(arrow_poly(cx, cy, px(17.0), px(7.0), degrees, panel()), s.motion));
    if s.motion.is_some() {
        reserve_live(&mut out, cx - px(24.0), cy - px(24.0), px(48.0), px(48.0));
    }
    label(&mut out, m, &s.wind_number, style(role, px(28.0), face::BOLD), px(20.0), px(114.0), w - px(40.0), deep(), 0.5, s.rtl);
    label_a(&mut out, m, &s.wind_unit, style(role, px(10.0), face::MEDIUM), px(20.0), px(150.0), w - px(40.0), deep(), 0.5, s.rtl, 0.75);
    if s.detailed {
        let dir = format!("{} {}", s.wind_dir, s.label_wind);
        label_a(&mut out, m, &dir, style(role, px(10.0), face::MEDIUM), px(20.0), px(174.0), w - px(40.0), deep(), 0.5, s.rtl, 0.78);
    }
    out
}

fn material_weather_pill(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(400.0), px(110.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(55.0), tint());
    let fx = mx(px(14.0), px(70.0), w, s.rtl);
    shaped_a(&mut out, fx, px(20.0), px(70.0), px(70.0), Shape::Cookie { lobes: 8, depth: 0.09 }, soft(), 1.0);
    weather_art(&mut out, s.icon, fx + px(12.0), px(32.0), px(46.0), 1.0, s.motion);
    let tx = if s.rtl { px(96.0) } else { px(100.0) };
    label(&mut out, m, &s.temp_full, style(role, px(32.0), face::BOLD), tx, px(28.0), px(146.0), deep(), 0.0, s.rtl);
    let cx = if s.rtl { px(16.0) } else { px(246.0) };
    label(&mut out, m, &s.condition, style(role, px(14.0), face::SEMIBOLD), cx, px(42.0), px(138.0), deep(), if s.rtl { 0.0 } else { 1.0 }, s.rtl);
    out
}

fn weather_bento(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(500.0), px(270.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    weather_art(&mut out, s.icon, px(24.0), px(24.0), px(54.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(44.0), face::BOLD), px(88.0), px(18.0), px(170.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(15.0), face::MEDIUM), px(88.0), px(76.0), px(200.0), deep(), 0.0, s.rtl, 0.8);
    label(&mut out, m, &s.place, style(role, px(12.0), face::MEDIUM), px(300.0), px(26.0), px(176.0), deep(), 1.0, s.rtl);
    if !s.high.is_empty() && !s.low.is_empty() {
        let hl = format!("H {}  L {}", s.high, s.low);
        label_a(&mut out, m, &hl, style(role, px(11.0), face::MEDIUM), px(300.0), px(50.0), px(176.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
    }
    let mut values: Vec<(&str, &str)> = vec![(s.label_feels.as_str(), s.feels.as_str())];
    if !s.humidity.is_empty() {
        values.push((s.label_humidity.as_str(), s.humidity.as_str()));
    }
    if !s.wind.is_empty() {
        values.push((s.label_wind.as_str(), s.wind.as_str()));
    }
    let n = values.len();
    let gap = px(12.0);
    let tile_w = (w - px(48.0) - gap * (n as f32 - 1.0)) / n as f32;
    for (i, (title, value)) in values.iter().enumerate() {
        let col = if s.rtl { n - 1 - i } else { i };
        let x = px(24.0) + col as f32 * (tile_w + gap);
        let y = px(140.0);
        rect(&mut out, x, y, tile_w, px(108.0), px(24.0), soft());
        label_a(&mut out, m, title, style(role, px(9.0), face::MEDIUM), x + px(14.0), y + px(16.0), tile_w - px(28.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
        label(&mut out, m, value, style(role, px(18.0), face::SEMIBOLD), x + px(14.0), y + px(46.0), tile_w - px(28.0), deep(), 0.0, s.rtl);
    }
    out
}

fn hourly_curve(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(500.0), px(260.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    weather_art(&mut out, s.icon, px(24.0), px(20.0), px(50.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(42.0), face::BOLD), px(86.0), px(14.0), px(140.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.place, style(role, px(13.0), face::SEMIBOLD), px(290.0), px(24.0), px(186.0), deep(), 1.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(11.0), face::MEDIUM), px(290.0), px(48.0), px(186.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
    let hours: Vec<HourlyStrings> = (0..8).map(|i| hour_of(s, i)).collect();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for hr in &hours {
        lo = lo.min(hr.temp_c);
        hi = hi.max(hr.temp_c);
    }
    let span = (hi - lo).max(1.0);
    let area_x = px(36.0);
    let area_w = w - px(72.0);
    let top = px(106.0);
    let chart_h = px(94.0);
    let n = hours.len().max(2);
    let points: Vec<(f32, f32)> = hours.iter().enumerate().map(|(i, hr)| {
        let x = area_x + area_w * i as f32 / (n - 1) as f32;
        let y = top + chart_h * (1.0 - (hr.temp_c - lo) / span);
        (x, y)
    }).collect();
    let mut smooth = Vec::new();
    for i in 0..points.len().saturating_sub(1) {
        let p0 = points[i.saturating_sub(1)];
        let (p1, p2) = (points[i], points[i + 1]);
        let p3 = points[(i + 2).min(points.len() - 1)];
        for step in 0..8 {
            let t = step as f32 / 8.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            smooth.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    if let Some(last) = points.last() {
        smooth.push(*last);
    }
    if !smooth.is_empty() {
        out.push(Mark::new(MarkKind::Polyline { pts: smooth, width: px(3.0) }, panel()).flat().dim(0.9));
    }
    for (i, (hr, (x, y))) in hours.iter().zip(points.iter()).enumerate() {
        disc_a(&mut out, *x, *y, px(4.0), panel(), 1.0);
        let icon_x = (x - px(12.0)).clamp(0.0, w - px(24.0));
        weather_art(&mut out, hr.icon, icon_x, top - px(34.0), px(24.0), 1.0, None);
        label(&mut out, m, &hr.temp, style(role, px(10.0), face::SEMIBOLD), (x - px(24.0)).clamp(0.0, w - px(48.0)), y - px(22.0), px(48.0), deep(), 0.5, s.rtl);
        label_a(&mut out, m, &hr.label, style(role, px(9.0), face::MEDIUM), (x - px(24.0)).clamp(0.0, w - px(48.0)), top + chart_h + px(12.0), px(48.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
        if i == 7 {
            break;
        }
    }
    out
}

fn range_rows(s: &WeatherStrings, count: usize) -> (f32, f32) {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for i in 0..count {
        let d = day_of(s, i);
        lo = lo.min(d.min_c);
        hi = hi.max(d.max_c);
    }
    (lo, hi.max(lo + 1.0))
}

fn daily_range_strip(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let count = days.clamp(1, 5) as usize;
    let (w, h) = (px(460.0), px(40.0 + count as f32 * 44.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (lo, hi) = range_rows(s, count);
    let span = (hi - lo).max(1.0);
    for i in 0..count {
        let d = day_of(s, i);
        let y = px(20.0) + i as f32 * px(44.0);
        let day_x = mx(px(24.0), px(64.0), w, s.rtl);
        label(&mut out, m, &d.weekday, style(role, px(12.0), face::SEMIBOLD), day_x, y + px(6.0), px(64.0), deep(), 0.0, s.rtl);
        let ix = if s.rtl { day_x - px(36.0) } else { day_x + px(70.0) };
        weather_art(&mut out, d.icon, ix, y + px(2.0), px(24.0), 1.0, if i == 0 { s.motion } else { None });
        let min_x = mx(px(118.0), px(40.0), w, s.rtl);
        label_a(&mut out, m, &d.min, style(role, px(12.0), face::MEDIUM), min_x, y + px(6.0), px(40.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
        let track_x = mx(px(174.0), px(150.0), w, s.rtl);
        rect_a(&mut out, track_x, y + px(14.0), px(150.0), px(6.0), px(3.0), deep(), 0.12);
        let a = (d.min_c - lo) / span;
        let b = (d.max_c - lo) / span;
        let bx = if s.rtl { track_x + px(150.0) - b * px(150.0) } else { track_x + a * px(150.0) };
        rect(&mut out, bx, y + px(14.0), ((b - a).max(0.06)) * px(150.0), px(6.0), px(3.0), panel());
        let max_x = mx(px(356.0), px(50.0), w, s.rtl);
        label(&mut out, m, &d.max, style(role, px(12.0), face::SEMIBOLD), max_x, y + px(6.0), px(50.0), deep(), if s.rtl { 0.0 } else { 1.0 }, s.rtl);
    }
    out
}

fn weather_forecast7(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let count = days.clamp(1, 7) as usize;
    let (w, h) = (px(360.0), px(24.0 + count as f32 * 34.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(26.0), tint());
    for i in 0..count {
        let d = day_of(s, i);
        let y = px(8.0) + i as f32 * px(34.0);
        rect(&mut out, px(10.0), y, px(340.0), px(29.0), px(14.0), cloud());
        label(&mut out, m, &d.weekday, style(role, px(10.0), face::SEMIBOLD), px(24.0), y + px(7.0), px(54.0), deep(), 0.0, s.rtl);
        weather_art(&mut out, d.icon, px(92.0), y + px(4.0), px(20.0), 1.0, if i == 0 { s.motion } else { None });
        label_a(&mut out, m, &d.min, style(role, px(10.0), face::MEDIUM), px(220.0), y + px(8.0), px(38.0), deep(), 1.0, s.rtl, 0.7);
        label(&mut out, m, &d.max, style(role, px(10.0), face::SEMIBOLD), px(286.0), y + px(8.0), px(52.0), deep(), 1.0, s.rtl);
    }
    out
}

fn weather_summary(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(360.0), px(170.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(30.0), tint());
    weather_art(&mut out, s.icon, px(18.0), px(18.0), px(52.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(38.0), face::BOLD), px(82.0), px(14.0), px(130.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.condition, style(role, px(14.0), face::SEMIBOLD), px(82.0), px(60.0), px(180.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(220.0), px(26.0), px(122.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
    if !s.high.is_empty() && !s.low.is_empty() {
        let hl = format!("H {}  L {}", s.high, s.low);
        label_a(&mut out, m, &hl, style(role, px(11.0), face::MEDIUM), px(220.0), px(50.0), px(122.0), deep(), 1.0, s.rtl, 0.7);
    }
    let mut values: Vec<(&str, &str)> = vec![(s.label_feels.as_str(), s.feels.as_str())];
    if !s.humidity.is_empty() {
        values.push((s.label_humidity.as_str(), s.humidity.as_str()));
    }
    if !s.wind.is_empty() {
        values.push((s.label_wind.as_str(), s.wind.as_str()));
    }
    let n = values.len();
    let gap = px(8.0);
    let tile_w = (w - px(36.0) - gap * (n as f32 - 1.0)) / n as f32;
    for (i, (title, value)) in values.iter().enumerate() {
        let col = if s.rtl { n - 1 - i } else { i };
        let x = px(18.0) + col as f32 * (tile_w + gap);
        let y = px(100.0);
        rect(&mut out, x, y, tile_w, px(56.0), px(16.0), cloud());
        label_a(&mut out, m, title, style(role, px(9.0), face::MEDIUM), x + px(10.0), y + px(8.0), tile_w - px(20.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
        label(&mut out, m, value, style(role, px(12.0), face::SEMIBOLD), x + px(10.0), y + px(28.0), tile_w - px(20.0), deep(), 0.0, s.rtl);
    }
    out
}

fn feels_like_tile(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(250.0), px(250.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), soft());
    animated_icon(&mut out, "thermometer", px(22.0), px(22.0), px(36.0), panel(), 1.0, s.motion);
    label_a(&mut out, m, &s.label_feels, style(role, px(14.0), face::MEDIUM), px(22.0), px(70.0), w - px(44.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    label(&mut out, m, &s.feels, style(role, px(48.0), face::BOLD), px(22.0), px(96.0), w - px(44.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(13.0), face::MEDIUM), px(22.0), px(166.0), w - px(44.0), deep(), 0.0, s.rtl, 0.8);
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(22.0), px(192.0), w - px(44.0), deep(), 0.0, s.rtl, 0.65);
    out
}

fn wind_compass(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(260.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (cx, cy) = (w / 2.0, px(104.0));
    let r = px(72.0);
    arc_a(&mut out, cx, cy, r, px(2.0), 0.0, TAU, deep(), 0.16);
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let inner = r - px(if i % 2 == 0 { 9.0 } else { 5.0 });
        line_a(&mut out, (cx + inner * a.cos(), cy + inner * a.sin()), (cx + r * a.cos(), cy + r * a.sin()), px(1.5), deep(), if i % 2 == 0 { 0.45 } else { 0.22 });
    }
    disc_a(&mut out, cx, cy, px(46.0), soft(), 1.0);
    let degrees = s.wind_degrees + if s.motion.is_some() { osc(s.motion, 3.2, 0.0) * 10.0 } else { 0.0 };
    out.push(live_if(arrow_poly(cx, cy, px(32.0), px(11.0), degrees, panel()), s.motion));
    if s.motion.is_some() {
        reserve_live(&mut out, cx - px(40.0), cy - px(40.0), px(80.0), px(80.0));
    }
    label(&mut out, m, &s.wind_number, style(role, px(30.0), face::BOLD), px(30.0), px(194.0), w - px(60.0), deep(), 0.5, s.rtl);
    if s.detailed {
        let foot = format!("{} · {} {}", s.wind_dir, s.label_wind, s.wind_unit);
        label_a(&mut out, m, &foot, style(role, px(12.0), face::MEDIUM), px(24.0), px(232.0), w - px(48.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
    }
    out
}

fn rain_forecast(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(280.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    animated_icon(&mut out, "droplet", px(24.0), px(24.0), px(40.0), panel(), 1.0, s.motion);
    label(&mut out, m, &s.rain_chance, style(role, px(54.0), face::BOLD), px(24.0), px(76.0), w - px(48.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.label_rain, style(role, px(16.0), face::MEDIUM), px(24.0), px(146.0), w - px(48.0), deep(), 0.0, s.rtl, 0.8);
    label_a(&mut out, m, &s.rain, style(role, px(13.0), face::MEDIUM), px(24.0), px(172.0), w - px(48.0), deep(), 0.0, s.rtl, 0.65);
    let track_x = px(24.0);
    let track_w = w - px(48.0);
    let fill_w = (track_w * s.rain_chance_fraction.clamp(0.0, 1.0)).max(px(10.0));
    rect_a(&mut out, track_x, px(214.0), track_w, px(10.0), px(5.0), deep(), 0.12);
    rect(&mut out, track_x, px(214.0), fill_w, px(10.0), px(5.0), panel());
    if let Some(t) = s.motion {
        let pulse = 1.0 + 0.20 * (t * TAU / 2.0).sin();
        out.push(Mark::new(MarkKind::Disc { c: (track_x + fill_w, px(219.0)), r: px(4.5) * pulse }, panel()).flat().dim(0.9).live());
        reserve_live(&mut out, track_x, px(210.0), track_w, px(18.0));
    }
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(24.0), px(240.0), w - px(48.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    out
}

fn pressure_card(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(260.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (cx, cy) = (w / 2.0, px(128.0));
    let r = px(76.0);
    let start = PI * 0.8;
    let sweep = PI * 1.4;
    arc_a(&mut out, cx, cy, r, px(12.0), start, sweep, deep(), 0.12);
    let fraction = ((s.pressure_hpa - 960.0) / 100.0).clamp(0.0, 1.0);
    arc_a(&mut out, cx, cy, r, px(12.0), start, sweep * fraction, panel(), 1.0);
    if s.motion.is_some() {
        let end = start + sweep * fraction;
        let pulse = 1.0 + 0.20 * osc(s.motion, 2.4, 0.0);
        out.push(Mark::new(MarkKind::Disc { c: (cx + r * end.cos(), cy + r * end.sin()), r: px(5.0) * pulse }, panel()).flat().dim(0.9).live());
        reserve_live(&mut out, cx - r - px(10.0), cy - r - px(10.0), (r + px(10.0)) * 2.0, (r + px(10.0)) * 2.0);
    }
    label(&mut out, m, &s.pressure, style(role, px(26.0), face::BOLD), px(24.0), px(108.0), w - px(48.0), deep(), 0.5, s.rtl);
    label_a(&mut out, m, &s.label_pressure, style(role, px(13.0), face::MEDIUM), px(24.0), px(146.0), w - px(48.0), deep(), 0.5, s.rtl, 0.78);
    label_a(&mut out, m, &s.condition, style(role, px(12.0), face::MEDIUM), px(24.0), px(214.0), w - px(48.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(24.0), px(238.0), w - px(48.0), deep(), 0.5, s.rtl, 0.55);
    out
}

fn moonrise_card(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(260.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (cx, cy) = (w / 2.0, px(86.0));
    moon_crescent(&mut out, cx, cy, px(44.0), panel(), tint(), 1.0, s.motion);
    label_a(&mut out, m, &s.label_moon, style(role, px(13.0), face::MEDIUM), px(24.0), px(154.0), w - px(48.0), deep(), 0.5, s.rtl, 0.75);
    label(&mut out, m, &s.moon_label, style(role, px(19.0), face::SEMIBOLD), px(24.0), px(178.0), w - px(48.0), deep(), 0.5, s.rtl);
    if s.detailed {
        label_a(&mut out, m, &s.moon_illum, style(role, px(12.0), face::MEDIUM), px(24.0), px(208.0), w - px(48.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
        label_a(&mut out, m, &s.moon_next, style(role, px(11.0), face::MEDIUM), px(24.0), px(234.0), w - px(48.0), deep(), 0.5, s.rtl, 0.6);
    }
    out
}

fn sun_arc(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, sunset: bool) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(320.0), px(200.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (title, time) = if sunset { (&s.label_sunset, &s.sunset) } else { (&s.label_sunrise, &s.sunrise) };
    label_a(&mut out, m, title, style(role, px(13.0), face::MEDIUM), px(24.0), px(20.0), px(180.0), deep(), 0.0, s.rtl, 0.8);
    label(&mut out, m, time, style(role, px(36.0), face::BOLD), px(24.0), px(42.0), px(180.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(190.0), px(30.0), w - px(214.0), deep(), 1.0, s.rtl, ALPHA_MUTED);
    let cx = w / 2.0;
    let base = h - px(24.0);
    let r = px(72.0);
    arc_a(&mut out, cx, base, r, px(6.0), PI, PI, deep(), 0.15);
    let progress = sun_position(s);
    arc_a(&mut out, cx, base, r, px(6.0), PI, PI * progress.max(0.02), panel(), 1.0);
    let angle = PI + PI * progress;
    let sx = cx + r * angle.cos();
    let sy = base + r * angle.sin();
    let pulse = 1.0 + if s.motion.is_some() { 0.10 * osc(s.motion, 2.4, 0.0) } else { 0.0 };
    out.push(live_if(Mark::new(MarkKind::Disc { c: (sx, sy), r: px(10.0) * pulse }, panel()).flat(), s.motion));
    if s.motion.is_some() {
        reserve_live(&mut out, sx - px(16.0), sy - px(16.0), px(32.0), px(32.0));
    }
    out
}

fn weather_mosaic(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(500.0), px(270.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    weather_art(&mut out, s.icon, px(24.0), px(24.0), px(60.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(52.0), face::BOLD), px(24.0), px(96.0), px(196.0), deep(), 0.0, s.rtl);
    label(&mut out, m, &s.condition, style(role, px(15.0), face::SEMIBOLD), px(24.0), px(168.0), px(196.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.place, style(role, px(12.0), face::MEDIUM), px(24.0), px(194.0), px(196.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    let grid_x = if s.rtl { px(24.0) } else { px(250.0) };
    let grid_w = px(226.0);
    let mut tiles: Vec<(&str, &str)> = Vec::new();
    if !s.humidity.is_empty() {
        tiles.push((s.label_humidity.as_str(), s.humidity.as_str()));
    }
    if !s.wind.is_empty() {
        tiles.push((s.label_wind.as_str(), s.wind.as_str()));
    }
    tiles.push((s.label_uv.as_str(), s.uv.as_str()));
    tiles.push((s.label_sunrise.as_str(), s.sunrise.as_str()));
    let n = tiles.len();
    let cols = if n > 1 { 2 } else { 1 };
    let rows = n.div_ceil(cols);
    let gap = px(12.0);
    let cell_w = (grid_w - gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = (px(234.0) - gap * (rows as f32 - 1.0)) / rows.max(1) as f32;
    for (i, (title, value)) in tiles.iter().enumerate() {
        let slot = if s.rtl { cols - 1 - (i % cols) } else { i % cols };
        let x = grid_x + slot as f32 * (cell_w + gap);
        let y = px(24.0) + (i / cols) as f32 * (cell_h + gap);
        rect(&mut out, x, y, cell_w, cell_h, px(TILE_R), soft());
        label_a(&mut out, m, title, style(role, px(9.0), face::MEDIUM), x + px(12.0), y + px(12.0), cell_w - px(24.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
        label(&mut out, m, value, style(role, px(15.0), face::SEMIBOLD), x + px(12.0), y + px(38.0), cell_w - px(24.0), deep(), 0.0, s.rtl);
    }
    out
}

fn forecast_timeline(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure, days: u32) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(500.0), px(220.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    weather_art(&mut out, s.icon, px(24.0), px(20.0), px(44.0), 1.0, s.motion);
    label(&mut out, m, &s.temp, style(role, px(38.0), face::BOLD), px(78.0), px(14.0), px(130.0), deep(), 0.0, s.rtl);
    label_a(&mut out, m, &s.condition, style(role, px(13.0), face::MEDIUM), px(220.0), px(26.0), px(256.0), deep(), 1.0, s.rtl, 0.8);
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(220.0), px(48.0), px(256.0), deep(), 1.0, s.rtl, 0.6);
    let count = days.clamp(2, 5) as usize;
    let left = px(34.0);
    let right = w - px(34.0);
    let y_line = px(112.0);
    line_a(&mut out, (left, y_line), (right, y_line), px(2.0), deep(), 0.18);
    for i in 0..count {
        let d = day_of(s, i);
        let x = left + (right - left) * i as f32 / (count - 1) as f32;
        disc_a(&mut out, x, y_line, px(5.0), panel(), 1.0);
        weather_art(&mut out, d.icon, x - px(13.0), y_line - px(44.0), px(26.0), 1.0, None);
        label_a(&mut out, m, &d.weekday, style(role, px(10.0), face::MEDIUM), x - px(34.0), y_line + px(18.0), px(68.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
        label(&mut out, m, &d.max, style(role, px(12.0), face::SEMIBOLD), x - px(34.0), y_line + px(42.0), px(68.0), deep(), 0.5, s.rtl);
    }
    out
}

fn air_quality_bars(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(260.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    if s.detailed {
        label_a(&mut out, m, &s.label_air, style(role, px(14.0), face::MEDIUM), px(24.0), px(22.0), w - px(48.0), deep(), 0.0, s.rtl, 0.8);
    }
    label(&mut out, m, &s.aqi, style(role, px(50.0), face::BOLD), px(24.0), px(46.0), w - px(48.0), deep(), 0.0, s.rtl);
    if s.detailed {
        label(&mut out, m, &s.aqi_label, style(role, px(16.0), face::SEMIBOLD), px(24.0), px(108.0), w - px(48.0), deep(), 0.0, s.rtl);
    }
    let track_x = px(24.0);
    let track_w = w - px(48.0);
    let fill_w = (track_w * s.aqi_fraction.clamp(0.0, 1.0)).max(px(12.0));
    rect_a(&mut out, track_x, px(152.0), track_w, px(12.0), px(6.0), deep(), 0.12);
    rect(&mut out, track_x, px(152.0), fill_w, px(12.0), px(6.0), panel());
    if let Some(t) = s.motion {
        let pulse = 1.0 + 0.20 * (t * TAU / 2.0).sin();
        out.push(Mark::new(MarkKind::Disc { c: (track_x + fill_w, px(158.0)), r: px(5.0) * pulse }, panel()).flat().dim(0.9).live());
        reserve_live(&mut out, track_x, px(148.0), track_w, px(20.0));
    }
    for i in 1..4 {
        let x = track_x + track_w * i as f32 / 4.0;
        line_a(&mut out, (x, px(150.0)), (x, px(166.0)), px(1.0), deep(), 0.3);
    }
    label_a(&mut out, m, &s.label_aqi, style(role, px(11.0), face::MEDIUM), px(24.0), px(180.0), w - px(48.0), deep(), 0.0, s.rtl, ALPHA_MUTED);
    label_a(&mut out, m, &s.place, style(role, px(12.0), face::MEDIUM), px(24.0), px(228.0), w - px(48.0), deep(), 0.0, s.rtl, 0.65);
    out
}

fn uv_dial(role: FontRole, s: &WeatherStrings, k: f32, m: &mut dyn Measure) -> Vec<Mark> {
    let px = |v: f32| v * k;
    let (w, h) = (px(260.0), px(280.0));
    let mut out = Vec::new();
    rect(&mut out, 0.0, 0.0, w, h, px(CARD_R), tint());
    let (cx, cy) = (w / 2.0, px(126.0));
    let r = px(78.0);
    arc_a(&mut out, cx, cy, r, px(14.0), 0.0, TAU, deep(), 0.12);
    let fraction = s.uv_fraction.clamp(0.0, 1.0);
    arc_a(&mut out, cx, cy, r, px(14.0), -PI / 2.0, TAU * fraction, panel(), 1.0);
    if s.motion.is_some() {
        let end = -PI / 2.0 + TAU * fraction;
        let pulse = 1.0 + 0.20 * osc(s.motion, 2.4, 0.0);
        out.push(Mark::new(MarkKind::Disc { c: (cx + r * end.cos(), cy + r * end.sin()), r: px(5.5) * pulse }, panel()).flat().dim(0.9).live());
        reserve_live(&mut out, cx - r - px(10.0), cy - r - px(10.0), (r + px(10.0)) * 2.0, (r + px(10.0)) * 2.0);
    }
    label(&mut out, m, &s.uv, style(role, px(48.0), face::BOLD), cx - px(70.0), cy - px(40.0), px(140.0), deep(), 0.5, s.rtl);
    label_a(&mut out, m, &s.label_uv, style(role, px(11.0), face::MEDIUM), cx - px(80.0), cy + px(14.0), px(160.0), deep(), 0.5, s.rtl, 0.7);
    if s.detailed {
        label(&mut out, m, &s.uv_label, style(role, px(16.0), face::SEMIBOLD), px(24.0), px(226.0), w - px(48.0), deep(), 0.5, s.rtl);
    }
    label_a(&mut out, m, &s.place, style(role, px(11.0), face::MEDIUM), px(24.0), px(252.0), w - px(48.0), deep(), 0.5, s.rtl, ALPHA_MUTED);
    out
}
