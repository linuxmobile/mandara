//! Font resolution with graceful fallbacks, plus shared font features.

use std::borrow::Cow;
use std::sync::{Arc, Once};

use gpui::{App, FontFeatures, Global, SharedString};
use mandara_config::TypographyConfig;

/// The bundled interface face: Google Sans Flex (variable, SIL Open Font
/// License). Studio reads in it by default; anything else that asks for it
/// by name gets it too, on every machine, whether or not it is installed.
pub const GOOGLE_SANS_FLEX: &str = "Google Sans Flex";
/// The bundled display face: Unbounded (variable, SIL Open Font License).
/// Studio sets page titles and hero moments in it.
pub const UNBOUNDED: &str = "Unbounded";
/// The bundled icon face: Material Symbols Rounded (variable, Apache-2.0),
/// from google/material-design-icons' own tree, not its older release.
pub const MATERIAL_SYMBOLS: &str = "Material Symbols Rounded";

/// The font files embedded in the binary (see `assets/fonts`, which also
/// ships their licenses).
const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/google-sans-flex.ttf")),
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/unbounded.ttf")),
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fonts/material-symbols-rounded.ttf")),
];

/// Registers the bundled faces with the text system, once per process.
/// Every entry point that resolves fonts gets them, so a family name in the
/// config (`studio_font = "Google Sans Flex"`) resolves even when the user
/// never installed it.
pub fn register_bundled_fonts(cx: &App) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let fonts: Vec<Cow<'static, [u8]>> = BUNDLED_FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
        if let Err(err) = cx.text_system().add_fonts(fonts) {
            tracing::warn!("could not register the bundled fonts: {err}");
        }
    });
}

/// The bundled faces as fontdb sources, for the software painters (lock
/// screen, desktop backdrop) that keep their own database: the bundled
/// names must resolve there too.
pub fn bundled_sources() -> Vec<fontdb::Source> {
    BUNDLED_FONTS.iter().map(|bytes| fontdb::Source::Binary(std::sync::Arc::new(bytes.to_vec()))).collect()
}

/// Resolved font families (configured family if installed, else a fallback).
#[derive(Clone, Debug)]
pub struct Fonts {
    pub ui: SharedString,
    pub display: SharedString,
    pub arabic: SharedString,
    pub mono: SharedString,
    /// Per-surface families (`typography.*_font`, else the UI font; the
    /// widgets font falls back to the display face).
    pub bar: SharedString,
    pub panels: SharedString,
    pub studio: SharedString,
    pub widgets: SharedString,
    /// Qur'anic Naskh for scripture: Amiri Quran when installed, else
    /// Amiri, Noto Naskh Arabic, else the Arabic face.
    pub scripture: SharedString,
    /// Naskh for hadith: Amiri when installed, else Amiri Quran, Noto
    /// Naskh Arabic, else the Arabic face.
    pub hadith: SharedString,
    /// An installed colour emoji family, for text made only of emoji (the
    /// fallback chain would pick a text font's flat symbol first).
    pub emoji: Option<SharedString>,
}

impl Global for Fonts {}

/// Colour emoji families, best first.
pub const EMOJI_FAMILIES: &[&str] = &["Noto Color Emoji", "Twemoji", "Twitter Color Emoji", "JoyPixels", "Apple Color Emoji", "Segoe UI Emoji", "EmojiOne Color"];

/// Whether `text` is only emoji (pictographs with their joiners,
/// presentation selectors, skin tones and spaces): drawn in
/// [`Fonts::emoji`]. Mixed text keeps the normal fallback.
pub fn emoji_only(text: &str) -> bool {
    let mut any = false;
    for c in text.chars() {
        match c as u32 {
            0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF => any = true,
            // ZWJ, variation selectors, skin tones, keycap, tags, spaces.
            0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F | 0x20 => {}
            _ => return false,
        }
    }
    any
}

fn pick(installed: &[String], wanted: &str, fallbacks: &[&str]) -> SharedString {
    std::iter::once(wanted)
        .chain(fallbacks.iter().copied())
        .find(|name| installed.iter().any(|f| f.eq_ignore_ascii_case(name)))
        .or_else(|| installed.first().map(String::as_str))
        .unwrap_or(wanted)
        .to_string()
        .into()
}

/// Resolve a display face for a preview without changing global font fallbacks.
pub fn display_family(installed: &[String], wanted: &str) -> SharedString {
    pick(installed, wanted, &["Google Sans Flex", "Unbounded", "Noto Sans", "DejaVu Sans"])
}

/// Arabic-script families for right-to-left *content* (song titles, place
/// names in their own script), best first. Each must cover the whole Arabic
/// block with real joining (GSUB `init`/`medi`/`fina`); weights a family
/// lacks are matched to its nearest weight instead of escaping to an
/// unrelated face (e.g. a decorative Kufi that happens to ship a SemiBold).
pub const ARABIC_FALLBACKS: &[&str] = &["Noto Sans Arabic", "Noto Sans Arabic UI", "Noto Naskh Arabic", "Noto Kufi Arabic"];

/// The fallback chain for glyphs a primary font lacks: [`ARABIC_FALLBACKS`],
/// keeping installed families only.
pub fn fallback_chain(installed: &[String]) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    for name in ARABIC_FALLBACKS.iter().copied() {
        let Some(family) = installed.iter().find(|f| f.eq_ignore_ascii_case(name)) else { continue };
        if !chain.contains(family) {
            chain.push(family.clone());
        }
    }
    chain
}

/// Faces for the interface language's script, best first, tried after the
/// Arabic chain. Without them cosmic-text's own fallback takes a face only
/// at the exact weight asked for, so semibold Korean or Japanese escaped to
/// whatever installed face has a 600 (Noto Serif CJK), and Han characters
/// took the system locale's glyph forms (Simplified Chinese in a Japanese
/// interface). In the chain each family is asked for its nearest weight.
pub fn script_families(lang: mandara_i18n::Lang) -> &'static [&'static str] {
    use mandara_i18n::Lang;
    match lang {
        Lang::Ko => &["Noto Sans CJK KR", "Noto Sans KR", "Source Han Sans KR", "Source Han Sans K", "NanumGothic", "UnDotum"],
        Lang::Ja => &["Noto Sans CJK JP", "Noto Sans JP", "Source Han Sans JP", "Source Han Sans", "IPAexGothic", "IPAGothic"],
        Lang::Zh => &["Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "Source Han Sans CN", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei"],
        Lang::Hi | Lang::Mr => &["Noto Sans Devanagari", "Noto Sans Devanagari UI", "Lohit Devanagari"],
        Lang::Bn => &["Noto Sans Bengali", "Noto Sans Bengali UI", "Hind Siliguri", "Lohit Bengali"],
        Lang::Te => &["Noto Sans Telugu", "Noto Sans Telugu UI", "Lohit Telugu"],
        _ => &[],
    }
}

/// The process-wide fallback chain for an interface in `lang`: the Arabic
/// chain ([`fallback_chain`]), then the language's script faces
/// ([`script_families`]). Installed families only, each once. The chain is
/// consulted by coverage, so the Arabic faces never draw Hangul and the CJK
/// faces never draw Arabic. Arabic-script *content* (titles, place names in
/// their own script) rides the Arabic chain in every interface language.
/// Noto Nastaliq Urdu can't join the chain: the text system loads only
/// faces with a Latin `m` (it measures with it), and Nastaliq's 1.9 em
/// ascent would push every mixed row's baseline down.
pub fn language_chain(lang: mandara_i18n::Lang, installed: &[String]) -> Vec<String> {
    let find = |name: &str| installed.iter().find(|f| f.eq_ignore_ascii_case(name)).cloned();
    let mut chain = fallback_chain(installed);
    for family in script_families(lang).iter().filter_map(|n| find(n)) {
        if !chain.contains(&family) {
            chain.push(family);
        }
    }
    chain
}

/// Installs the fallback chain for the current interface language. Called
/// when fonts are resolved and again when the language changes.
pub fn sync_fallbacks(cx: &App) {
    gpui_wgpu::set_default_font_fallbacks(language_chain(mandara_i18n::language(), &cx.text_system().all_font_names()));
}

/// Scripture faces, best first: Studio downloads the two Amiri families
/// on demand (Maintenance → Fonts); until then a Naskh, then the Arabic
/// face, sets scripture text.
pub const SCRIPTURE_FAMILIES: &[&str] = &["Amiri Quran", "Amiri", "Noto Naskh Arabic"];

/// The first installed [`SCRIPTURE_FAMILIES`] face, else `arabic`.
pub fn pick_scripture(installed: &[String], arabic: &SharedString) -> SharedString {
    SCRIPTURE_FAMILIES.iter().find_map(|name| installed.iter().find(|f| f.eq_ignore_ascii_case(name))).map(|f| SharedString::from(f.clone())).unwrap_or_else(|| arabic.clone())
}

/// Hadith faces, best first (the same downloads as scripture).
pub const HADITH_FAMILIES: &[&str] = &["Amiri", "Amiri Quran", "Noto Naskh Arabic"];

/// The first installed [`HADITH_FAMILIES`] face, else `arabic`.
pub fn pick_hadith(installed: &[String], arabic: &SharedString) -> SharedString {
    HADITH_FAMILIES.iter().find_map(|name| installed.iter().find(|f| f.eq_ignore_ascii_case(name))).map(|f| SharedString::from(f.clone())).unwrap_or_else(|| arabic.clone())
}

/// Monospace families tried after the configured one, best first. GPUI
/// resolves fonts by family *name*, so a generic `monospace` never matches:
/// without one of these the code would fall back to the UI's sans font.
///
/// Prefer other Nerd Font monospace faces when CaskaydiaCove is missing, then
/// Cascadia / JetBrains, so icons and code keep a close substitute until
/// Maintenance downloads the Mandara default.
pub const MONO_FALLBACKS: &[&str] = &[
    "CaskaydiaCove Nerd Font Mono",
    "CaskaydiaCove Nerd Font",
    "CaskaydiaCove NF",
    "JetBrainsMono Nerd Font Mono",
    "JetBrainsMono Nerd Font",
    "MesloLGS Nerd Font Mono",
    "MesloLGM Nerd Font Mono",
    "SauceCodePro Nerd Font Mono",
    "FiraCode Nerd Font Mono",
    "Cascadia Mono",
    "Cascadia Code",
    "JetBrains Mono",
    "Fira Code",
    "Source Code Pro",
    "Hack",
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
    "Adwaita Mono",
];

/// The configured monospace family when installed, else the first
/// installed [`MONO_FALLBACKS`] family, else any installed family whose
/// faces are fixed-pitch (`fixed_pitch`, asked only then).
fn pick_mono(installed: &[String], wanted: &str, fixed_pitch: impl FnOnce() -> Option<String>) -> SharedString {
    let has = |name: &str| installed.iter().find(|f| f.eq_ignore_ascii_case(name));
    if let Some(found) = std::iter::once(wanted).chain(MONO_FALLBACKS.iter().copied()).find_map(has) {
        return found.clone().into();
    }
    fixed_pitch().unwrap_or_else(|| wanted.to_string()).into()
}

/// The first fixed-pitch family among the system's fonts (scans the font
/// database: only used when no known monospace family is installed).
fn system_fixed_pitch_family() -> Option<String> {
    let mut db = fontdb::Database::new();
    mandara_services::system_fonts::load(&mut db);
    let mut families: Vec<String> = db.faces().filter(|f| f.monospaced).filter_map(|f| f.families.first().map(|(name, _)| name.clone())).collect();
    families.sort();
    families.into_iter().next()
}

impl Fonts {
    /// Resolves the configured families and installs the process-wide
    /// fallback chain, so Arabic-script content in any font, at any weight,
    /// renders in an Arabic face.
    pub fn resolve(cfg: &TypographyConfig, cx: &App) -> Self {
        register_bundled_fonts(cx);
        let installed = cx.text_system().all_font_names();
        gpui_wgpu::set_default_font_fallbacks(language_chain(mandara_i18n::language(), &installed));
        const UI_FALLBACKS: [&str; 4] = ["Google Sans Flex", "Cantarell", "Noto Sans", "DejaVu Sans"];
        let ui = pick(&installed, &cfg.ui_font, &UI_FALLBACKS);
        let surface = |family: &str| if family.trim().is_empty() { ui.clone() } else { pick(&installed, family.trim(), &UI_FALLBACKS) };
        let display = display_family(&installed, &cfg.display_font);
        let arabic = ARABIC_FALLBACKS.iter().find_map(|name| installed.iter().find(|f| f.eq_ignore_ascii_case(name))).map(|f| SharedString::from(f.as_str())).unwrap_or_else(|| ui.clone());
        Self {
            bar: surface(&cfg.bar_font),
            panels: surface(&cfg.panels_font),
            studio: surface(&cfg.studio_font),
            // Desktop widgets were designed in the display face: it is
            // theirs until a widgets font is chosen.
            widgets: if cfg.widgets_font.trim().is_empty() { display.clone() } else { pick(&installed, cfg.widgets_font.trim(), &UI_FALLBACKS) },
            ui: ui.clone(),
            display,
            scripture: pick_scripture(&installed, &arabic),
            hadith: pick_hadith(&installed, &arabic),
            arabic,
            mono: pick_mono(&installed, &cfg.mono_font, system_fixed_pitch_family),
            emoji: EMOJI_FAMILIES.iter().find(|name| installed.iter().any(|f| f.eq_ignore_ascii_case(name))).map(|f| SharedString::from(*f)),
        }
    }
}

pub fn fonts(cx: &App) -> Fonts {
    cx.global::<Fonts>().clone()
}

/// OpenType `tnum`: tabular figures so clocks and counters never jitter.
pub fn tabular_nums() -> FontFeatures {
    static FEATURES: std::sync::LazyLock<FontFeatures> = std::sync::LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    FEATURES.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FontRun, FontWeight, PlatformTextSystem, px};
    use gpui_wgpu::CosmicTextSystem;

    #[test]
    fn unavailable_preview_fonts_resolve_to_an_installed_face_without_global_changes() {
        let installed = vec!["Inter".into(), "Cairo".into()];
        assert_eq!(display_family(&installed, "Bangers").as_ref(), "Inter");
        assert_eq!(display_family(&installed, "Cairo").as_ref(), "Cairo");
        assert_eq!(display_family(&["Liberation Sans".into()], "Missing").as_ref(), "Liberation Sans");
    }

    /// Section headings and nav rows that rendered in Reem Kufi at 600.
    const ARABIC_SAMPLE: &str = "الساعة المظهر والإحساس سطح المكتب";
    const SAMPLE_PX: f32 = 16.0;
    /// Every weight the UI uses for text.
    const WEIGHTS: [FontWeight; 5] =
        [FontWeight::LIGHT, FontWeight::NORMAL, FontWeight::MEDIUM, FontWeight::SEMIBOLD, FontWeight::BOLD];
    /// The word space the renderer guarantees in Arabic fallback text
    /// (`FALLBACK_MIN_WORD_SPACE_EM` in the vendored text system), less a
    /// rounding margin.
    const MIN_ARABIC_SPACE_EM: f32 = 0.33;
    /// Arabic joining forms: without them letters render isolated.
    const JOINING: [&str; 3] = ["init", "medi", "fina"];

    /// The process-wide chain is shared by every test here: each one holds
    /// this lock from setting it until its last layout.
    static CHAIN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_chain() -> std::sync::MutexGuard<'static, ()> {
        CHAIN_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn system_with_chain() -> Option<(std::sync::MutexGuard<'static, ()>, CosmicTextSystem, Vec<String>)> {
        let lock = lock_chain();
        let system = CosmicTextSystem::new("IBM Plex Sans");
        let installed = system.all_font_names();
        let chain = fallback_chain(&installed);
        if chain.is_empty() {
            eprintln!("no Arabic-capable family installed; skipping");
            return None;
        }
        gpui_wgpu::set_default_font_fallbacks(chain.clone());
        Some((lock, system, chain))
    }

    /// Lays out the sample in `family` at `weight`; returns the faces
    /// (family, weight, GSUB features) its Arabic glyphs draw with.
    fn arabic_faces(system: &CosmicTextSystem, family: &str, weight: FontWeight) -> Vec<(String, u16, Vec<String>)> {
        let font = gpui::Font { weight, ..gpui::font(family.to_string()) };
        let id = system.font_id(&font).expect("font resolves");
        let layout = system.layout_line(ARABIC_SAMPLE, px(SAMPLE_PX), &[FontRun { len: ARABIC_SAMPLE.len(), font_id: id }]);
        let mut faces = Vec::new();
        for run in &layout.runs {
            assert!(run.glyphs.iter().all(|g| g.id.0 != 0), "{family} {weight:?}: .notdef glyph");
            let arabic = run.glyphs.iter().any(|g| !ARABIC_SAMPLE[g.index..].starts_with(' '));
            if arabic {
                faces.push(system.face_summary(run.font_id).expect("face"));
            }
        }
        faces
    }

    #[test]
    fn mono_resolves_to_an_installed_monospace_family() {
        let installed: Vec<String> = ["Inter", "DejaVu Sans Mono", "Noto Sans Mono"].iter().map(|s| s.to_string()).collect();
        // The configured family wins when installed (any case).
        assert_eq!(pick_mono(&installed, "dejavu sans mono", || None).as_ref(), "DejaVu Sans Mono");
        // A missing CaskaydiaCove falls to another Nerd Font when present.
        let with_nerd: Vec<String> = ["Inter", "JetBrainsMono Nerd Font Mono"].iter().map(|s| (*s).to_string()).collect();
        assert_eq!(pick_mono(&with_nerd, "CaskaydiaCove Nerd Font Mono", || panic!("not needed")).as_ref(), "JetBrainsMono Nerd Font Mono");
        // Else an installed monospace family, never a name GPUI can't load
        // (which would draw the sans UI font).
        assert_eq!(pick_mono(&installed, "CaskaydiaCove Nerd Font Mono", || panic!("not needed")).as_ref(), "Noto Sans Mono");
        let bare: Vec<String> = vec!["Inter".into()];
        assert_eq!(pick_mono(&bare, "CaskaydiaCove Nerd Font Mono", || Some("Terminus".into())).as_ref(), "Terminus");
        assert_eq!(pick_mono(&bare, "CaskaydiaCove Nerd Font Mono", || None).as_ref(), "CaskaydiaCove Nerd Font Mono");
    }

    #[test]
    fn arabic_in_a_latin_font_uses_the_arabic_chain_at_every_weight() {
        let Some((_chain_lock, system, chain)) = system_with_chain() else { return };
        for family in ["Inter", "JetBrains Mono"] {
            if !system.all_font_names().iter().any(|f| f == family) {
                continue;
            }
            for weight in WEIGHTS {
                let faces = arabic_faces(&system, family, weight);
                assert!(!faces.is_empty(), "{family} {weight:?}: no Arabic runs");
                for (face, _, substitutions) in faces {
                    assert_eq!(face, chain[0], "{family} {weight:?}: Arabic escaped to {face}");
                    for feature in JOINING {
                        assert!(substitutions.iter().any(|s| s == feature), "{face} lacks GSUB {feature}");
                    }
                }
            }
        }
    }

    #[test]
    fn variable_faces_draw_at_the_requested_weight() {
        let Some((_chain_lock, system, _)) = system_with_chain() else { return };
        let Some(variable) = ["Alexandria", "Cairo"].into_iter().find(|f| system.all_font_names().iter().any(|n| n == f))
        else {
            return;
        };
        for weight in WEIGHTS {
            for (face, drawn, _) in arabic_faces(&system, variable, weight) {
                // Static families snap to their nearest weight; variable ones are exact.
                if face == "Alexandria" {
                    assert_eq!(drawn, weight.0 as u16, "{face} drawn at {drawn} for {weight:?}");
                }
            }
        }
    }

    #[test]
    fn punctuation_inside_arabic_keeps_its_place() {
        let Some((_chain_lock, system, _)) = system_with_chain() else { return };
        // RTL: the colon sits left of "مجدول" (its logical predecessor) and
        // right of "التبديل", never past either end of the line.
        let text = "مجدول: التبديل";
        if !system.all_font_names().iter().any(|f| f == "Inter") { eprintln!("Inter not installed; skipping"); return; }
        let id = system.font_id(&gpui::font("Inter")).expect("font");
        let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
        let x_of = |index: usize| {
            layout.runs.iter().flat_map(|r| &r.glyphs).find(|g| g.index == index).map(|g| f32::from(g.position.x)).expect("glyph")
        };
        let colon = x_of(text.find(':').expect("colon"));
        let first = x_of(0);
        let last = x_of(text.char_indices().last().expect("char").0);
        assert!(last < colon && colon < first, "colon at {colon} outside {last}..{first}");
    }

    #[test]
    fn numbers_before_arabic_are_laid_out() {
        let Some((_chain_lock, system, _)) = system_with_chain() else { return };
        // "5 min" in Arabic: the digit run differs from the line's direction.
        let text = "5 د";
        if !system.all_font_names().iter().any(|f| f == "Inter") { eprintln!("Inter not installed; skipping"); return; }
        let id = system.font_id(&gpui::font("Inter")).expect("font");
        let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
        let indices: Vec<usize> = layout.runs.iter().flat_map(|r| &r.glyphs).map(|g| g.index).collect();
        assert!(indices.contains(&0), "the digit was dropped: {indices:?}");
        let digit = layout.runs.iter().flat_map(|r| &r.glyphs).find(|g| g.index == 0).map(|g| f32::from(g.position.x)).expect("digit");
        let letter = layout.runs.iter().flat_map(|r| &r.glyphs).find(|g| g.index == 2).map(|g| f32::from(g.position.x)).expect("letter");
        assert!(digit > letter, "RTL: the number reads first, at the right");
    }

    /// Glyph x positions by source byte index (`None` when Inter, the Latin
    /// face these tests lay out in, is not installed).
    fn positions(system: &CosmicTextSystem, text: &str) -> Option<Vec<(usize, f32, gpui::FontId, u32)>> {
        if !system.all_font_names().iter().any(|f| f == "Inter") { return None; }
        let id = system.font_id(&gpui::font("Inter")).expect("font");
        let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
        Some(layout.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.index, f32::from(g.position.x), r.font_id, g.id.0))).collect())
    }

    #[test]
    fn arabic_glued_to_latin_is_shaped_and_ordered() {
        let Some((_chain_lock, system, chain)) = system_with_chain() else { return };
        // (text, the word before و, the word after it, right-to-left paragraph)
        let cases = [
            ("الشبكة وBluetooth", "الشبكة", "Bluetooth", true),
            ("MangoWM وHyprland", "MangoWM", "Hyprland", false),
            ("Alt+Tab وAlt+Shift+Tab", "Alt+Tab", "Alt+Shift+Tab", false),
        ];
        for (text, before, after, rtl) in cases {
            let Some(glyphs) = positions(&system, text) else { return };
            let waw_at = text.find('و').expect("waw");
            let &(_, waw_x, waw_font, waw_glyph) = glyphs.iter().find(|g| g.0 == waw_at).expect("waw glyph");
            // و is its own Arabic run, in the Arabic face, in its isolated form.
            let (face, _, _) = system.face_summary(waw_font).expect("face");
            assert_eq!(face, chain[0], "{text}: و drawn with {face}");
            assert_eq!(system.glyph_for_char(waw_font, 'و').map(|g| g.0), Some(waw_glyph), "{text}: و not in its isolated form");
            // Bidi order: the word before و is on its reading-start side.
            let span_x = |word: &str, from: usize| {
                let start = text[from..].find(word).expect("word") + from;
                let xs: Vec<f32> = glyphs.iter().filter(|g| (start..start + word.len()).contains(&g.0)).map(|g| g.1).collect();
                (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max))
            };
            let (before_min, before_max) = span_x(before, 0);
            let (after_min, after_max) = span_x(after, waw_at);
            if rtl {
                assert!(after_max < waw_x && waw_x < before_min, "{text}: expected {after} | و | {before} left to right");
            } else {
                assert!(before_max < waw_x && waw_x < after_min, "{text}: expected {before} | و | {after} left to right");
            }
        }
    }

    #[test]
    fn arabic_word_spaces_stay_open() {
        let Some((_chain_lock, system, _)) = system_with_chain() else { return };
        // «البحث في الإعدادات»: Cairo's 0.22 em space made the first two words touch.
        let text = "البحث في الإعدادات";
        let Some(glyphs) = positions(&system, text) else { return };
        let x_of = |index: usize| glyphs.iter().find(|g| g.0 == index).map(|g| g.1).expect("glyph");
        let space = text.find(' ').expect("space");
        // Right to left: the space's advance runs from its x to the last
        // letter of the word before it (ث), drawn just right of it.
        let tha = text[..space].char_indices().last().map(|(i, _)| i).expect("letter");
        let advance = x_of(tha) - x_of(space);
        assert!(advance >= SAMPLE_PX * MIN_ARABIC_SPACE_EM, "word space only {advance}px at {SAMPLE_PX}px");
    }

    /// Lays out `text` in Inter at `weight` under `lang`'s chain; returns
    /// each run's face (family, drawn weight) and whether a glyph is missing.
    fn script_runs(system: &CosmicTextSystem, text: &str, weight: FontWeight) -> Vec<(String, u16, bool)> {
        let font = gpui::Font { weight, ..gpui::font("Inter") };
        let id = system.font_id(&font).expect("font resolves");
        let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
        layout
            .runs
            .iter()
            .map(|r| {
                let (family, drawn, _) = system.face_summary(r.font_id).expect("face");
                (family, drawn, r.glyphs.iter().any(|g| g.id.0 == 0))
            })
            .collect()
    }

    #[test]
    fn the_chain_follows_the_interface_language() {
        use mandara_i18n::Lang;
        let installed: Vec<String> = ["Inter", "Noto Sans Arabic", "Noto Sans CJK KR", "Noto Sans CJK JP", "Noto Sans Bengali", "Noto Sans Devanagari", "Noto Sans Telugu"].map(String::from).to_vec();
        // Arabic-script content always rides the Arabic chain.
        assert_eq!(language_chain(Lang::En, &installed), ["Noto Sans Arabic"]);
        assert_eq!(language_chain(Lang::De, &installed), ["Noto Sans Arabic"]);
        // Korean and Bengali add their script after the Arabic chain.
        assert_eq!(language_chain(Lang::Ko, &installed), ["Noto Sans Arabic", "Noto Sans CJK KR"]);
        assert_eq!(language_chain(Lang::Ja, &installed).last().map(String::as_str), Some("Noto Sans CJK JP"));
        assert_eq!(language_chain(Lang::Bn, &installed).last().map(String::as_str), Some("Noto Sans Bengali"));
        // Marathi shares Hindi's Devanagari faces. Telugu has its own.
        assert_eq!(language_chain(Lang::Mr, &installed).last().map(String::as_str), Some("Noto Sans Devanagari"));
        assert_eq!(language_chain(Lang::Hi, &installed).last().map(String::as_str), Some("Noto Sans Devanagari"));
        assert_eq!(language_chain(Lang::Te, &installed).last().map(String::as_str), Some("Noto Sans Telugu"));
        // Nothing installed for a script: the Arabic chain alone (here, empty).
        let bare: Vec<String> = ["Inter"].map(String::from).to_vec();
        assert!(language_chain(Lang::Ko, &bare).is_empty());
    }

    /// Hangul and Bengali render with real glyphs at every weight, in the
    /// language's own script face.
    #[test]
    fn korean_and_bengali_render_in_their_faces() {
        use mandara_i18n::Lang;
        let _chain_lock = lock_chain();
        let system = CosmicTextSystem::new("IBM Plex Sans");
        let installed = system.all_font_names();
        let cases = [
            (Lang::Ko, "설정 열기"),
            (Lang::Bn, "সেটিংস খুলুন"),
        ];
        if !installed.iter().any(|f| f == "Inter") { eprintln!("Inter not installed; skipping"); return; }
        for (lang, text) in cases {
            let chain = language_chain(lang, &installed);
            let Some(script_face) = script_families(lang).iter().find_map(|n| chain.iter().find(|c| c.eq_ignore_ascii_case(n)).cloned()) else {
                eprintln!("{lang:?}: no face for its script installed; skipping");
                continue;
            };
            gpui_wgpu::set_default_font_fallbacks(chain.clone());
            for weight in WEIGHTS {
                let runs = script_runs(&system, text, weight);
                assert!(runs.iter().all(|(_, _, missing)| !missing), "{lang:?} {weight:?}: missing glyphs in {runs:?}");
                let scripted: Vec<_> = runs.iter().filter(|(family, _, _)| family != "Inter").collect();
                assert!(!scripted.is_empty(), "{lang:?} {weight:?}: drawn in Inter only");
                for (family, _, _) in scripted {
                    assert_eq!(family, &script_face, "{lang:?} {weight:?}: escaped to {family}: {runs:?}");
                }
            }
        }
    }

    #[test]
    fn css_weight_matching() {
        let cairo_static = [200, 300, 400, 600, 700, 900];
        assert_eq!(gpui_wgpu::css_nearest_weight(500, &cairo_static), Some(400));
        assert_eq!(gpui_wgpu::css_nearest_weight(600, &cairo_static), Some(600));
        assert_eq!(gpui_wgpu::css_nearest_weight(800, &cairo_static), Some(900));
        assert_eq!(gpui_wgpu::css_nearest_weight(450, &[400, 500, 700]), Some(500));
        assert_eq!(gpui_wgpu::css_nearest_weight(100, &[400, 700]), Some(400));
        assert_eq!(gpui_wgpu::css_nearest_weight(600, &[400]), Some(400));
        assert_eq!(gpui_wgpu::css_nearest_weight(600, &[]), None);
    }

    #[test]
    fn chain_keeps_installed_arabic_faces_only() {
        let installed: Vec<String> = ["Inter", "Noto Sans Arabic", "Noto Naskh Arabic"].map(String::from).to_vec();
        assert_eq!(fallback_chain(&installed), ["Noto Sans Arabic", "Noto Naskh Arabic"]);
        assert!(fallback_chain(&["Inter".to_string()]).is_empty());
    }

    #[test]
    fn only_emoji_text_takes_the_emoji_font() {
        assert!(emoji_only("🌕\u{FE0F}"));
        assert!(emoji_only("👩\u{200D}💻 🌑"));
        assert!(!emoji_only("Full moon 🌕"), "mixed text keeps the normal fallback");
        assert!(!emoji_only("42"), "digits are text, not keycaps");
        assert!(!emoji_only(""));
    }

    /// The faces embedded in the binary are real, load, and answer to the
    /// family names Studio asks for.
    #[test]
    fn bundled_faces_load_under_their_family_names() {
        let system = CosmicTextSystem::new("IBM Plex Sans");
        system.add_fonts(BUNDLED_FONTS.iter().map(|bytes| std::borrow::Cow::Borrowed(*bytes)).collect()).expect("the bundled fonts load");
        let installed = system.all_font_names();
        for family in [GOOGLE_SANS_FLEX, UNBOUNDED] {
            assert!(installed.iter().any(|f| f == family), "{family} is registered: {installed:?}");
            let id = system.font_id(&gpui::font(family)).expect("the family resolves");
            let text = "Mandara";
            let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
            let glyphs: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
            assert!(!glyphs.is_empty() && glyphs.iter().all(|g| g.id.0 != 0), "{family} shapes its own text: {glyphs:?}");
        }
    }

    /// Emoji-only text asked for in the colour emoji family is shaped with
    /// it and drawn as colour glyphs (vendored patch 8), not a text font's
    /// flat symbol.
    #[test]
    fn emoji_text_draws_with_the_colour_emoji_font() {
        let system = CosmicTextSystem::new("IBM Plex Sans");
        let installed = system.all_font_names();
        let Some(family) = EMOJI_FAMILIES.iter().find(|name| installed.iter().any(|f| f.eq_ignore_ascii_case(name))) else {
            eprintln!("no colour emoji font installed; skipping");
            return;
        };
        let text = "🌕\u{FE0F}";
        let id = system.font_id(&gpui::font(family.to_string())).expect("the emoji family loads as a primary font");
        let layout = system.layout_line(text, px(SAMPLE_PX), &[FontRun { len: text.len(), font_id: id }]);
        let glyphs: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter()).collect();
        assert!(!glyphs.is_empty() && glyphs.iter().all(|g| g.is_emoji && g.id.0 != 0), "drawn as colour emoji: {glyphs:?}");
    }
}
