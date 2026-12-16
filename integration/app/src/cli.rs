//! Command-line argument parsing for `RustyNotepad.exe` (`N-04` & `contracts/settings.md`).
//! Preserves arbitrary `OsString` paths including Arabic characters, spaces, and `\\?\` prefixes.

use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchArgs {
    pub profile_dir: Option<PathBuf>,
    pub perf_log: Option<PathBuf>,
    pub language_override: Option<String>,
    pub force_new_window: bool,
    pub smoke_only: bool,
    pub files: Vec<PathBuf>,
}

impl LaunchArgs {
    pub fn parse<I>(args: I) -> Self
    where
        I: IntoIterator<Item = OsString>,
    {
        let mut iter = args.into_iter().skip(1);
        let mut out = Self::default();
        let mut positional_only = false;

        while let Some(arg) = iter.next() {
            if !positional_only && let Some(s) = arg.to_str() {
                match s {
                    "--" => {
                        positional_only = true;
                        continue;
                    }
                    "--profile-dir" => {
                        if let Some(val) = iter.next() {
                            out.profile_dir = Some(PathBuf::from(val));
                        }
                        continue;
                    }
                    "--perf-log" => {
                        if let Some(val) = iter.next() {
                            out.perf_log = Some(PathBuf::from(val));
                        }
                        continue;
                    }
                    "--lang" => {
                        if let Some(val) = iter.next() {
                            out.language_override = Some(val.to_string_lossy().into_owned());
                        }
                        continue;
                    }
                    "--new-window" => {
                        out.force_new_window = true;
                        continue;
                    }
                    "--smoke" => {
                        out.smoke_only = true;
                        continue;
                    }
                    _ if s.starts_with("--profile-dir=") => {
                        out.profile_dir = Some(PathBuf::from(&s["--profile-dir=".len()..]));
                        continue;
                    }
                    _ if s.starts_with("--perf-log=") => {
                        out.perf_log = Some(PathBuf::from(&s["--perf-log=".len()..]));
                        continue;
                    }
                    _ if s.starts_with("--lang=") => {
                        out.language_override = Some(s["--lang=".len()..].to_owned());
                        continue;
                    }
                    _ => {}
                }
            }
            out.files.push(PathBuf::from(arg));
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arabic_paths_with_spaces_and_flags() {
        let raw = [
            "RustyNotepad.exe",
            "--profile-dir",
            r"C:\Temp\ملف تعريف",
            "--lang=ar-SA",
            "--new-window",
            r"C:\Temp\مجلد تجريبي عربي\ملف اختبار بمسافات.txt",
            "--",
            "--literal-filename.txt",
        ]
        .into_iter()
        .map(OsString::from);

        let parsed = LaunchArgs::parse(raw);
        assert_eq!(
            parsed.profile_dir,
            Some(PathBuf::from(r"C:\Temp\ملف تعريف"))
        );
        assert_eq!(parsed.language_override.as_deref(), Some("ar-SA"));
        assert!(parsed.force_new_window);
        assert_eq!(
            parsed.files,
            vec![
                PathBuf::from(r"C:\Temp\مجلد تجريبي عربي\ملف اختبار بمسافات.txt"),
                PathBuf::from("--literal-filename.txt"),
            ]
        );
    }
}
