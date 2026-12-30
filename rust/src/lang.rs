//! UI text in Turkish and English. The tables are exported from the Python app (tools/golden.py).

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

type Table = HashMap<String, String>;

static TR: LazyLock<Table> = LazyLock::new(|| parse(include_str!("../lang/tr.json")));
static EN: LazyLock<Table> = LazyLock::new(|| parse(include_str!("../lang/en.json")));
static ENGLISH: AtomicBool = AtomicBool::new(false);

fn parse(text: &str) -> Table {
    serde_json::from_str(text).expect("the string tables are part of the build")
}

pub fn table(lang: Lang) -> &'static Table {
    match lang {
        Lang::Tr => &TR,
        Lang::En => &EN,
    }
}

pub fn set_lang(lang: Lang) {
    ENGLISH.store(lang == Lang::En, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if ENGLISH.load(Ordering::Relaxed) { Lang::En } else { Lang::Tr }
}

/// Text in the current language, `{name}` filled in from args.
pub fn t(key: &str, args: &[(&str, &str)]) -> String {
    t_in(current(), key, args)
}

pub fn t_in(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let text = table(lang).get(key).filter(|s| !s.is_empty()).or_else(|| TR.get(key));
    let mut rest = text.map_or(key, String::as_str);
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
        Lang::En => text.to_uppercase(),
    }
}

/// Windows UI language Turkish -> Tr, otherwise En.
pub fn default_lang() -> Lang {
    // SAFETY: takes no arguments and only returns a number.
    let id = unsafe { GetUserDefaultUILanguage() };
    if id & 0x3FF == 0x1F { Lang::Tr } else { Lang::En }
}
