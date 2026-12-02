//! `cargo xtask timings [--report PATH] [--top N] [--json]`: where a
//! `--timings` build spent its time.
//!
//! Cargo writes an HTML report to `target/cargo-timings/` whose units are one
//! JSON array (`const UNIT_DATA = […]`). This reads it and ranks the units, so
//! a build measurement is a command instead of a one-off script
//! (`docs/performance/build-workflow.md`).
//!
//! Why per-unit and not wall clock: on a laptop the total varies with thermals
//! while `mandara-config` taking 101 s versus 29 s does not. The aggregate
//! across versions matters too — three `syn` builds are one cost.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Result, flag, opt, root};

/// How many units to list when `--top` is not given.
const DEFAULT_TOP: usize = 15;
/// Cargo's report directory inside a target directory.
const TIMINGS_DIR: &str = "cargo-timings";
/// The copy Cargo keeps of the most recent report.
const LATEST_REPORT: &str = "cargo-timing.html";
/// The marker before the units array in the report.
const UNIT_MARKER: &str = "const UNIT_DATA = [";

/// One compilation unit, as the report describes it.
#[derive(Clone, Debug, Deserialize)]
struct Unit {
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    start: f64,
}

/// What one report says: the units, where they came from, and the aggregates.
#[derive(Debug)]
struct Report {
    path: PathBuf,
    units: Vec<Unit>,
}

impl Report {
    fn read(path: &Path) -> Result<Report> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let units = parse_units(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Report { path: path.to_path_buf(), units })
    }

    /// Units that took time; a reused or skipped unit has no duration.
    fn built(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().filter(|u| u.duration > 0.0)
    }

    fn total(&self) -> f64 {
        self.built().map(|u| u.duration).sum()
    }

    /// The measured span of the build: from the first unit's start to the
    /// last unit's end.
    fn span(&self) -> f64 {
        let start = self.built().map(|u| u.start).fold(f64::MAX, f64::min);
        let end = self.built().map(|u| u.start + u.duration).fold(0.0, f64::max);
        if end > start { end - start } else { 0.0 }
    }

    /// Per-crate totals, summed across versions (three `syn` builds are one
    /// line), longest first.
    fn by_name(&self) -> Vec<(String, f64, usize)> {
        let mut sums: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
        for u in self.built() {
            let entry = sums.entry(u.name.as_str()).or_insert((0.0, 0));
            entry.0 += u.duration;
            entry.1 += 1;
        }
        let mut out: Vec<(String, f64, usize)> = sums.into_iter().map(|(n, (d, c))| (n.to_string(), d, c)).collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    fn slowest(&self, top: usize) -> Vec<&Unit> {
        let mut units: Vec<&Unit> = self.built().collect();
        units.sort_by(|a, b| b.duration.total_cmp(&a.duration).then_with(|| a.name.cmp(&b.name)));
        units.truncate(top);
        units
    }
}

/// The units array out of a report's HTML.
fn parse_units(text: &str) -> Result<Vec<Unit>> {
    let at = text.find(UNIT_MARKER).ok_or_else(|| format!("no `{UNIT_MARKER}` in the report (is this a --timings report?)"))?;
    // Start at the `[` and find its matching `]`, ignoring brackets inside
    // strings: report names can contain anything.
    let start = at + UNIT_MARKER.len() - 1;
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut end = None;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end.ok_or_else(|| "the units array is not closed".to_string())?;
    serde_json::from_str(&text[start..=end]).map_err(|e| format!("the units array is not valid JSON: {e}"))
}

/// Newest report in a target directory, falling back to the copy Cargo keeps.
fn newest_report(target: &Path) -> Option<PathBuf> {
    let dir = target.join(TIMINGS_DIR);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in std::fs::read_dir(&dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("html") {
            continue;
        }
        let Ok(time) = entry.metadata().and_then(|m| m.modified()) else { continue };
        if best.as_ref().is_none_or(|(t, _)| time > *t) {
            best = Some((time, path));
        }
    }
    best.map(|(_, p)| p).or_else(|| {
        let latest = target.join(LATEST_REPORT);
        latest.is_file().then_some(latest)
    })
}

pub fn timings(args: &[String]) -> Result<()> {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root().join("target"), PathBuf::from);
    let path = match opt(args, "--report") {
        Some(p) => PathBuf::from(p),
        None => newest_report(&target).ok_or_else(|| format!("no report under {}: run a build with `--timings` first", target.join(TIMINGS_DIR).display()))?,
    };
    let top: usize = match opt(args, "--top") {
        Some(n) => n.parse().map_err(|_| format!("--top wants a number, not {n:?}"))?,
        None => DEFAULT_TOP,
    };
    let report = Report::read(&path)?;
    if flag(args, "--json") {
        print_json(&report, top);
    } else {
        print_table(&report, top);
    }
    Ok(())
}

fn print_table(report: &Report, top: usize) {
    println!("report: {}", report.path.display());
    println!("units built: {}   span: {:.1}s   accumulated unit time: {:.1}s", report.built().count(), report.span(), report.total());
    println!("\nslowest units:");
    for u in report.slowest(top) {
        let version = if u.version.is_empty() { String::new() } else { format!(" v{}", u.version) };
        println!("  {:8.2}s  {}{}", u.duration, u.name, version);
    }
    println!("\nper crate, summed across versions:");
    for (name, total, count) in report.by_name().into_iter().take(top) {
        let times = if count > 1 { format!(" ({count} builds)") } else { String::new() };
        println!("  {total:8.2}s  {name}{times}");
    }
}

fn print_json(report: &Report, top: usize) {
    let units: Vec<serde_json::Value> = report
        .slowest(top)
        .into_iter()
        .map(|u| serde_json::json!({ "name": u.name, "version": u.version, "duration": u.duration }))
        .collect();
    let crates: Vec<serde_json::Value> = report
        .by_name()
        .into_iter()
        .take(top)
        .map(|(name, total, count)| serde_json::json!({ "name": name, "duration": total, "builds": count }))
        .collect();
    let out = serde_json::json!({
        "report": report.path.display().to_string(),
        "units": report.built().count(),
        "span": report.span(),
        "total": report.total(),
        "slowest": units,
        "crates": crates,
    });
    println!("{out}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report fragment with the fields `parse_units` needs, shaped like
    /// Cargo's own (unknown fields are ignored, as they are there).
    const REPORT: &str = r#"<html><script>
const UNIT_DATA = [
 {"i":0,"name":"syn","version":"1.0.109","duration":25.0,"start":1.0,"mode":"todo","target":"","features":[],"sections":[["frontend",{"start":0,"end":1}]]},
 {"i":1,"name":"syn","version":"2.0.119","duration":23.0,"start":0.0},
 {"i":2,"name":"mandara-config","version":"0.41.0","duration":101.0,"start":26.0},
 {"i":3,"name":"reused","version":"1.0.0","start":0.0}
];
const OTHER = 1;
</script></html>"#;

    fn report() -> Report {
        Report { path: PathBuf::from("report.html"), units: parse_units(REPORT).expect("parses") }
    }

    #[test]
    fn units_are_read_from_the_report() {
        let units = parse_units(REPORT).expect("parses");
        assert_eq!(units.len(), 4);
        assert_eq!(units[0].name, "syn");
        assert_eq!(units[2].duration, 101.0);
        // A unit with no duration (reused) is kept but never counted.
        assert_eq!(units[3].duration, 0.0);
    }

    #[test]
    fn a_report_without_units_is_an_error_not_an_empty_result() {
        assert!(parse_units("<html>no report here</html>").is_err());
        assert!(parse_units("const UNIT_DATA = [\n {\"name\": \"a\"}\n").is_err());
    }

    #[test]
    fn brackets_inside_strings_do_not_end_the_array() {
        let text = r#"const UNIT_DATA = [{"name":"a]b","duration":1.0,"start":0.0}];"#;
        let units = parse_units(text).expect("parses");
        assert_eq!(units[0].name, "a]b");
    }

    #[test]
    fn totals_skip_reused_units_and_the_span_covers_the_whole_build() {
        let r = report();
        assert_eq!(r.built().count(), 3);
        assert_eq!(r.total(), 149.0);
        // From the earliest start (0.0) to the latest end (26.0 + 101.0).
        assert_eq!(r.span(), 127.0);
    }

    #[test]
    fn versions_of_one_crate_are_summed_not_repeated() {
        let by_name = report().by_name();
        let syn = by_name.iter().find(|(n, _, _)| n == "syn").expect("syn");
        assert_eq!(syn.1, 48.0);
        assert_eq!(syn.2, 2);
        // Ranking is by summed time, so config (101 s) beats syn (48 s).
        assert_eq!(by_name[0].0, "mandara-config");
        assert_eq!(by_name[1].0, "syn");
    }

    #[test]
    fn the_slowest_list_is_capped_and_ordered() {
        let r = report();
        let slowest = r.slowest(2);
        assert_eq!(slowest.len(), 2);
        assert_eq!(slowest[0].name, "mandara-config");
        assert_eq!(slowest[1].name, "syn");
        assert_eq!(r.slowest(100).len(), 3, "reused units are never listed");
    }
}
