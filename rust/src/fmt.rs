//! Numbers and times as shown on screen.

use crate::lang::{Lang, t_in};
use std::fmt::Display;

/// 1234567 -> "1,234,567" (English) / "1.234.567" (Turkish).
pub fn fmt_int(n: i64, lang: Lang) -> String {
    let sep = match lang {
        Lang::En => ',',
        Lang::Pl => '\u{A0}',
        Lang::Tr | Lang::Es => '.',
    };
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

/// 80 -> "80%", in Turkish "%80".
pub fn fmt_percent(n: impl Display, lang: Lang) -> String {
    if lang == Lang::Tr { format!("%{n}") } else { format!("{n}%") }
}

/// 3.5 -> "3.5" (English) / "3,5" (the others).
pub fn fmt_decimal(text: String, lang: Lang) -> String {
    if lang == Lang::En { text } else { text.replace('.', ",") }
}

pub fn fmt_dur(sec: f64, lang: Lang) -> String {
    let m = (sec / 60.0).floor() as i64;
    let (hours, minutes) = ((m / 60).to_string(), (m % 60).to_string());
    if m >= 6000 {
        // over 100 hours: hours only
        t_in(lang, "dur_h", &[("h", &fmt_int(m / 60, lang))])
    } else if m < 60 {
        t_in(lang, "dur_min", &[("m", &m.to_string())])
    } else {
        t_in(lang, "dur_hm", &[("h", &hours), ("m", &minutes)])
    }
}

pub fn fmt_time(sec: f64) -> String {
    let sec = sec.max(0.0) as u64;
    let (h, m, s) = (sec / 3600, sec % 3600 / 60, sec % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// How long ago `ts` was; both times in seconds since 1970.
pub fn time_ago(ts: f64, now: f64, lang: Lang) -> String {
    let sec = (now - ts).max(0.0) as u64;
    let (key, n) = match sec {
        0..60 => return t_in(lang, "ago_now", &[]),
        60..3600 => ("ago_min", sec / 60),
        3600..86400 => ("ago_hour", sec / 3600),
        _ => ("ago_day", sec / 86400),
    };
    t_in(lang, key, &[("n", &n.to_string())])
}
