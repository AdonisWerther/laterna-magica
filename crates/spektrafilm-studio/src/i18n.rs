//! 5-language localization core (`de`, `en`, `fr`, `es`, `it`) with OS-language auto-detection.
//! Single source of truth: `data/i18n/{de,en,fr,es,it}.json` (embedded at compile time).

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

const DE_JSON: &str = include_str!("../../../data/i18n/de.json");
const EN_JSON: &str = include_str!("../../../data/i18n/en.json");
const FR_JSON: &str = include_str!("../../../data/i18n/fr.json");
const ES_JSON: &str = include_str!("../../../data/i18n/es.json");
const IT_JSON: &str = include_str!("../../../data/i18n/it.json");

static DE_MAP: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse_catalog(DE_JSON));
static EN_MAP: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse_catalog(EN_JSON));
static FR_MAP: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse_catalog(FR_JSON));
static ES_MAP: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse_catalog(ES_JSON));
static IT_MAP: LazyLock<HashMap<String, String>> = LazyLock::new(|| parse_catalog(IT_JSON));

static OS_LANG: LazyLock<ResolvedLanguage> = LazyLock::new(detect_os_language_uncached);

fn parse_catalog(raw: &str) -> HashMap<String, String> {
    serde_json::from_str(raw).expect("embedded data/i18n JSON catalog must be valid")
}

/// User-selected language preference persisted in `user/ui_theme.json` and Android `SharedPreferences`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppLanguage {
    #[default]
    Auto,
    De,
    En,
    Fr,
    Es,
    It,
}

/// Concrete resolved display language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResolvedLanguage {
    De,
    En,
    Fr,
    Es,
    It,
}

impl ResolvedLanguage {
    pub const ALL: &'static [ResolvedLanguage] = &[
        ResolvedLanguage::De,
        ResolvedLanguage::En,
        ResolvedLanguage::Fr,
        ResolvedLanguage::Es,
        ResolvedLanguage::It,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::De => "de",
            Self::En => "en",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::It => "it",
        }
    }

    pub fn upper_code(self) -> &'static str {
        match self {
            Self::De => "DE",
            Self::En => "EN",
            Self::Fr => "FR",
            Self::Es => "ES",
            Self::It => "IT",
        }
    }

    pub fn autonym(self) -> &'static str {
        match self {
            Self::De => "Deutsch",
            Self::En => "English",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::It => "Italiano",
        }
    }

    /// Map any BCP-47 or POSIX locale tag (e.g. `"de-DE"`, `"fr_CA.UTF-8"`, `"es-419"`)
    /// to one of the 5 supported languages, falling back deterministically to `En`.
    pub fn from_locale_tag(tag: &str) -> Self {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return Self::En;
        }
        let primary = trimmed
            .split(|c| matches!(c, '-' | '_' | '.' | '@' | ' '))
            .next()
            .unwrap_or("");
        match primary.to_ascii_lowercase().as_str() {
            "de" => Self::De,
            "en" => Self::En,
            "fr" => Self::Fr,
            "es" => Self::Es,
            "it" => Self::It,
            _ => Self::En,
        }
    }

    fn catalog(self) -> &'static HashMap<String, String> {
        match self {
            Self::De => &DE_MAP,
            Self::En => &EN_MAP,
            Self::Fr => &FR_MAP,
            Self::Es => &ES_MAP,
            Self::It => &IT_MAP,
        }
    }
}

impl AppLanguage {
    pub const EXPLICIT: &'static [AppLanguage] = &[
        AppLanguage::De,
        AppLanguage::En,
        AppLanguage::Fr,
        AppLanguage::Es,
        AppLanguage::It,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::De => "de",
            Self::En => "en",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::It => "it",
        }
    }

    pub fn autonym(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::De => "Deutsch",
            Self::En => "English",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::It => "Italiano",
        }
    }

    pub fn resolve(self) -> ResolvedLanguage {
        match self {
            Self::Auto => detect_os_language(),
            Self::De => ResolvedLanguage::De,
            Self::En => ResolvedLanguage::En,
            Self::Fr => ResolvedLanguage::Fr,
            Self::Es => ResolvedLanguage::Es,
            Self::It => ResolvedLanguage::It,
        }
    }
}

/// Detect the operating system UI language (cached once per process).
pub fn detect_os_language() -> ResolvedLanguage {
    *OS_LANG
}

fn detect_os_language_uncached() -> ResolvedLanguage {
    #[cfg(target_os = "windows")]
    {
        if let Some(tag) = windows_user_locale_name() {
            return ResolvedLanguage::from_locale_tag(&tag);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(tag) = macos_apple_locale() {
            return ResolvedLanguage::from_locale_tag(&tag);
        }
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if !val.trim().is_empty() {
                return ResolvedLanguage::from_locale_tag(&val);
            }
        }
    }
    ResolvedLanguage::En
}

#[cfg(target_os = "macos")]
fn macos_apple_locale() -> Option<String> {
    let out = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLocale"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(target_os = "windows")]
fn windows_user_locale_name() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(lpLocaleName: *mut u16, cchLocaleName: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len > 1 {
        let slice = &buf[..(len as usize - 1)];
        let s = String::from_utf16_lossy(slice);
        if !s.trim().is_empty() {
            return Some(s);
        }
    }
    None
}

/// Look up a localized string for `key` in `lang`, falling back to `En` and then `key`.
pub fn tr<'a>(lang: ResolvedLanguage, key: &'a str) -> &'a str {
    if let Some(s) = lang.catalog().get(key) {
        return s.as_str();
    }
    if let Some(s) = EN_MAP.get(key) {
        return s.as_str();
    }
    key
}

/// Look up a localized template and substitute named `{placeholder}` arguments.
pub fn tr_fmt(lang: ResolvedLanguage, key: &str, args: &[(&str, &str)]) -> String {
    let mut out = tr(lang, key).to_string();
    for &(name, value) in args {
        let token = format!("{{{name}}}");
        out = out.replace(&token, value);
    }
    out
}

/// Look up an optional catalog translation key, returning `fallback` if not present.
pub fn tr_catalog(lang: ResolvedLanguage, key: &str, fallback: &str) -> String {
    if let Some(s) = lang.catalog().get(key) {
        return s.clone();
    }
    if let Some(s) = EN_MAP.get(key) {
        return s.clone();
    }
    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::*;
    use std::collections::BTreeSet;

    fn extract_placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{' {
                if let Some(end_rel) = s[i + 1..].find('}') {
                    let token = &s[i + 1..i + 1 + end_rel];
                    if !token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        out.insert(token.to_string());
                        i += end_rel + 2;
                        continue;
                    }
                }
            }
            i += 1;
        }
        out
    }

    #[test]
    fn test_locale_tag_resolution() {
        assert_eq!(ResolvedLanguage::from_locale_tag("de-DE"), ResolvedLanguage::De);
        assert_eq!(ResolvedLanguage::from_locale_tag("de_AT.UTF-8"), ResolvedLanguage::De);
        assert_eq!(ResolvedLanguage::from_locale_tag("en-GB"), ResolvedLanguage::En);
        assert_eq!(ResolvedLanguage::from_locale_tag("fr-CA"), ResolvedLanguage::Fr);
        assert_eq!(ResolvedLanguage::from_locale_tag("fr_FR@euro"), ResolvedLanguage::Fr);
        assert_eq!(ResolvedLanguage::from_locale_tag("es-419"), ResolvedLanguage::Es);
        assert_eq!(ResolvedLanguage::from_locale_tag("it_CH"), ResolvedLanguage::It);
        assert_eq!(ResolvedLanguage::from_locale_tag("ja-JP"), ResolvedLanguage::En);
        assert_eq!(ResolvedLanguage::from_locale_tag("C.UTF-8"), ResolvedLanguage::En);
        assert_eq!(ResolvedLanguage::from_locale_tag(""), ResolvedLanguage::En);
    }

    #[test]
    fn test_app_language_serde_default_and_roundtrip() {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(default)]
            language: AppLanguage,
        }
        let w: Wrapper = serde_json::from_str("{}").unwrap();
        assert_eq!(w.language, AppLanguage::Auto);

        for lang in [
            AppLanguage::Auto,
            AppLanguage::De,
            AppLanguage::En,
            AppLanguage::Fr,
            AppLanguage::Es,
            AppLanguage::It,
        ] {
            let s = serde_json::to_string(&lang).unwrap();
            let back: AppLanguage = serde_json::from_str(&s).unwrap();
            assert_eq!(back, lang);
        }
    }

    #[test]
    fn test_all_five_catalogs_have_identical_keys_and_placeholders() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/i18n");
        let mut catalogs: HashMap<ResolvedLanguage, HashMap<String, String>> = HashMap::new();
        for &lang in ResolvedLanguage::ALL {
            let path = root.join(format!("{}.json", lang.code()));
            let raw = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            let map: HashMap<String, String> = serde_json::from_str(&raw)
                .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()));
            assert!(!map.is_empty(), "empty catalog for {}", lang.code());
            catalogs.insert(lang, map);
        }

        let en_keys: BTreeSet<&String> = catalogs[&ResolvedLanguage::En].keys().collect();
        for &lang in ResolvedLanguage::ALL {
            let keys: BTreeSet<&String> = catalogs[&lang].keys().collect();
            let missing: Vec<_> = en_keys.difference(&keys).collect();
            let extra: Vec<_> = keys.difference(&en_keys).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "Key mismatch for {}: missing={missing:?}, extra={extra:?}",
                lang.code()
            );

            for (k, val) in &catalogs[&lang] {
                assert!(
                    !val.trim().is_empty(),
                    "Empty value for key '{k}' in {}",
                    lang.code()
                );
                let en_ph = extract_placeholders(&catalogs[&ResolvedLanguage::En][k]);
                let lang_ph = extract_placeholders(val);
                assert_eq!(
                    lang_ph, en_ph,
                    "Placeholder mismatch for key '{k}' in {}: expected {en_ph:?}, got {lang_ph:?}",
                    lang.code()
                );
            }
        }
    }

    #[test]
    fn test_catalog_entries_fully_covered_by_i18n() {
        for &lang in ResolvedLanguage::ALL {
            for f in film_format_presets() {
                for suffix in ["label", "short", "desc"] {
                    let k = format!("catalog.format.{}.{suffix}", f.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for s in scanner_presets() {
                for suffix in ["label", "short", "desc"] {
                    let k = format!("catalog.scanner.{}.{suffix}", s.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for h in halation_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.halation.{}.{suffix}", h.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for b in bokeh_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.bokeh.{}.{suffix}", b.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for c in ca_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.ca.{}.{suffix}", c.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for l in light_leak_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.leak.{}.{suffix}", l.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for sc in scratch_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.scratch.{}.{suffix}", sc.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for fr in frame_presets() {
                for suffix in ["label", "desc"] {
                    let k = format!("catalog.frame.{}.{suffix}", fr.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for st in starter_looks() {
                for suffix in ["label", "subtitle"] {
                    let k = format!("catalog.starter.{}.{suffix}", st.id);
                    assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
                }
            }
            for badge in ["orig", "paper", "cine_print", "bw_slide", "bw", "slide", "cinema", "negative", "auto", "film"] {
                let k = format!("catalog.badge.{badge}");
                assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
            }
            for cat in ["all", "color_negative", "slide", "cinema", "bw", "paper_print"] {
                let k = format!("catalog.category.{cat}");
                assert_ne!(tr(lang, &k), k, "Missing {k} for {}", lang.code());
            }
        }
    }

    #[test]
    fn test_tr_fmt_substitutes_named_placeholders_and_fallbacks() {
        let out = tr_fmt(ResolvedLanguage::En, "status.preset_saved", &[("name", "Portra")]);
        assert!(out.contains("Portra"), "unexpected formatted string: {out}");
        assert_eq!(tr(ResolvedLanguage::En, "nonexistent.key.xyz"), "nonexistent.key.xyz");
        assert_eq!(tr_catalog(ResolvedLanguage::Fr, "nonexistent.catalog.xyz", "Fallback"), "Fallback");
    }

    #[test]
    fn test_neutral_original_recipe_name_is_language_neutral() {
        let r = crate::recipe::StudioRecipe::neutral_original();
        assert_eq!(r.name, "Original");
    }

    #[test]
    fn test_v1_review_fix_i18n_keys_exist_in_all_languages() {
        let required = [
            "status.err_preview",
            "status.err_preview_panic",
            "status.profile_imported",
            "status.profile_active",
            "status.archive_imported",
            "status.folder_imported",
            "status.export_cancelled",
            "status.err_f64_exit",
            "dialog.filter_photos_raw",
            "dialog.filter_lumix_lut",
            "dialog.filter_preset_bundle",
            "dialog.filter_preset_bundle_zip",
            "dialog.filter_spektra_profile",
            "dialog.filter_spektra_archive",
            "dialog.filter_depth_map",
            "error.unknown_engine",
            "error.depth_failed",
            "error.export_failed",
            "error.lut_import_failed",
            "error.save_failed",
            "error.load_failed",
            "error.import_failed",
            "error.install_failed",
            "error.rollback_failed",
            "error.reset_failed",
        ];
        for &lang in ResolvedLanguage::ALL {
            for k in required {
                assert_ne!(tr(lang, k), k, "Missing key {k} for {}", lang.code());
            }
        }
    }
}
