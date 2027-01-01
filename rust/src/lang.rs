//! UI text in every language. A new one: a value of `Lang`, its row in `ALL` and lang/<code>.json.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
    Es,
    Pl,
}

impl Lang {
    /// In the order of the menu, which is also that of the values.
    pub const ALL: [Lang; 4] = [Lang::Tr, Lang::En, Lang::Es, Lang::Pl];

    /// As in config.json, its own name and Windows' number for it.
    fn row(self) -> (&'static str, &'static str, u16) {
        match self {
            Lang::Tr => ("tr", "Türkçe", 0x1F),
            Lang::En => ("en", "English", 0x09),
            Lang::Es => ("es", "Español", 0x0A),
            Lang::Pl => ("pl", "Polski", 0x15),
        }
    }

    pub fn code(self) -> &'static str {
        self.row().0
    }

    pub fn name(self) -> &'static str {
        self.row().1
    }

    /// English if there is no such language.
    pub fn from_code(code: &str) -> Lang {
        Lang::ALL.into_iter().find(|l| l.code() == code).unwrap_or(Lang::En)
    }

    /// For a language number of Windows; the country in its upper bits doesn't matter.
    pub fn from_windows(id: u16) -> Lang {
        Lang::ALL.into_iter().find(|l| l.row().2 == id & 0x3FF).unwrap_or(Lang::En)
    }
}

type Table = HashMap<String, String>;

static TABLES: LazyLock<[Table; 4]> = LazyLock::new(|| {
    [include_str!("../lang/tr.json"), include_str!("../lang/en.json"), include_str!("../lang/es.json"), include_str!("../lang/pl.json")]
        .map(parse)
});
static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn parse(text: &str) -> Table {
    serde_json::from_str(text).expect("the string tables are part of the build")
}

pub fn table(lang: Lang) -> &'static Table {
    &TABLES[lang as usize]
}

pub fn set_lang(lang: Lang) {
    CURRENT.store(lang as usize, Ordering::Relaxed);
}

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed)]
}

/// Text in the current language, `{name}` filled in from args.
pub fn t(key: &str, args: &[(&str, &str)]) -> String {
    t_in(current(), key, args)
}

pub fn t_in(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let mut rest = table(lang).get(key).map_or(key, String::as_str);
    // one pass, so a value that itself contains "{...}" is left alone
    let mut out = String::with_capacity(rest.len());
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else { break };
        let name = &rest[start + 1..start + len];
        out.push_str(&rest[..start]);
        match args.iter().find(|(k, _)| *k == name) {
            Some((_, value)) => out.push_str(value),
            None => out.push_str(&rest[start..=start + len]),
        }
        rest = &rest[start + len + 1..];
    }
    out + rest
}

/// In capital letters; the Turkish i keeps its dot.
pub fn upper(lang: Lang, text: &str) -> String {
    match lang {
        Lang::Tr => text.replace('i', "İ").to_uppercase(),
        _ => text.to_uppercase(),
    }
}

/// The display language of Windows.
pub fn default_lang() -> Lang {
    // SAFETY: takes no arguments and only returns a number.
    Lang::from_windows(unsafe { GetUserDefaultUILanguage() })
}
