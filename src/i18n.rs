use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguageSetting {
    Auto,
    ZhCn,
    EnUs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveLang {
    ZhCn,
    EnUs,
}

impl LanguageSetting {
    pub fn resolve(self) -> ActiveLang {
        match self {
            LanguageSetting::ZhCn => ActiveLang::ZhCn,
            LanguageSetting::EnUs => ActiveLang::EnUs,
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
        return ActiveLang::EnUs;
    }
    ActiveLang::ZhCn
}

#[cfg(not(windows))]
fn detect_system_language() -> ActiveLang {
    if let Ok(lang) = std::env::var("LANG") {
        if lang.to_lowercase().starts_with("zh") {
            return ActiveLang::ZhCn;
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
        }
    }

    pub fn is_zh(&self) -> bool {
        self.lang == ActiveLang::ZhCn
    }
}
