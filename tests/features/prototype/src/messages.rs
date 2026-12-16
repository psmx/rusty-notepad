use serde_json::Value;

#[derive(Debug, PartialEq)]
pub enum Error {
    MissingKey,
    MissingArgument,
    InvalidTemplate,
    InvalidCount,
}

pub struct Catalog {
    en: Value,
    ar: Value,
}
fn plural(ar: bool, n: u64) -> &'static str {
    match (ar, n) {
        (true, 0) => "zero",
        (_, 1) => "one",
        (true, 2) => "two",
        (true, _) if (3..=10).contains(&(n % 100)) => "few",
        (true, _) if (11..=99).contains(&(n % 100)) => "many",
        _ => "other",
    }
}

impl Catalog {
    pub fn bundled() -> Result<Self, serde_json::Error> {
        Ok(Self {
            en: serde_json::from_str(include_str!("../../../../locales/en-US.json"))?,
            ar: serde_json::from_str(include_str!("../../../../locales/ar-SA.json"))?,
        })
    }
    /// The host resolves the Windows UI language when no override was selected.
    pub fn render(
        &self,
        manual: Option<&str>,
        system: &str,
        key: &str,
        args: &[(&str, &str)],
    ) -> Result<String, Error> {
        let selected = manual
            .filter(|s| !s.eq_ignore_ascii_case("system"))
            .unwrap_or(system);
        let ar = selected
            .split('-')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("ar"))
            && self.ar.get(key).is_some();
        let value = if ar { &self.ar } else { &self.en }
            .get(key)
            .ok_or(Error::MissingKey)?;
        let argument = |name: &str| {
            args.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| *v)
                .ok_or(Error::MissingArgument)
        };
        let text = if value.is_object() {
            let n = argument("count")?
                .parse()
                .map_err(|_| Error::InvalidCount)?;
            &value[plural(ar, n)]
        } else {
            value
        };
        let mut rest = text.as_str().ok_or(Error::InvalidTemplate)?;
        let mut result = String::with_capacity(rest.len());
        while let Some((prefix, tail)) = rest.split_once('{') {
            let (name, suffix) = tail.split_once('}').ok_or(Error::InvalidTemplate)?;
            result.push_str(prefix);
            result.push('\u{2068}');
            result.push_str(argument(name)?);
            result.push('\u{2069}');
            rest = suffix;
        }
        result.push_str(rest);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_and_isolation() {
        let mut c = Catalog::bundled().unwrap();
        for lang in [None, Some("System"), Some("AR-jo")] {
            assert_eq!(
                c.render(
                    lang,
                    "ar-SA",
                    "status.line_col",
                    &[("col", "8"), ("line", "2")]
                )
                .unwrap(),
                "السطر \u{2068}2\u{2069}، العمود \u{2068}8\u{2069}"
            );
        }
        assert_eq!(
            c.render(Some("en-GB"), "ar-SA", "menu.file", &[]).unwrap(),
            "File"
        );
        assert_eq!(c.render(None, "fr-FR", "menu.file", &[]).unwrap(), "File");
        c.ar.as_object_mut().unwrap().remove("menu.file");
        assert_eq!(c.render(None, "ar-SA", "menu.file", &[]).unwrap(), "File");
        assert_eq!(c.render(None, "ar", "bad.key", &[]), Err(Error::MissingKey));
        assert_eq!(
            c.render(None, "ar", "status.zoom", &[]),
            Err(Error::MissingArgument)
        );
        assert_eq!(
            c.render(
                None,
                "ar",
                "a11y.tab.close_button",
                &[("file", "{name}.txt")]
            )
            .unwrap(),
            "إغلاق \u{2068}{name}.txt\u{2069}"
        );
    }
    #[test]
    fn counts() {
        let c = Catalog::bundled().unwrap();
        for (n, category) in [
            (0, "zero"),
            (1, "one"),
            (2, "two"),
            (3, "few"),
            (10, "few"),
            (11, "many"),
            (99, "many"),
            (100, "other"),
            (102, "other"),
            (103, "few"),
            (111, "many"),
        ] {
            assert_eq!(plural(true, n), category);
            for key in [
                "status.char_count",
                "search.result.count",
                "dialog.unsaved_close.count",
            ] {
                assert!(
                    !c.render(None, "ar", key, &[("count", &n.to_string())])
                        .unwrap()
                        .is_empty()
                );
            }
        }
        assert_eq!(
            c.render(None, "en", "status.char_count", &[("count", "1")])
                .unwrap(),
            "\u{2068}1\u{2069} character"
        );
        assert_eq!(
            c.render(None, "ar", "status.char_count", &[("count", "-1")]),
            Err(Error::InvalidCount)
        );
    }
}
