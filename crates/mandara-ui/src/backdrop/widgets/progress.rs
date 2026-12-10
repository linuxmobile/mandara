//! The percent line shared by the minimal clock face: how much of the
//! hour (or the day, per `ring_progress`) has passed, as `62 %` in the
//! clock's digits.

use super::lingo::Lingo;

const PERCENT_SCALE: f32 = 100.0;

/// `62 %` in the widget's digits.
pub fn percent(f: f32, l: &Lingo) -> String {
    let n = (f * PERCENT_SCALE).floor() as i64;
    let sign = "%";
    l.digits(format!("{n}{sign}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lingo() -> Lingo {
        Lingo::of(&Default::default(), false)
    }

    #[test]
    fn percent_rounds_down_to_a_whole_number() {
        assert_eq!(percent(0.625, &lingo()), "62%");
        assert_eq!(percent(0.0, &lingo()), "0%");
        assert_eq!(percent(1.0, &lingo()), "100%");
    }
}
