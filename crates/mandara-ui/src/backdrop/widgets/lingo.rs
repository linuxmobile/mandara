//! The language-dependent text of a desktop widget: which calendar its
//! dates are in, and the language of its day and month names and words
//! ([`mandara_config::desktop_widgets::TextOptions`]).
//!
//! A widget with no language of its own follows the interface (and
//! Studio's date language); one with a language writes its names and words
//! in it and reads in its direction. Digits are Western in every language.

use chrono::NaiveDate;
use mandara_config::desktop_widgets::{Calendar, TextOptions};
use mandara_i18n::Lang;

use crate::widgets::clock::localized;

/// A widget's resolved language settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Lingo {
    /// `None`: the interface language (and the date language override).
    pub lang: Option<Lang>,
    pub rtl: bool,
    pub calendar: Calendar,
}

impl Lingo {
    /// `opts` resolved for an interface reading right to left when
    /// `ui_rtl`.
    pub fn of(opts: &TextOptions, ui_rtl: bool) -> Self {
        let lang = Lang::from_code(opts.language.trim()).filter(|_| !opts.language.trim().is_empty());
        let rtl = lang.map_or(ui_rtl, Lang::is_rtl);
        Self { lang, rtl, calendar: opts.calendar }
    }

    /// [`Lingo::of`] for a plugin's widget: the widget's own language, else
    /// the plugin's (`plugin`), else the interface's.
    pub fn of_plugin(opts: &TextOptions, ui_rtl: bool, plugin: Option<Lang>) -> Self {
        match plugin.filter(|_| opts.language.trim().is_empty()) {
            Some(l) => Self::of(&TextOptions { language: l.code().into(), ..opts.clone() }, ui_rtl),
            None => Self::of(opts, ui_rtl),
        }
    }

    /// Whether the widget's language is Arabic.
    pub fn arabic(&self) -> bool {
        self.lang.map_or(mandara_i18n::language() == Lang::Ar, |l| l == Lang::Ar)
    }

    /// `s` with its digits in the widget's numerals (Western).
    pub fn digits(&self, s: impl Into<String>) -> String {
        s.into()
    }

    /// `key` (an English catalog key) in the widget's language.
    pub fn word(&self, key: &str) -> String {
        match self.lang {
            None => mandara_i18n::tr(key),
            Some(Lang::En) => key.to_string(),
            Some(l) => mandara_i18n::tr_in(l, key),
        }
    }

    /// `date` formatted with a strftime `pattern` (a catalog key, so the
    /// order of the parts follows the language), names in the widget's
    /// language.
    pub fn date(&self, date: &NaiveDate, pattern: &str) -> String {
        match self.lang {
            None => localized(date, &mandara_i18n::tr(pattern)),
            Some(l) => date.format_localized(&self.word(pattern), chrono::Locale::try_from(l.posix()).unwrap_or(chrono::Locale::en_US)).to_string(),
        }
    }
}

/// The Gregorian date's `pattern` parts, as the calendar asks; empty for
/// [`Calendar::None`].
pub fn dated(l: &Lingo, date: &NaiveDate, pattern: &str) -> String {
    if l.calendar.gregorian() { l.date(date, pattern) } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandara_config::desktop_widgets::Numerals;

    fn opts(numerals: Numerals, calendar: Calendar, language: &str) -> TextOptions {
        TextOptions { numerals, calendar, language: language.into() }
    }

    #[test]
    fn digits_are_western_in_every_language() {
        for (n, lang) in [(Numerals::Auto, "ar"), (Numerals::Auto, "en"), (Numerals::Western, "ar"), (Numerals::Western, "de")] {
            let l = Lingo::of(&opts(n, Calendar::Gregorian, lang), false);
            assert_eq!(l.digits("12:05"), "12:05", "{n:?} in {lang}");
        }
        let ar = Lingo::of(&opts(Numerals::Auto, Calendar::Gregorian, "ar"), false);
        assert!(ar.rtl);
    }

    #[test]
    fn plugin_languages_stand_in_for_the_widgets() {
        let own = Lingo::of_plugin(&opts(Numerals::Auto, Calendar::Gregorian, ""), false, Some(Lang::Ar));
        assert!(own.rtl && own.arabic() && own.lang == Some(Lang::Ar));
        // The widget's own language wins; no plugin language follows the interface.
        assert_eq!(Lingo::of_plugin(&opts(Numerals::Auto, Calendar::Gregorian, "de"), true, Some(Lang::Ar)).lang, Some(Lang::De));
        assert_eq!(Lingo::of_plugin(&opts(Numerals::Auto, Calendar::Gregorian, ""), true, None).lang, None);
    }

    #[test]
    fn calendars_pick_the_dates() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 1).expect("date");
        let en = |c| Lingo::of(&opts(Numerals::Western, c, "en"), false);
        assert_eq!(dated(&en(Calendar::Gregorian), &d, "%-d %B"), "1 November");
        assert!(dated(&en(Calendar::None), &d, "%-d %B").is_empty());
    }
}
