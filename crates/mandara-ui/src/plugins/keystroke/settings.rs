//! The keystroke visualizer's settings, read from
//! `[plugins.settings.keystroke]` and clamped.

use std::sync::Arc;

use gpui::{FontFeatures, FontVariations};
use mandara_config::ShellConfig;

use super::keys::Rules;
use crate::plugins::font_settings::{ITALIC_SLANT, OPTICAL_FONT_DEFAULT, StylisticSet, WIDTH_FONT_DEFAULT, parse_features};
use crate::plugins::placement::Position;

pub const ID: &str = "keystroke";

pub const POSITION_DEFAULT: &str = "bottom-center";
pub const MARGIN_DEFAULT: f64 = 32.0;
pub const MARGIN_RANGE: (f64, f64) = (0.0, 240.0);
pub const OPACITY_DEFAULT: f64 = 0.94;
pub const OPACITY_RANGE: (f64, f64) = (0.1, 1.0);
pub const CORNER_DEFAULT: f64 = 9.0;
pub const CORNER_RANGE: (f64, f64) = (0.0, 40.0);
pub const DISPLAY_DEFAULT: f64 = 2.0;
pub const DISPLAY_RANGE: (f64, f64) = (0.5, 30.0);
pub const KEY_SIZE_DEFAULT: f64 = 30.0;
pub const KEY_SIZE_RANGE: (f64, f64) = (16.0, 72.0);
pub const WEIGHT_DEFAULT: f64 = 500.0;
pub const WEIGHT_RANGE: (f64, f64) = (100.0, 1000.0);
pub const WIDTH_DEFAULT: f64 = 100.0;
pub const WIDTH_RANGE: (f64, f64) = (25.0, 151.0);
pub const OPTICAL_DEFAULT: f64 = 18.0;
pub const OPTICAL_RANGE: (f64, f64) = (1.0, 144.0);
pub const GRADE_DEFAULT: f64 = 0.0;
pub const GRADE_RANGE: (f64, f64) = (-200.0, 200.0);
pub const ROUNDNESS_DEFAULT: f64 = 0.0;
pub const ROUNDNESS_RANGE: (f64, f64) = (0.0, 100.0);
pub const SLANT_DEFAULT: f64 = 0.0;
pub const SLANT_RANGE: (f64, f64) = (-10.0, 0.0);
pub const MAX_KEYS_DEFAULT: i64 = 5;
pub const MAX_KEYS_RANGE: (i64, i64) = (1, 50);
pub const MAX_COMBO_DEFAULT: i64 = 4;
pub const MAX_COMBO_RANGE: (i64, i64) = (2, 12);
pub const MAX_WORD_DEFAULT: i64 = 20;
pub const MAX_WORD_RANGE: (i64, i64) = (1, 50);

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub position: String,
    pub margin: f64,
    pub opacity: f64,
    pub corner_radius: f64,
    pub display_seconds: f64,
    pub key_size: f64,
    pub font_weight: f64,
    pub italic: bool,
    pub width: f64,
    pub optical_size: f64,
    pub grade: f64,
    pub roundness: f64,
    pub slant: f64,
    pub tabular_numbers: bool,
    pub slashed_zero: bool,
    pub stylistic_set: String,
    pub ligatures: bool,
    pub features: String,
    pub max_keys: i64,
    pub max_combo_keys: i64,
    pub max_word_length: i64,
    pub separate_duplicate_keys: bool,
    pub combine_modifier_keys: bool,
    pub unify_words: bool,
}

impl Settings {
    pub fn from_config(cfg: &ShellConfig) -> Self {
        let get = |key: &str, default: f64| cfg.plugins.setting::<f64>(ID, key, default);
        let raw = Self {
            position: cfg.plugins.setting_str(ID, "position").unwrap_or(POSITION_DEFAULT).to_string(),
            margin: get("margin", MARGIN_DEFAULT),
            opacity: get("opacity", OPACITY_DEFAULT),
            corner_radius: get("corner_radius", CORNER_DEFAULT),
            display_seconds: get("display_seconds", DISPLAY_DEFAULT),
            key_size: get("key_size", KEY_SIZE_DEFAULT),
            font_weight: get("font_weight", WEIGHT_DEFAULT),
            italic: cfg.plugins.setting(ID, "italic", false),
            width: get("width", WIDTH_DEFAULT),
            optical_size: get("optical_size", OPTICAL_DEFAULT),
            grade: get("grade", GRADE_DEFAULT),
            roundness: get("roundness", ROUNDNESS_DEFAULT),
            slant: get("slant", SLANT_DEFAULT),
            tabular_numbers: cfg.plugins.setting(ID, "tabular_numbers", false),
            slashed_zero: cfg.plugins.setting(ID, "slashed_zero", false),
            stylistic_set: cfg.plugins.setting_str(ID, "stylistic_set").unwrap_or("off").to_string(),
            ligatures: cfg.plugins.setting(ID, "ligatures", true),
            features: cfg.plugins.setting_str(ID, "features").unwrap_or_default().to_string(),
            max_keys: cfg.plugins.setting::<i64>(ID, "max_keys", MAX_KEYS_DEFAULT),
            max_combo_keys: cfg.plugins.setting::<i64>(ID, "max_combo_keys", MAX_COMBO_DEFAULT),
            max_word_length: cfg.plugins.setting::<i64>(ID, "max_word_length", MAX_WORD_DEFAULT),
            separate_duplicate_keys: cfg.plugins.setting(ID, "separate_duplicate_keys", true),
            combine_modifier_keys: cfg.plugins.setting(ID, "combine_modifier_keys", false),
            unify_words: cfg.plugins.setting(ID, "unify_words", false),
        };
        raw.sanitized()
    }

    fn sanitized(mut self) -> Self {
        self.margin = self.margin.clamp(MARGIN_RANGE.0, MARGIN_RANGE.1);
        self.opacity = self.opacity.clamp(OPACITY_RANGE.0, OPACITY_RANGE.1);
        self.corner_radius = self.corner_radius.clamp(CORNER_RANGE.0, CORNER_RANGE.1);
        self.display_seconds = self.display_seconds.clamp(DISPLAY_RANGE.0, DISPLAY_RANGE.1);
        self.key_size = self.key_size.clamp(KEY_SIZE_RANGE.0, KEY_SIZE_RANGE.1);
        self.font_weight = self.font_weight.clamp(WEIGHT_RANGE.0, WEIGHT_RANGE.1);
        self.width = self.width.clamp(WIDTH_RANGE.0, WIDTH_RANGE.1);
        self.optical_size = self.optical_size.clamp(OPTICAL_RANGE.0, OPTICAL_RANGE.1);
        self.grade = self.grade.clamp(GRADE_RANGE.0, GRADE_RANGE.1);
        self.roundness = self.roundness.clamp(ROUNDNESS_RANGE.0, ROUNDNESS_RANGE.1);
        self.slant = self.slant.clamp(SLANT_RANGE.0, SLANT_RANGE.1);
        self.max_keys = self.max_keys.clamp(MAX_KEYS_RANGE.0, MAX_KEYS_RANGE.1);
        self.max_combo_keys = self.max_combo_keys.clamp(MAX_COMBO_RANGE.0, MAX_COMBO_RANGE.1);
        self.max_word_length = self.max_word_length.clamp(MAX_WORD_RANGE.0, MAX_WORD_RANGE.1);
        self
    }

    pub fn position(&self) -> Position {
        Position::from_id(&self.position).unwrap_or_else(|| Position::from_id(POSITION_DEFAULT).unwrap_or_default())
    }

    pub fn rules(&self) -> Rules {
        Rules {
            duration: std::time::Duration::from_secs_f64(self.display_seconds),
            max_keys: usize::try_from(self.max_keys).unwrap_or(1),
            max_combo_keys: usize::try_from(self.max_combo_keys).unwrap_or(2),
            max_word_length: usize::try_from(self.max_word_length).unwrap_or(1),
            separate_duplicate_keys: self.separate_duplicate_keys,
            combine_modifier_keys: self.combine_modifier_keys,
            unify_words: self.unify_words,
        }
    }

    pub fn features(&self) -> FontFeatures {
        let mut list: Vec<(String, u32)> = Vec::new();
        if self.tabular_numbers {
            list.push(("tnum".into(), 1));
        }
        if self.slashed_zero {
            list.push(("zero".into(), 1));
        }
        if let Some((tag, value)) = StylisticSet::from_id(&self.stylistic_set).feature() {
            list.push((tag.into(), value));
        }
        if !self.ligatures {
            list.push(("liga".into(), 0));
            list.push(("calt".into(), 0));
        }
        list.extend(parse_features(&self.features));
        FontFeatures(Arc::new(list))
    }

    /// The variable-font axes that differ from Google Sans Flex's defaults.
    pub fn variations(&self) -> FontVariations {
        let mut list: Vec<(String, f32)> = Vec::new();
        if (self.width - WIDTH_FONT_DEFAULT).abs() > f64::EPSILON {
            list.push(("wdth".into(), self.width as f32));
        }
        if (self.optical_size - OPTICAL_FONT_DEFAULT).abs() > f64::EPSILON {
            list.push(("opsz".into(), self.optical_size as f32));
        }
        if self.grade.abs() > f64::EPSILON {
            list.push(("GRAD".into(), self.grade as f32));
        }
        if self.roundness > f64::EPSILON {
            list.push(("ROND".into(), self.roundness as f32));
        }
        let slant = if self.slant < -f64::EPSILON {
            self.slant
        } else if self.italic {
            ITALIC_SLANT
        } else {
            0.0
        };
        if slant < -f64::EPSILON {
            list.push(("slnt".into(), slant as f32));
        }
        FontVariations::new(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_clamped() {
        let mut cfg = ShellConfig::default();
        let mut table = toml::Table::new();
        table.insert("opacity".into(), toml::Value::Float(9.0));
        table.insert("key_size".into(), toml::Value::Integer(400));
        table.insert("position".into(), toml::Value::String("nowhere".into()));
        table.insert("max_keys".into(), toml::Value::Integer(0));
        cfg.plugins.settings.insert(ID.into(), table);
        let s = Settings::from_config(&cfg);
        assert_eq!(s.opacity, OPACITY_RANGE.1);
        assert_eq!(s.key_size, KEY_SIZE_RANGE.1);
        assert_eq!(s.position(), crate::plugins::placement::Position::BottomCenter, "an unknown position falls back");
        assert_eq!(s.max_keys, MAX_KEYS_RANGE.0);
    }

    #[test]
    fn variations_send_only_changed_axes() {
        let mut cfg = ShellConfig::default();
        assert!(Settings::from_config(&cfg).variations().is_empty(), "the font's own defaults send nothing");
        let mut table = toml::Table::new();
        table.insert("roundness".into(), toml::Value::Integer(100));
        table.insert("width".into(), toml::Value::Integer(75));
        cfg.plugins.settings.insert(ID.into(), table);
        let variations = Settings::from_config(&cfg).variations();
        assert_eq!(variations.0.as_slice(), [("wdth".to_string(), 75.0), ("ROND".to_string(), 100.0)]);
    }

}
