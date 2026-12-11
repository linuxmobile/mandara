//! The moon's phase by arithmetic, from the time alone (no network):
//! the mean synodic month from a reference new moon. Accurate to a few
//! minutes, which is what a clock face needs.

/// Mean length of a lunar month (new moon to new moon), days.
pub const SYNODIC_MONTH_DAYS: f64 = 29.530_588_853;
/// A new moon: 2000-01-06 18:14 UTC, as Unix seconds.
const REFERENCE_NEW_MOON_UNIX: f64 = 947_182_440.0;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// The moon's age as a fraction of its cycle at `unix` seconds: 0 new,
/// ¼ first quarter, ½ full, ¾ last quarter.
pub fn moon_phase(unix: i64) -> f32 {
    let days = (unix as f64 - REFERENCE_NEW_MOON_UNIX) / SECONDS_PER_DAY;
    (days / SYNODIC_MONTH_DAYS).rem_euclid(1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone as _, Utc};

    #[test]
    fn known_moons() {
        // Full moon: 2024-01-25 17:54 UTC; new moon: 2024-02-09 22:59 UTC.
        let full = Utc.with_ymd_and_hms(2024, 1, 25, 17, 54, 0).unwrap().timestamp();
        assert!((moon_phase(full) - 0.5).abs() < 0.02, "{}", moon_phase(full));
        let new = Utc.with_ymd_and_hms(2024, 2, 9, 22, 59, 0).unwrap().timestamp();
        let p = moon_phase(new);
        assert!(!(0.02..=0.98).contains(&p), "{p}");
    }
}
