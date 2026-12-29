//! The numbers of the Stats tab, from the live stats and the imported history.

use crate::fmt::{fmt_dur, fmt_int};
use crate::lang::{Lang, t_in};
use crate::stats::{Day, stat_get};
use chrono::{Datelike, Days as DayCount, NaiveDate};
use indexmap::IndexMap;
use std::collections::BTreeSet;

/// By date, "2026-01-31".
pub type Days = IndexMap<String, Day>;

/// What the tab shows; the setting's text in brackets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    /// The last 7 days (7).
    Week,
    /// The last 30 days (30).
    Month,
    /// The last 12 months (365).
    TwelveMonths,
    All,
    /// One year (y2025).
    Year(i32),
    /// One month (m2025-03).
    OneMonth(i32, u32),
}

impl Period {
    pub fn from_config(name: &str) -> Period {
        let year = |y: &str| y.parse().ok().filter(|y| (1000..=9999).contains(y));
        let opened = || match name.split_at_checked(1)? {
            ("y", y) => Some(Period::Year(year(y)?)),
            ("m", rest) => {
                let (y, m) = rest.split_once('-')?;
                Some(Period::OneMonth(year(y)?, m.parse().ok().filter(|m| (1..=12).contains(m))?))
            }
            _ => None,
        };
        match name {
            "30" => Period::Month,
            "365" => Period::TwelveMonths,
            "all" => Period::All,
            _ => opened().unwrap_or(Period::Week),
        }
    }

    pub fn to_config(self) -> String {
        match self {
            Period::Week => "7".into(),
            Period::Month => "30".into(),
            Period::TwelveMonths => "365".into(),
            Period::All => "all".into(),
            Period::Year(y) => format!("y{y}"),
            Period::OneMonth(y, m) => format!("m{y}-{m:02}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub label: String,
    pub seconds: f64,
    /// What a click opens.
    pub opens: Option<Period>,
    /// Today is in it.
    pub now: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Value and label of the three boxes.
    pub tiles: [(String, String); 3],
    pub top_artists: Vec<(String, f64)>,
    /// Title, artist, seconds.
    pub top_tracks: Vec<(String, String, f64)>,
    /// Name of an opened year or month, and what is one level above it.
    pub title: Option<String>,
    pub up: Option<Period>,
    /// Seconds by weekday (Monday first) and hour.
    pub grid: Vec<f64>,
    pub bars: Vec<Bar>,
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn date(key: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(key, "%Y-%m-%d").ok()
}

/// A word of a text with several, like "Mon Tue Wed".
fn word(lang: Lang, key: &str, i: u32) -> String {
    t_in(lang, key, &[]).split_whitespace().nth(i as usize).unwrap_or("").into()
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap_or_default()
}

fn month_after(y: i32, m: u32) -> (i32, u32) {
    if m == 12 { (y + 1, 1) } else { (y, m + 1) }
}

/// The most listened first; equal ones stay in their order.
fn top<T>(mut all: Vec<(T, f64)>, most: usize) -> Vec<(T, f64)> {
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(most);
    all
}

pub fn summary(live: &Days, imported: &Days, period: Period, today: NaiveDate, lang: Lang) -> Summary {
    let back = |days| today - DayCount::new(days);
    let (start, end) = match period {
        Period::Week => (back(6), today),
        Period::Month => (back(29), today),
        Period::TwelveMonths => {
            let (y, m) = month_after(today.year() - 1, today.month());
            (day(y, m, 1), today)
        }
        Period::Year(y) => (day(y, 1, 1), today.min(day(y, 12, 31))),
        Period::OneMonth(y, m) => {
            let (ny, nm) = month_after(y, m);
            (day(y, m, 1), today.min(day(ny, nm, 1) - DayCount::new(1)))
        }
        Period::All => (imported.keys().chain(live.keys()).filter_map(|k| date(k)).min().unwrap_or(today), today),
    };
    let ndays = (end - start).num_days() + 1;

    // the chart: key (a part of the date), label, what a click opens
    let mut bars: Vec<(String, String, Option<Period>)> = Vec::new();
    match period {
        Period::Week | Period::Month | Period::OneMonth(..) => {
            for (i, d) in start.iter_days().take(ndays.max(0) as usize).enumerate() {
                let shown = match period {
                    Period::Week => word(lang, "days", d.weekday().num_days_from_monday()),
                    Period::Month if (29 - i).is_multiple_of(7) => d.day().to_string(),
                    Period::OneMonth(..) if d.day() % 7 == 1 => d.day().to_string(),
                    _ => String::new(),
                };
                bars.push((iso(d), shown, None));
            }
        }
        Period::TwelveMonths | Period::Year(_) => {
            let (mut y, mut m) = (start.year(), start.month());
            for _ in 0..if period == Period::TwelveMonths { 12 } else { end.month() } {
                bars.push((format!("{y:04}-{m:02}"), word(lang, "months", m - 1), Some(Period::OneMonth(y, m))));
                (y, m) = month_after(y, m);
            }
        }
        Period::All => {
            let few = today.year() - start.year() < 7;
            for y in start.year()..=today.year() {
                let label = if few { y.to_string() } else { format!("'{:02}", y % 100) };
                bars.push((y.to_string(), label, Some(Period::Year(y))));
            }
        }
    }

    let (first, last) = (iso(start), iso(end));
    let within = |k: &&String| (first.as_str()..=last.as_str()).contains(&k.as_str());
    let old = imported.keys().filter(within).filter(|k| !live.contains_key(*k));
    let key_len = bars.first().map_or(0, |b| b.0.len());
    let mut seconds: IndexMap<&str, f64> = bars.iter().map(|b| (b.0.as_str(), 0.0)).collect();
    let (mut total, mut plays) = (0.0, 0);
    let (mut artists, mut tracks): (IndexMap<&str, f64>, IndexMap<&str, f64>) = Default::default();
    let mut grid = vec![0.0; 7 * 24];
    for key in old.chain(live.keys().filter(within)) {
        let Some(d) = stat_get(live, imported, key) else { continue };
        total += d.sec;
        plays += d.plays;
        if let Some(sum) = key.get(..key_len).and_then(|k| seconds.get_mut(k)) {
            *sum += d.sec;
        }
        for (name, sec) in &d.artists {
            *artists.entry(name).or_default() += sec;
        }
        for (name, sec) in &d.tracks {
            *tracks.entry(name).or_default() += sec;
        }
        if let Some(date) = date(key) {
            let row = date.weekday().num_days_from_monday() as usize * 24;
            for (hour, sec) in &d.hours {
                if let Some(hour) = hour.parse().ok().filter(|h: &usize| *h < 24) {
                    grid[row + hour] += sec;
                }
            }
        }
    }

    let label = |key: &str| t_in(lang, key, &[]);
    let tiles = if period == Period::Week {
        let d = stat_get(live, imported, &last);
        [
            (fmt_dur(d.map_or(0.0, |d| d.sec), lang), label("st_today")),
            (fmt_dur(total, lang), label("st_week")),
            (d.map_or(0, |d| d.plays).to_string(), label("st_songs")),
        ]
    } else {
        let third = if period == Period::All {
            // all time: days in a row instead of the average
            let (now, best) = streaks(live, imported, today);
            (t_in(lang, "st_streak_v", &[("n", &now.to_string())]), t_in(lang, "st_streak", &[("n", &best.to_string())]))
        } else {
            (fmt_dur(total / ndays.max(1) as f64, lang), label("st_avg"))
        };
        [(fmt_dur(total, lang), label("st_total")), (fmt_int(plays as i64, lang), label("st_plays")), third]
    };
    let (title, up) = match period {
        Period::Year(y) => (Some(y.to_string()), Some(Period::All)),
        Period::OneMonth(y, m) => (Some(format!("{} {y}", word(lang, "months", m - 1))), Some(Period::Year(y))),
        _ => (None, None),
    };
    let track = |(key, sec): (&str, f64)| {
        let mut parts = key.split('\t').map(String::from);
        (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), sec)
    };
    let now = iso(today);
    let bar = |(key, label, opens): &(String, String, Option<Period>)| Bar {
        label: label.clone(),
        seconds: seconds[key.as_str()],
        opens: *opens,
        now: now.starts_with(key.as_str()),
    };
    Summary {
        tiles,
        top_artists: top(artists.into_iter().collect(), 3).into_iter().map(|(a, sec)| (a.into(), sec)).collect(),
        top_tracks: top(tracks.into_iter().collect(), 3).into_iter().map(track).collect(),
        title,
        up,
        bars: bars.iter().map(bar).collect(),
        grid,
    }
}

/// Days in a row with at least a minute of music: now, and the most ever.
pub fn streaks(live: &Days, imported: &Days, today: NaiveDate) -> (u32, u32) {
    let heard = |k: &&String| stat_get(live, imported, k).is_some_and(|d| d.sec >= 60.0);
    let mut days: Vec<_> = imported.keys().chain(live.keys()).filter(heard).filter_map(|k| date(k)).collect();
    days.sort();
    days.dedup();
    let (mut run, mut best, mut before) = (0, 0, None);
    for d in days {
        run = if before.is_some_and(|b: NaiveDate| b.succ_opt() == Some(d)) { run + 1 } else { 1 };
        best = best.max(run);
        before = Some(d);
    }
    // it goes on if there was music today or yesterday
    let goes_on = before.is_some_and(|b| (today - b).num_days() <= 1);
    (if goes_on { run } else { 0 }, best)
}

/// Everything the yearly recap shows.
#[derive(Clone, Debug, PartialEq)]
pub struct YearData {
    pub total: f64,
    pub plays: u64,
    pub months: [f64; 12],
    /// Monday first.
    pub weekdays: [f64; 7],
    pub hours: [f64; 24],
    /// Most days in a row with music.
    pub streak: u32,
    /// The five most heard.
    pub artists: Vec<(String, f64)>,
    /// "title\tartist"
    pub songs: Vec<(String, f64)>,
}

pub fn year_data(live: &Days, imported: &Days, year: i32) -> YearData {
    let all: BTreeSet<&String> = live.keys().chain(imported.keys()).collect();
    let days: Vec<_> = all.into_iter().filter_map(|k| Some((date(k)?, stat_get(live, imported, k)?))).filter(|(d, _)| d.year() == year).collect();
    let (mut months, mut weekdays, mut hours) = ([0.0; 12], [0.0; 7], [0.0; 24]);
    let (mut artists, mut songs) = (IndexMap::new(), IndexMap::new());
    for (date, d) in &days {
        months[date.month0() as usize] += d.sec;
        weekdays[date.weekday().num_days_from_monday() as usize] += d.sec;
        for (h, sec) in &d.hours {
            if let Some(hour) = h.parse::<usize>().ok().and_then(|h| hours.get_mut(h)) {
                *hour += sec;
            }
        }
        for (names, sums) in [(&d.artists, &mut artists), (&d.tracks, &mut songs)] {
            for (name, sec) in names {
                *sums.entry(name.clone()).or_insert(0.0) += sec;
            }
        }
    }
    let only = days.iter().map(|(date, d)| (iso(*date), (*d).clone())).collect();
    YearData {
        total: days.iter().map(|(_, d)| d.sec).sum::<f64>() + 0.0, // not -0 for an empty year
        plays: days.iter().map(|(_, d)| d.plays).sum(),
        months,
        weekdays,
        hours,
        streak: streaks(&only, &Days::new(), day(year, 12, 31)).1,
        artists: top(artists.into_iter().collect(), 5),
        songs: top(songs.into_iter().collect(), 5),
    }
}

/// "since Mar 2021": when this artist was first heard; "" if never.
pub fn since(live: &Days, imported: &Days, artist: &str, lang: Lang) -> String {
    let first = |days: &Days| days.iter().filter(|(_, d)| d.artists.contains_key(artist)).filter_map(|(k, _)| date(k)).min();
    let Some(d) = first(imported).or_else(|| first(live)) else { return String::new() };
    let month = format!("{} {}", word(lang, "months", d.month0()), d.year());
    t_in(lang, "since", &[("d", &month)])
}

/// The most played song on this day last year: title, artist, seconds.
pub fn last_year_today(live: &Days, imported: &Days, today: NaiveDate) -> Option<(String, String, f64)> {
    let day = today.with_year(today.year() - 1).or_else(|| NaiveDate::from_ymd_opt(today.year() - 1, 2, 28))?;
    let tracks = &stat_get(live, imported, &iso(day))?.tracks;
    let (key, sec) = top(tracks.iter().map(|(k, v)| (k, *v)).collect(), 1).into_iter().next()?;
    let (title, artist) = key.split_once('\t').unwrap_or((key, ""));
    Some((title.into(), artist.into(), sec))
}
