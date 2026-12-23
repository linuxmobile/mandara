//! Google Sans Flex helpers shared by the plugins whose type is a setting:
//! the stylistic sets, the OpenType tag parser and the font's own defaults.

/// The stylistic set a plugin may turn on: Google Sans Flex's `ss01`,
/// `ss02` and `ss09`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum StylisticSet {
    #[default]
    Off,
    Ss01,
    Ss02,
    Ss09,
}

impl StylisticSet {
    pub const ALL: [StylisticSet; 4] = [StylisticSet::Off, StylisticSet::Ss01, StylisticSet::Ss02, StylisticSet::Ss09];

    pub fn id(self) -> &'static str {
        match self {
            StylisticSet::Off => "off",
            StylisticSet::Ss01 => "ss01",
            StylisticSet::Ss02 => "ss02",
            StylisticSet::Ss09 => "ss09",
        }
    }

    pub fn from_id(id: &str) -> Self {
        Self::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }

    pub fn feature(self) -> Option<(&'static str, u32)> {
        match self {
            StylisticSet::Off => None,
            StylisticSet::Ss01 => Some(("ss01", 1)),
            StylisticSet::Ss02 => Some(("ss02", 1)),
            StylisticSet::Ss09 => Some(("ss09", 1)),
        }
    }
}

/// The slant the Italic switch asks for (Google Sans Flex's `slnt` limit).
pub const ITALIC_SLANT: f64 = -10.0;
/// Google Sans Flex's own defaults: axes left there are not sent, so most
/// text keeps the shared font instance.
pub const WIDTH_FONT_DEFAULT: f64 = 100.0;
pub const OPTICAL_FONT_DEFAULT: f64 = 18.0;

/// OpenType tags typed in the extended features setting: `frac`, `-dlig`,
/// `ss03=2`, separated by commas or spaces.
pub fn parse_features(text: &str) -> Vec<(String, u32)> {
    text.split([',', ' '])
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let (name, value) = match part.split_once('=') {
                Some((name, value)) => (name.trim(), value.trim().parse().ok()?),
                None => match part.strip_prefix('-') {
                    Some(name) => (name, 0),
                    None => (part, 1),
                },
            };
            let name = name.trim_start_matches('+');
            (name.len() == 4 && name.chars().all(|c| c.is_ascii_alphanumeric())).then(|| (name.to_string(), value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_feature_tags_parse() {
        let expected: Vec<(String, u32)> = vec![("frac".into(), 1), ("sups".into(), 1), ("dlig".into(), 0), ("ss03".into(), 2), ("ordn".into(), 1)];
        assert_eq!(parse_features("frac, sups -dlig ss03=2 no +ordn"), expected);
        assert!(parse_features("").is_empty());
    }
}
