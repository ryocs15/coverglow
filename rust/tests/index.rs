use coverglow::index::{Found, Index, norm};
use coverglow::summary::{Days, year_data};
use serde_json::{Value, json};
use std::sync::LazyLock;

static GOLDEN: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("golden/index.json")).unwrap());

fn days(name: &str) -> Days {
    serde_json::from_value(GOLDEN[name].clone()).unwrap()
}

/// Equal but for the last digits: Python adds the days in any order.
fn near(got: &Value, want: &Value) -> bool {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| near(a, b))),
        _ => got == want,
    }
}

#[test]
fn norm_matches_python() {
    for case in GOLDEN["norm"].as_array().unwrap() {
        assert_eq!(norm(case[0].as_str().unwrap()), case[1].as_str().unwrap(), "{case}");
    }
}

#[test]
fn the_search_matches_python() {
    let index = Index::new(&days("live"), &days("imported"));
    for case in GOLDEN["searches"].as_array().unwrap() {
        let got: Vec<Value> = index.search(case[0].as_str().unwrap()).iter().map(|(found, t)| {
            let (kind, key) = match found {
                Found::Artist(a) => ("artist", a.to_string()),
                Found::Song { title, artist } => ("track", format!("{title}\t{artist}")),
            };
            let totals = json!({"sec": t.sec, "plays": t.plays, "days": t.days, "first": t.first, "last": t.last, "years": t.years,
                "norm": norm(&key.replace('\t', " "))});
            json!([kind, key, totals])
        }).collect();
        assert!(near(&json!(got), &case[1]), "{}: {} hits, Python {}", case[0], got.len(), case[1].as_array().unwrap().len());
    }
    assert!(GOLDEN["searches"][4][1].as_array().unwrap().len() >= 150); // the limit was reached
}

#[test]
fn a_song_is_found_under_another_artist_spelling() {
    let mut live = Days::new();
    let day = json!({"sec": 9.0, "tracks": {"T\tA": 5.0, "T\tB": 4.0}});
    live.insert("2026-01-01".into(), serde_json::from_value(day).unwrap());
    let index = Index::new(&live, &Days::new());
    let sec = |title, artist| index.song(title, artist).map(|t| t.sec);
    assert_eq!((sec("T", "B, C"), sec("T", "a"), sec("t", "A")), (Some(4.0), Some(5.0), None));
    assert_eq!(index.song("T", "A").unwrap().best_year(), Some("2026"));
}

#[test]
fn year_data_matches_python() {
    let (live, imported) = (days("live"), days("imported"));
    for (year, want) in GOLDEN["years"].as_object().unwrap() {
        let d = year_data(&live, &imported, year.parse().unwrap());
        let got = json!({"total": d.total, "plays": d.plays, "months": d.months, "wdays": d.weekdays, "hours": d.hours, "streak": d.streak,
            "artists": d.artists, "tracks": d.songs});
        assert!(near(&got, want), "{year}: {got}\n{want}");
    }
}

/// Ten years with 60 different songs a day.
#[test]
#[ignore = "measures"]
fn how_long_a_large_history_takes() {
    let days: Days = (0..3650)
        .map(|d| {
            let date = chrono::NaiveDate::from_ymd_opt(2015, 1, 1).unwrap() + chrono::Days::new(d);
            let tracks: serde_json::Map<_, _> = (0..60).map(|i| (format!("Song {}\tArtist {}", (d * 7 + i * 131) % 20000, i % 50), json!(200.0))).collect();
            (date.to_string(), serde_json::from_value(json!({"tracks": tracks})).unwrap())
        })
        .collect();
    let none = Days::new();
    let at = std::time::Instant::now();
    let index = Index::new(&days, &none);
    let made = at.elapsed();
    let n = index.search("song").len();
    println!("index {made:?}, search {:?}, {n} rows", at.elapsed() - made);
}
