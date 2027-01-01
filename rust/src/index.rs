//! Totals per song and artist over the whole listening history, and the search in them.

use crate::fmt::{fmt_dur, fmt_int};
use crate::lang::{Lang, t_in};
use crate::stats::{Day, stat_artist, stat_get};
use crate::summary::Days;
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

const MAX_ARTISTS: usize = 8;
const MAX_SONGS: usize = 150;

/// The text without differences of case and accents (İ, ı, ş, é, ł ...).
pub fn norm(text: &str) -> String {
    let text = text.replace('İ', "i").replace('I', "ı").to_lowercase().replace('ı', "i");
    let text = text.replace('ł', "l").replace('ø', "o").replace('đ', "d"); // one sign each: nfkd leaves them
    text.nfkd().filter(|c| canonical_combining_class(*c) == 0).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub sec: f64,
    pub plays: u64,
    pub days: u32,
    /// Dates like "2026-01-31".
    pub first: String,
    pub last: String,
    /// Seconds by year.
    pub years: BTreeMap<String, f64>,
    norm: String,
}

impl Totals {
    fn add(&mut self, day: &str, sec: f64, plays: u64) {
        if self.days == 0 {
            self.first = day.into();
        }
        self.last = day.into(); // days come in order
        self.sec += sec;
        self.plays += plays;
        self.days += 1;
        *self.years.entry(day.chars().take(4).collect()).or_default() += sec;
    }

    /// Its lines for the user, under this name.
    pub fn describe(&self, name: &str, lang: Lang) -> String {
        let (dur, plays) = (fmt_dur(self.sec, lang), fmt_int(self.plays as i64, lang));
        let of = [("name", name), ("dur", &dur), ("plays", &plays), ("days", &self.days.to_string()), ("first", &self.first),
            ("last", &self.last), ("year", self.best_year().unwrap_or("–"))];
        t_in(lang, "hs_detail", &of)
    }

    /// The one with the most listening.
    pub fn best_year(&self) -> Option<&str> {
        let best = self.years.iter().rev().max_by(|a, b| a.1.total_cmp(b.1)); // of equal ones the first
        best.map(|(y, _)| y.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    Artist(&'a str),
    Song { title: &'a str, artist: &'a str },
}

#[derive(Default)]
pub struct Index {
    /// By "title\tartist".
    songs: IndexMap<String, Totals>,
    artists: IndexMap<String, Totals>,
}

fn split(key: &str) -> (&str, &str) {
    key.split_once('\t').unwrap_or((key, ""))
}

/// All days, the oldest first.
fn in_order<'a>(live: &'a Days, imported: &'a Days) -> impl Iterator<Item = (&'a str, &'a Day)> {
    let days: BTreeSet<&String> = live.keys().chain(imported.keys()).collect();
    days.into_iter().filter_map(|day| Some((day.as_str(), stat_get(live, imported, day)?)))
}

/// Of the song with these keys, all different.
fn totals_of(live: &Days, imported: &Days, keys: &[&str]) -> Option<Totals> {
    let mut t = Totals::default();
    for (day, d) in in_order(live, imported) {
        let heard: Vec<f64> = keys.iter().filter_map(|key| d.tracks.get(*key).copied()).collect();
        if !heard.is_empty() {
            t.add(day, heard.iter().sum(), keys.iter().filter_map(|key| d.counts.get(*key)).sum());
        }
    }
    (t.days > 0).then_some(t)
}

/// Of this song only, under the whole name and the first artist's. None: never heard.
pub fn exact_totals(live: &Days, imported: &Days, title: &str, artist: &str) -> Option<Totals> {
    let [whole, first] = [artist.trim(), &stat_artist(artist)].map(|a| format!("{title}\t{a}"));
    let keys = [&whole[..], &first];
    totals_of(live, imported, if whole == first { &keys[..1] } else { &keys })
}

/// Of one song, or of another with its title, as its artist may be spelled differently. None: never
/// heard. Much faster than an Index of everything.
pub fn song_totals(live: &Days, imported: &Days, title: &str, artist: &str) -> Option<Totals> {
    exact_totals(live, imported, title, artist).or_else(|| {
        let mut heard = in_order(live, imported).flat_map(|(_, d)| d.tracks.keys());
        totals_of(live, imported, &[heard.find(|key| split(key).0 == title)?])
    })
}

impl Index {
    pub fn new(live: &Days, imported: &Days) -> Index {
        let mut index = Index::default();
        for (day, d) in in_order(live, imported) {
            let mut artists: IndexMap<&str, (f64, u64)> = IndexMap::new();
            for (key, sec) in &d.tracks {
                let plays = d.counts.get(key).copied().unwrap_or(0);
                index.songs.entry(key.clone()).or_default().add(day, *sec, plays);
                let a = artists.entry(split(key).1).or_default();
                *a = (a.0 + sec, a.1 + plays);
            }
            for (artist, (sec, plays)) in artists {
                index.artists.entry(artist.into()).or_default().add(day, sec, plays);
            }
        }
        for (key, t) in index.songs.iter_mut() {
            t.norm = norm(&key.replace('\t', " "));
        }
        for (key, t) in index.artists.iter_mut() {
            t.norm = norm(key);
        }
        index
    }

    /// Artists first, then songs, the most heard ones first. Every word has to be in the name.
    pub fn search(&self, query: &str) -> Vec<(Found<'_>, &Totals)> {
        let query = norm(query);
        let words: Vec<&str> = query.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let find = |all: &IndexMap<String, Totals>, most: usize| {
            let mut hits: Vec<usize> = (0..all.len()).filter(|i| words.iter().all(|w| all[*i].norm.contains(w))).collect();
            hits.sort_by(|a, b| all[*b].sec.total_cmp(&all[*a].sec));
            hits.truncate(most);
            hits
        };
        let artists = find(&self.artists, MAX_ARTISTS).into_iter().filter_map(|i| self.artists.get_index(i));
        let artists = artists.map(|(k, t)| (Found::Artist(k), t));
        let songs = find(&self.songs, MAX_SONGS).into_iter().filter_map(|i| self.songs.get_index(i));
        let songs = songs.map(|(k, t)| {
            let (title, artist) = split(k);
            (Found::Song { title, artist }, t)
        });
        artists.chain(songs).collect()
    }
}
