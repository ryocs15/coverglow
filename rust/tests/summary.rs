use chrono::NaiveDate;
use coverglow::lang::Lang;
use coverglow::stats::Day;
use coverglow::summary::{Days, Period, Summary, last_year_today, since, streaks, summary};
use serde_json::{Value, json};
use std::sync::LazyLock;
use std::time::Instant;

static GOLDEN: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("golden/summary.json")).unwrap());

fn days(name: &str) -> Days {
    serde_json::from_value(GOLDEN[name].clone()).unwrap()
}

fn data(case: &Value) -> (Days, Days, NaiveDate) {
    let (live, imported) = match case["data"].as_str().unwrap() {
        "both" => (days("live"), days("imported")),
        "live" => (days("live"), Days::new()),
        _ => (Days::new(), Days::new()),
    };
    (live, imported, case["today"].as_str().unwrap().parse().unwrap())
}

fn as_python(s: Summary) -> Value {
    let bars: Vec<_> = s.bars.iter().map(|b| json!([b.label, b.seconds, b.opens.map(Period::to_config), b.now])).collect();
    json!({"tiles": s.tiles, "top_a": s.top_artists, "top_t": s.top_tracks, "title": s.title,
           "up": s.up.map(Period::to_config), "grid": s.grid, "bars": bars})
}

#[test]
fn summaries_match_python() {
    for case in GOLDEN["cases"].as_array().unwrap() {
        let (live, imported, today) = data(case);
        for sum in case["sums"].as_array().unwrap() {
            let name = sum[0].as_str().unwrap();
            let period = Period::from_config(name);
            assert_eq!(period.to_config(), name);
            let lang = if sum[1] == "en" { Lang::En } else { Lang::Tr };
            let got = as_python(summary(&live, &imported, period, today, lang));
            for (key, want) in sum[2].as_object().unwrap() {
                assert_eq!(&got[key], want, "{today} {} {name} {key}", case["data"]);
            }
        }
    }
}

#[test]
fn streaks_and_memories_match_python() {
    for case in GOLDEN["cases"].as_array().unwrap() {
        let (live, imported, today) = data(case);
        assert_eq!(json!(streaks(&live, &imported, today)), case["streaks"], "{today}");
        assert_eq!(json!(last_year_today(&live, &imported, today)), case["last_year"], "{today}");
        let artists = ["A", "D, E", "nobody"].map(|a| since(&live, &imported, a, Lang::En));
        assert_eq!(json!(artists), case["since"]);
    }
}

#[test]
fn odd_settings_and_dates_do_no_harm() {
    for odd in ["", "y", "y12", "m2025", "m2025-13", "m2025-0", "ş", "8", "y99999999999"] {
        assert_eq!(Period::from_config(odd), Period::Week, "{odd}");
    }
    let mut live = days("live");
    let odd = Day { sec: 90.0, hours: [("25".to_string(), 5.0), ("x".to_string(), 1.0)].into(), ..Day::default() };
    live.insert("not a date ş".into(), odd.clone());
    live.insert("2026-02-30".into(), odd);
    let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    for p in ["7", "30", "365", "all", "y2030", "m2030-01"] {
        summary(&live, &Days::new(), Period::from_config(p), today, Lang::En);
    }
    streaks(&live, &Days::new(), today);
}

#[test]
fn a_summary_is_quick() {
    let one = days("imported").values().next().unwrap().clone();
    let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    let day = |i: i64| {
        let mut d = one.clone();
        d.tracks = (0..40).map(|t| (format!("T{}\tA{t}", (t * i) % 3000), t as f64)).collect();
        ((today - chrono::Days::new(i as u64)).format("%Y-%m-%d").to_string(), d)
    };
    let imported: Days = (0..3650).map(day).collect();
    let start = Instant::now();
    summary(&Days::new(), &imported, Period::All, today, Lang::En);
    let took = start.elapsed().as_millis();
    println!("{took} ms");
    assert!(took < 100, "{took} ms");
}
