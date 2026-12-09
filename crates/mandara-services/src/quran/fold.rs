//! Arabic text folded for matching: diacritics (tashkeel, Qur'anic marks,
//! tatweel) dropped and letter variants folded (ى → ي, ة → ه, ؤ → و,
//! ئ → ي). Every alif (written, hamzated, wasla or the Uthmani dagger alif)
//! and lone hamza is dropped, so the Uthmani جَنَّٰتٍ and a typed جنات meet,
//! as do هَٰذَا and هذا.

/// Arabic marks dropped before comparing: tashkeel and Qur'anic
/// annotation marks, the superscript (dagger) alif, tatweel.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0610..=0x061A | 0x064B..=0x065F | 0x06D6..=0x06ED | 0x0640 | 0x08D3..=0x08FF)
}

/// Alifs (written or not) and the lone hamza: spelled differently in the
/// Uthmani text and in what people type, so left out of both.
fn is_alif(c: char) -> bool {
    matches!(c, 'ا' | 'أ' | 'إ' | 'آ' | 'ٱ' | 'ٲ' | 'ٳ' | '\u{0670}' | 'ء')
}

/// One letter folded to its plain form.
fn fold_letter(c: char) -> char {
    match c {
        'ى' | 'ئ' | 'ی' => 'ي',
        'ة' => 'ه',
        'ؤ' => 'و',
        'ک' => 'ك',
        _ => c,
    }
}

/// `text` folded for comparison: Arabic marks dropped and letters folded,
/// everything lower-cased, runs of spaces made one.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for c in text.chars() {
        if is_mark(c) || is_alif(c) || c == '\u{200F}' || c == '\u{200E}' {
            continue;
        }
        if c.is_whitespace() || matches!(c, '،' | '؛' | '"' | '“' | '”' | '«' | '»') {
            if !space {
                out.push(' ');
                space = true;
            }
            continue;
        }
        space = false;
        out.extend(fold_letter(c).to_lowercase());
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn diacritics_and_letter_variants_fold_together() {
        assert_eq!(fold("جَنَّٰتٍ"), fold("جنات"));
        assert_eq!(fold("هَٰذَا"), fold("هذا"));
        assert_eq!(fold("  Al-Baqara   2:25 "), "al-baqara 2:25");
    }
}
