use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSetting {
    Auto,
    ZhCn,
    EnUs,
    JaJp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveLang {
    ZhCn,
    EnUs,
    JaJp,
}

impl LanguageSetting {
    pub fn resolve(self) -> ActiveLang {
        match self {
            LanguageSetting::ZhCn => ActiveLang::ZhCn,
            LanguageSetting::EnUs => ActiveLang::EnUs,
            LanguageSetting::JaJp => ActiveLang::JaJp,
            LanguageSetting::Auto => detect_system_language(),
        }
    }
}

#[cfg(windows)]
fn detect_system_language() -> ActiveLang {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if len > 0 {
        let locale = String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)])
            .to_lowercase();
        if locale.starts_with("zh") {
            return ActiveLang::ZhCn;
        }
        if locale.starts_with("ja") {
            return ActiveLang::JaJp;
        }
        return ActiveLang::EnUs;
    }
    ActiveLang::ZhCn
}

#[cfg(not(windows))]
fn detect_system_language() -> ActiveLang {
    if let Ok(lang) = std::env::var("LANG") {
        let low = lang.to_lowercase();
        if low.starts_with("zh") {
            return ActiveLang::ZhCn;
        }
        if low.starts_with("ja") {
            return ActiveLang::JaJp;
        }
    }
    ActiveLang::EnUs
}

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub lang: ActiveLang,
}

impl Strings {
    pub fn new(lang: ActiveLang) -> Self {
        Self { lang }
    }

    pub fn t(&self, zh: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            ActiveLang::ZhCn => zh,
            ActiveLang::EnUs => en,
            ActiveLang::JaJp => crate::i18n_ja::ja_lookup(en),
        }
    }

    pub fn is_zh(&self) -> bool {
        self.lang == ActiveLang::ZhCn
    }

    pub fn is_ja(&self) -> bool {
        self.lang == ActiveLang::JaJp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_setting_serde_roundtrip() {
        for (setting, expected_json) in [
            (LanguageSetting::Auto, "\"auto\""),
            (LanguageSetting::ZhCn, "\"zh_cn\""),
            (LanguageSetting::EnUs, "\"en_us\""),
            (LanguageSetting::JaJp, "\"ja_jp\""),
        ] {
            let json = serde_json::to_string(&setting).expect("serialize");
            assert_eq!(json, expected_json);
            let back: LanguageSetting = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, setting);
        }
    }

    #[test]
    fn japanese_lookup_translates_core_strings() {
        let ja = Strings::new(ActiveLang::JaJp);
        assert!(ja.is_ja());
        assert!(!ja.is_zh());
        assert_eq!(ja.t("实时变声", "Voice Changer"), "ボイスチェンジャー");
        assert_eq!(ja.t("音效板", "Soundpad"), "サウンドパッド");
        assert_eq!(ja.t("设置", "Settings"), "設定");
        assert_eq!(ja.t("界面语言", "Language"), "表示言語");
    }

    #[test]
    fn every_t_call_has_japanese_translation() {
        use std::collections::BTreeSet;
        use std::fs;
        use std::path::Path;
        use walkdir::WalkDir;

        fn parse_rust_str(bytes: &[u8], mut i: usize) -> Option<(String, usize)> {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b'"' {
                return None;
            }
            i += 1;
            let mut out = String::new();
            while i < bytes.len() {
                let b = bytes[i];
                if b == b'\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1];
                    match next {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        _ => {
                            out.push('\\');
                            out.push(next as char);
                        }
                    }
                    i += 2;
                } else if b == b'"' {
                    return Some((out, i + 1));
                } else {
                    let s = std::str::from_utf8(&bytes[i..]).ok()?;
                    let ch = s.chars().next()?;
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            None
        }

        let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let ja_src = fs::read_to_string(src_dir.join("i18n_ja.rs")).expect("read i18n_ja.rs");
        let mut ja_keys = BTreeSet::new();
        for line in ja_src.lines() {
            let trimmed = line.trim();
            if let Some((key, rest)) = parse_rust_str(trimmed.as_bytes(), 0) {
                if trimmed[rest..].trim_start().starts_with("=>") {
                    ja_keys.insert(key);
                }
            }
        }

        let mut missing = Vec::new();
        for entry in WalkDir::new(&src_dir).into_iter().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "i18n.rs" || name == "i18n_ja.rs" {
                continue;
            }
            let content = fs::read_to_string(path).expect("read rs");
            let bytes = content.as_bytes();
            let mut pos = 0;
            while let Some(rel) = content[pos..].find(".t(") {
                let call_start = pos + rel + 3;
                pos = call_start;
                let Some((_zh, after_zh)) = parse_rust_str(bytes, call_start) else {
                    continue;
                };
                let mut comma = after_zh;
                while comma < bytes.len() && bytes[comma].is_ascii_whitespace() {
                    comma += 1;
                }
                if comma >= bytes.len() || bytes[comma] != b',' {
                    continue;
                }
                let Some((en, _after_en)) = parse_rust_str(bytes, comma + 1) else {
                    continue;
                };
                if !ja_keys.contains(&en) {
                    missing.push(format!("{}: {:?}", path.display(), en));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Missing Japanese translations in src/i18n_ja.rs:\n{}",
            missing.join("\n")
        );
    }
}
