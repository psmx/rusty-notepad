use crate::contracts::{
    LocaleManifestEntry, LocalizationService, PluralCategory, UiDirection, arabic_plural_category,
    bidi_isolate, english_plural_category, locale_fallback_chain,
};
use serde_json::Value;
use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

#[derive(Clone)]
struct Resources {
    en: Value,
    ar: Value,
    commands: Value,
    manifest: Vec<LocaleManifestEntry>,
}

impl Resources {
    fn read() -> Result<Self, serde_json::Error> {
        let mut meta: Value = serde_json::from_str(include_str!("../../../locales/manifest.json"))?;
        Ok(Self {
            en: serde_json::from_str(include_str!("../../../locales/en-US.json"))?,
            ar: serde_json::from_str(include_str!("../../../locales/ar-SA.json"))?,
            commands: serde_json::from_str(include_str!("../../../locales/commands.json"))?,
            manifest: serde_json::from_value(meta["locales"].take())?,
        })
    }
}

fn read_overlay(path: &Path) -> Option<serde_json::Map<String, Value>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(2_097_153).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 2_097_152 {
        return None;
    }
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes)).ok()
}

fn placeholders(mut text: &str) -> Option<Vec<&str>> {
    let mut keys = Vec::new();
    while let Some((prefix, tail)) = text.split_once('{') {
        if prefix.contains('}') {
            return None;
        }
        let (name, suffix) = tail.split_once('}')?;
        keys.push(name);
        text = suffix;
    }
    keys.sort_unstable();
    (!text.contains('}')).then_some(keys)
}

fn compatible(source: &Value, candidate: &Value) -> bool {
    match (source, candidate) {
        (Value::String(a), Value::String(b)) => {
            !b.trim().is_empty() && !b.contains('\0') && placeholders(a) == placeholders(b)
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|t| compatible(v, t)))
        }
        _ => false,
    }
}

static DATA: OnceLock<Result<Arc<Resources>, serde_json::Error>> = OnceLock::new();

/// Cheap per-window language selection. The caller supplies the Windows UI
/// language so the catalog itself has no dependency on the Windows API.
#[derive(Clone)]
pub struct CatalogLocalization {
    resources: Arc<Resources>,
    entry: usize,
    partial: Option<Arc<Value>>,
}

impl CatalogLocalization {
    /// Resolve the display language, independent of the user's date/number locale.
    pub fn system_locale() -> String {
        #[cfg(windows)]
        {
            use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
            let mut buf = [0u16; 85];
            // SAFETY: the binding supplies the writable slice's length. A
            // language ID with default sort order is a valid LCID.
            let n = unsafe {
                LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut buf), 0)
            };
            if n > 1 && (n as usize) <= buf.len() {
                return String::from_utf16_lossy(&buf[..n as usize - 1]);
            }
        }
        "en-US".to_owned()
    }
    pub fn new(preference: &str, system_locale: &str) -> Result<Self, &'static str> {
        let exe = std::env::current_exe().ok();
        let dir = exe
            .as_deref()
            .and_then(Path::parent)
            .map(|p| p.join("locales"));
        Self::load(preference, system_locale, dir.as_deref())
    }

    pub fn load(
        preference: &str,
        system_locale: &str,
        dir: Option<&Path>,
    ) -> Result<Self, &'static str> {
        let mut data = DATA
            .get_or_init(|| Resources::read().map(Arc::new))
            .as_ref()
            .map_err(|_| "InvalidLocaleResources")?
            .clone();
        if let Some(path) = dir.filter(|p| p.is_dir()) {
            for (file, ar) in [("en-US.json", false), ("ar-SA.json", true)] {
                if let Some(overrides) = read_overlay(&path.join(file)) {
                    let owned = Arc::make_mut(&mut data);
                    let target = if ar { &mut owned.ar } else { &mut owned.en };
                    for (key, value) in overrides {
                        if let Some(original) = target.get_mut(&key)
                            && compatible(original, &value)
                        {
                            *original = value;
                        }
                    }
                }
            }
            if let Some(mut top) = read_overlay(&path.join("manifest.json"))
                && let Some(value) = top.remove("locales")
                && let Ok(rows) = serde_json::from_value::<Vec<LocaleManifestEntry>>(value)
                && rows.len() == data.manifest.len()
                && data.manifest.iter().all(|base| {
                    rows.iter()
                        .any(|r| r.tag == base.tag && r.direction == base.direction)
                })
            {
                Arc::make_mut(&mut data).manifest = rows;
            }
        }
        let preference = preference.trim();
        let request = if preference.is_empty() || preference.eq_ignore_ascii_case("system") {
            system_locale
        } else {
            preference
        };
        for candidate in locale_fallback_chain(request) {
            let tag = if candidate.eq_ignore_ascii_case("ar") {
                "ar-SA"
            } else {
                &candidate
            };
            if let Some(entry) = data
                .manifest
                .iter()
                .position(|e| e.tag.eq_ignore_ascii_case(tag) && e.tag != "en-GB")
            {
                let selected = &data.manifest[entry].tag;
                let partial = if matches!(selected.as_str(), "ar-SA" | "en-US") {
                    None
                } else {
                    static PARTIAL: OnceLock<Value> = OnceLock::new();
                    let all = PARTIAL.get_or_init(|| {
                        serde_json::from_str(include_str!("../../../locales/partial.json"))
                            .unwrap_or(Value::Null)
                    });
                    let mut labels = all
                        .get(selected)
                        .cloned()
                        .unwrap_or_else(|| Value::Object(Default::default()));
                    if let Some(overrides) =
                        dir.and_then(|d| read_overlay(&d.join(format!("{selected}.json"))))
                    {
                        for (key, value) in overrides {
                            if let Some(base) = data.en.get(&key)
                                && base.is_string()
                                && compatible(base, &value)
                            {
                                labels[key] = value;
                            }
                        }
                    }
                    Some(Arc::new(labels))
                };
                return Ok(Self {
                    resources: data,
                    entry,
                    partial,
                });
            }
        }
        Err("MissingFallbackLocale")
    }

    pub fn command_key(&self, variant: &str) -> Option<&str> {
        self.resources.commands.get(variant)?.as_str()
    }

    pub fn manifest(&self) -> &[LocaleManifestEntry] {
        &self.resources.manifest
    }

    fn render(&self, key: &str, count: Option<u64>, args: &[(&str, &str)]) -> Option<String> {
        let ar = self.resources.manifest[self.entry].tag == "ar-SA"
            && self.resources.ar.get(key).is_some();
        let value = if ar {
            &self.resources.ar
        } else if let Some(pack) = &self.partial
            && pack.get(key).is_some()
        {
            pack
        } else {
            &self.resources.en
        }
        .get(key)?;
        let count_string = count.map(|n| n.to_string());
        let get = |name: &str| {
            if name == "count" && count_string.is_some() {
                return count_string.as_deref();
            }
            args.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
        };
        let template = if value.is_object() {
            let n = get("count")?.parse().ok()?;
            let category = if ar {
                arabic_plural_category(n)
            } else {
                english_plural_category(n)
            };
            value.get(match category {
                PluralCategory::Zero => "zero",
                PluralCategory::One => "one",
                PluralCategory::Two => "two",
                PluralCategory::Few => "few",
                PluralCategory::Many => "many",
                PluralCategory::Other => "other",
            })?
        } else {
            value
        };
        let mut rest = template.as_str()?;
        if rest.is_empty() {
            return None;
        }
        let mut rendered = String::with_capacity(rest.len());
        while let Some((prefix, tail)) = rest.split_once('{') {
            let (name, suffix) = tail.split_once('}')?;
            rendered.push_str(prefix);
            rendered.push_str(&bidi_isolate(get(name)?));
            rest = suffix;
        }
        rendered.push_str(rest);
        Some(rendered)
    }

    fn resolve(&self, key: &str, count: Option<u64>, args: &[(&str, &str)]) -> String {
        self.render(key, count, args).unwrap_or_else(|| {
            // Diagnostics never include file names or search input.
            eprintln!("MissingLocalizationKey: {key}");
            format!("[{key}]")
        })
    }
}

impl LocalizationService for CatalogLocalization {
    fn active_locale(&self) -> &str {
        &self.resources.manifest[self.entry].tag
    }
    fn ui_direction(&self) -> UiDirection {
        self.resources.manifest[self.entry].direction
    }
    fn text(&self, key: &str) -> String {
        self.resolve(key, None, &[])
    }
    fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.resolve(key, None, args)
    }
    fn format_plural(&self, key: &str, count: u64, extra_args: &[(&str, &str)]) -> String {
        self.resolve(key, Some(count), extra_args)
    }
}
