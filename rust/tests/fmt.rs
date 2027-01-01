use coverglow::fmt::{fmt_percent, fmt_dur, fmt_int, fmt_time, time_ago};
use coverglow::lang::{Lang, t_in};
use serde_json::Value;

#[test]
fn thousands_separator_follows_the_language() {
    assert_eq!(fmt_dur(6170.0 * 3600.0, Lang::En), "6,170h");
    assert_eq!(fmt_dur(6170.0 * 3600.0, Lang::Tr), "6.170 sa");
    assert_eq!((fmt_int(6170, Lang::Es), fmt_int(6170, Lang::Pl)), ("6.170".into(), "6\u{A0}170".into()));
}

#[test]
fn the_percent_sign_follows_the_language() {
    assert_eq!((fmt_percent(80, Lang::En), fmt_percent(80, Lang::Tr)), ("80%".into(), "%80".into()));
    assert_eq!((fmt_percent(80, Lang::Es), fmt_percent(80, Lang::Pl)), ("80%".into(), "80%".into()));
}

#[test]
fn fmt_matches_python() {
    let g: Value = serde_json::from_str(include_str!("golden/fmt.json")).unwrap();
    for (name, lang) in [("tr", Lang::Tr), ("en", Lang::En)] {
        for (func, cases) in g[name].as_object().unwrap() {
            for case in cases.as_array().unwrap() {
                let n = case[0].as_i64().unwrap();
                let got = match func.as_str() {
                    "fmt_int" => fmt_int(n, lang),
                    "fmt_dur" => fmt_dur(n as f64, lang),
                    _ => fmt_time(n as f64),
                };
                assert_eq!(got, case[1].as_str().unwrap(), "{func}({n}) {name}");
            }
        }
    }
    assert_eq!(fmt_int(-1234567, Lang::En), "-1,234,567");
    assert_eq!(fmt_time(-3.0), "0:00");
}

#[test]
fn time_ago_picks_the_unit() {
    for (sec, key, n) in [(-5.0, "ago_now", ""), (59.9, "ago_now", ""), (60.0, "ago_min", "1"),
                          (7199.0, "ago_hour", "1"), (86400.0 * 3.5, "ago_day", "3")] {
        assert_eq!(time_ago(1e9 - sec, 1e9, Lang::En), t_in(Lang::En, key, &[("n", n)]), "{sec}");
    }
}
