use serde_json::Value;
use std::sync::OnceLock;

fn inventory() -> &'static [Value] {
    static INDEX: OnceLock<Vec<Value>> = OnceLock::new();
    INDEX.get_or_init(|| serde_json::from_str(include_str!("../../languages.json")).unwrap())
}

fn interpreter(first: &str) -> Option<&str> {
    let line = first.strip_prefix("#!")?;
    if line.len() > 256 {
        return None;
    }
    let mut words = line.split_ascii_whitespace();
    let mut bin = words.next()?.rsplit('/').next()?;
    if bin == "env" {
        bin = words.next()?;
        if bin == "-S" {
            bin = words.next()?;
        }
    }
    Some(bin)
}

// Proposed order. The input is the file name and first line, never the body.
fn detect(
    name: &str,
    first: &str,
    manual: Option<&str>,
    enabled: bool,
    large: bool,
) -> &'static str {
    let plain = "plaintext";
    if large || !enabled {
        return plain;
    }
    if let Some(choice) = manual {
        return inventory()
            .iter()
            .find(|l| l["id"] == choice)
            .and_then(|l| l["id"].as_str())
            .unwrap_or(plain);
    }
    let ext = name
        .rsplit_once('.')
        .map_or("", |(_, s)| s)
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "txt" | "h") {
        return plain;
    }
    for entry in inventory() {
        if entry["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == &ext)
        {
            return entry["id"].as_str().unwrap();
        }
    }
    if let Some(bin) = interpreter(first.trim_end_matches(['\r', '\n'])) {
        for entry in inventory() {
            if entry["interpreters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == bin)
            {
                return entry["id"].as_str().unwrap();
            }
        }
    }
    plain
}

#[test]
fn all_proposed_languages() {
    assert_eq!(inventory().len(), 17);
    let mut seen = std::collections::HashSet::new();
    for lang in inventory() {
        let id = lang["id"].as_str().unwrap();
        assert!(seen.insert(id));
        assert!(!lang["sample"].as_str().unwrap().is_empty());
        for ext in lang["extensions"].as_array().unwrap() {
            let name = format!("مجلد.ملف.{}", ext.as_str().unwrap().to_uppercase());
            assert_eq!(detect(&name, "", None, true, false), id);
            assert_eq!(
                detect(&name, "", Some("plaintext"), true, false),
                "plaintext"
            );
            assert_eq!(detect(&name, "", None, true, true), "plaintext");
            assert_eq!(detect(&name, "", None, false, false), "plaintext");
        }
        for bin in lang["interpreters"].as_array().unwrap() {
            let line = format!("#!/usr/bin/env -S {} -x\r\n", bin.as_str().unwrap());
            assert_eq!(detect("run", &line, None, true, false), id);
        }
        assert_eq!(detect("notes.unknown", "", Some(id), true, false), id);
    }
}

#[test]
fn ambiguous_and_plain_text() {
    let first = "#!/usr/bin/python3";
    for name in ["file.h", "file.TXT", "ملف.txt"] {
        assert_eq!(detect(name, first, None, true, false), "plaintext");
    }
    assert_eq!(detect("script", first, None, true, false), "python");
    assert_eq!(detect("script.rs", first, None, true, false), "rust");
    assert_eq!(
        detect("script", "#!/usr/bin/python3x", None, true, false),
        "plaintext"
    );
    assert_eq!(
        detect(
            "script",
            &format!("{first} {}", "x".repeat(256)),
            None,
            true,
            false
        ),
        "plaintext"
    );
    assert_eq!(detect("file.h", "", Some("cpp"), true, false), "cpp");
    assert_eq!(
        detect("file.txt", "# Heading", None, true, false),
        "plaintext"
    );
}
