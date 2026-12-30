//! The languages: the same ones as WinRust. A translation is a file of words in `lang`, English counts for all others.
use std::path::PathBuf;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

pub struct Lang {
    pub code: &'static str,
    pub name: &'static str, // in itself
    id: u16,                // of Windows, without the country
    words: &'static str,
}

macro_rules! langs {
    ($($code:literal $name:literal $id:literal),* $(,)?) => {
        [$(Lang { code: $code, name: $name, id: $id, words: include_str!(concat!("lang/", $code, ".txt")) }),*]
    };
}

pub static ALL: [Lang; 15] = langs![
    "en" "English" 0x09,
    "pt" "Português" 0x16,
    "es" "Español" 0x0a,
    "zh" "简体中文" 0x04,
    "zh-TW" "繁體中文（台灣）" 0x00,
    "ru" "Русский" 0x19,
    "de" "Deutsch" 0x07,
    "fr" "Français" 0x0c,
    "ja" "日本語" 0x11,
    "ko" "한국어" 0x12,
    "tr" "Türkçe" 0x1f,
    "pl" "Polski" 0x15,
    "uk" "Українська" 0x22,
    "cs" "Čeština" 0x05,
    "ar" "العربية" 0x01,
];

impl Lang {
    /// A text by its name in the files.
    pub fn text(&self, key: &str) -> &'static str {
        self.words.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(" = ")).unwrap_or_default()
    }

    /// The settings file as it starts, with the defaults: a guide in sections.
    pub fn guide(&self) -> String {
        let names: String = ALL.iter().map(|l| format!("#   {:<10} {}\n", l.code, l.name)).collect();
        let mut out = include_str!("guide.ini").replace("{languages}\n", &names);
        for (key, text) in self.words.lines().filter_map(|l| l.split_once(" = ")) { out = out.replace(&format!("{{{key}}}"), text); }
        out
    }
}

/// The language of a code such as pt, pt-BR or zh_Hant.
pub fn parse(code: &str) -> Option<&'static Lang> {
    let code = code.trim_start_matches('\u{feff}').trim().to_lowercase().replace('_', "-");
    let taiwan = ["zh-tw", "zh-hk", "zh-mo", "zh-hant"].iter().any(|p| code.starts_with(p));
    let short = if taiwan { "zh-TW" } else { code.split('-').next()? };
    ALL.iter().find(|l| l.code == short)
}

/// The language of WinRust, which is that of Windows until another one is picked there.
pub fn auto() -> &'static Lang {
    let file = std::env::var_os("ProgramData").map(|d| PathBuf::from(d).join("WinRust").join("lang.txt"));
    match file.and_then(|f| std::fs::read_to_string(f).ok()) {
        Some(code) => parse(&code).unwrap_or(&ALL[0]),
        None => of_windows(unsafe { GetUserDefaultUILanguage() }),
    }
}

fn of_windows(id: u16) -> &'static Lang {
    if [0x0404, 0x0C04, 0x1404].contains(&id) { return parse("zh-TW").unwrap_or(&ALL[0]); }
    ALL.iter().find(|l| l.id == id & 0x3FF).unwrap_or(&ALL[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_every_text() {
        let keys = |l: &Lang| l.words.lines().map(|w| w.split_once(" = ").unwrap().0).collect::<Vec<_>>();
        for l in &ALL {
            assert_eq!(keys(l), keys(&ALL[0]), "{}", l.code);
            assert!(keys(l).iter().all(|k| !l.text(k).trim().is_empty()), "{}", l.code);
            assert!(!l.guide().contains(['{', '}']), "{}", l.code);
        }
    }

    #[test]
    fn a_code_or_windows_finds_its_language() {
        let code = |s| parse(s).map(|l| l.code);
        assert_eq!(["pt-BR", " zh_CN\r\n", "zh-Hant", "\u{feff}zh-TW", "DE"].map(code), [Some("pt"), Some("zh"), Some("zh-TW"), Some("zh-TW"), Some("de")]);
        assert_eq!([code("auto"), code("it"), code("")], [None; 3]);
        assert_eq!([0x0409, 0x0416, 0x0816, 0x0404, 0x0804, 0x0410].map(|id| of_windows(id).code), ["en", "pt", "pt", "zh-TW", "zh", "en"]);
    }
}
