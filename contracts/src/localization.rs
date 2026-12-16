//! Localization, CLDR plural rules (including 6-category Arabic), and Unicode BiDi isolation.
//! Mirrors `contracts/localization.md` (v0.2.0).

use serde::{Deserialize, Serialize};

/// UI chrome layout direction (strictly derived from UI locale, independent of document paragraph direction).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDirection {
    Ltr,
    Rtl,
}

/// CLDR plural categories supporting Arabic's full 6-category grammar (`A3-02`).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

/// Unicode First Strong Isolate (`U+2068`) and Pop Directional Isolate (`U+2069`).
pub const BIDI_FSI: char = '\u{2068}';
pub const BIDI_PDI: char = '\u{2069}';

/// Wraps any dynamic interpolated value (filename, path, regex, encoding, number) in FSI..PDI
/// so Latin paths don't scramble RTL Arabic UI strings and Arabic filenames don't scramble LTR UI.
pub fn bidi_isolate(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 6);
    out.push(BIDI_FSI);
    out.push_str(value);
    out.push(BIDI_PDI);
    out
}

/// Exact CLDR Arabic cardinal plural rule for non-negative integers.
pub const fn arabic_plural_category(n: u64) -> PluralCategory {
    if n == 0 {
        PluralCategory::Zero
    } else if n == 1 {
        PluralCategory::One
    } else if n == 2 {
        PluralCategory::Two
    } else {
        match n % 100 {
            3..=10 => PluralCategory::Few,
            11..=99 => PluralCategory::Many,
            _ => PluralCategory::Other,
        }
    }
}

/// Exact CLDR English cardinal plural rule for non-negative integers.
pub const fn english_plural_category(n: u64) -> PluralCategory {
    if n == 1 {
        PluralCategory::One
    } else {
        PluralCategory::Other
    }
}

/// Builds the locale fallback chain (`ar-JO` -> `ar-SA` -> `ar` -> `en-US`).
pub fn locale_fallback_chain(requested: &str) -> Vec<String> {
    let mut chain = Vec::new();
    let trimmed = requested.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("system") {
        let norm = trimmed.replace('_', "-");
        chain.push(norm.clone());
        if let Some((lang, _)) = norm.split_once('-') {
            if lang.eq_ignore_ascii_case("ar") && !norm.eq_ignore_ascii_case("ar-SA") {
                chain.push("ar-SA".to_owned());
            }
            if !chain.iter().any(|x| x.eq_ignore_ascii_case(lang)) {
                chain.push(lang.to_ascii_lowercase());
            }
        }
    }
    if !chain.iter().any(|x| x.eq_ignore_ascii_case("en-US")) {
        chain.push("en-US".to_owned());
    }
    chain
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocaleManifestEntry {
    pub tag: String,
    pub native_name: String,
    pub direction: UiDirection,
    pub keys_total: usize,
    pub keys_translated: usize,
    pub coverage_percent: u8,
    pub human_reviewed: bool,
    pub reviewer_notes: String,
    /// `None` (`null` in JSON) when spellcheck-pack requirement cannot be verified locally on this host (#021).
    pub windows_spellcheck_pack_required: Option<bool>,
    pub spellcheck_supported_locally: bool,
}

/// Runtime localization query trait implemented by `notepad-features`.
pub trait LocalizationService: Send + Sync {
    fn active_locale(&self) -> &str;
    fn ui_direction(&self) -> UiDirection;
    fn text(&self, key: &str) -> String;
    fn format(&self, key: &str, args: &[(&str, &str)]) -> String;
    fn format_plural(&self, key: &str, count: u64, extra_args: &[(&str, &str)]) -> String;
}
