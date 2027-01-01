//! Everything about the playing song: cover, artists, album, dates, and how often it was heard.

use super::sheet::{PAD, ROOM, Sheet, SheetEvent};
use super::{ButtonKind, Deed, Dialog, Kit, Outcome};
use crate::draw::image::{Rgb, Rgba};
use crate::fmt::fmt_time;
use crate::job::Job;
use crate::lang::{Lang, t_in};
use crate::log::log;
use crate::palette::{Palette, Rgb as Color};
use crate::share::song_link;
use crate::web::{AlbumKind, SongInfo, WebError};
use crate::widget::Look;
use crate::win::spotify::search_links;
use crate::win::window::Event;
use chrono::{Datelike, NaiveDate};
use std::rc::Rc;

pub type Lookup = Job<Result<(SongInfo, Option<Rgb>), WebError>>;

/// What is known at once.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Spotify's id, if it is known.
    pub id: Option<String>,
    pub secs: f64,
    pub liked: Option<bool>,
    /// The user's own listening, ready to show.
    pub heard: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Artist(usize),
    Album,
    Open,
    CopyLink,
}

const COVER: f64 = 210.0;
/// The widest text beside the cover.
const WIDTH: f64 = 330.0;
/// Seconds between two looks whether the answer is here.
const LOOK: f64 = 0.1;

pub struct SongDialog {
    kit: Kit,
    sheet: Sheet<Spot>,
    lang: Lang,
    song: Known,
    info: Option<SongInfo>,
    cover: Rc<Rgba>,
    status: String,
    lookup: Option<Lookup>,
    look_at: f64,
}

/// "14 March 2025"; a year or a month alone stays as it is.
pub fn release_date(text: &str, is_day: bool, lang: Lang) -> String {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().filter(|_| is_day);
    day.map_or(text.into(), |d| {
        let months = t_in(lang, "months_of", &[]);
        let month = months.split_whitespace().nth(d.month0() as usize).unwrap_or("");
        t_in(lang, "date", &[("d", &d.day().to_string()), ("m", month), ("y", &d.year().to_string())])
    })
}

fn picture(kit: &mut Kit, cover: Option<&Rgb>) -> Rc<Rgba> {
    let none = Rgb::new(8, 8, kit.pal["surface_highest"]);
    let size = kit.px(COVER) as usize;
    let r = 14.0 * kit.s;
    Rc::new(kit.painter.rounded_image(cover.unwrap_or(&none), size, r))
}

impl SongDialog {
    /// lookup: what Spotify knows about it.
    pub fn new(look: &Look, pal: Palette, s: f64, song: Known, cover: Option<&Rgb>, lookup: Option<Lookup>, now: f64) -> SongDialog {
        let mut kit = Kit::new(look, s, pal);
        let cover = picture(&mut kit, cover);
        let mut d = SongDialog {
            kit,
            sheet: Sheet::default(),
            lang: look.lang,
            song,
            info: None,
            cover,
            status: String::new(),
            lookup,
            look_at: now + LOOK,
        };
        d.lay_out();
        d
    }

    fn t(&self, key: &str) -> String {
        t_in(self.lang, key, &[])
    }

    /// The lines with a name and a value.
    fn facts(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut add = |name: String, value: String| out.push((name, value));
        let secs = self.info.as_ref().and_then(|i| i.secs).unwrap_or(self.song.secs);
        if let Some(i) = &self.info {
            if let Some(kind) = i.kind {
                let kind = match kind {
                    AlbumKind::Album => "sd_album",
                    AlbumKind::Single => "sd_single",
                    AlbumKind::Compilation => "sd_comp",
                };
                add(self.t("sd_type"), self.t(kind));
            }
            if let Some((date, is_day)) = &i.release {
                add(self.t("sd_release"), release_date(date, *is_day, self.lang));
            }
        }
        if secs > 0.0 {
            add(self.t("sd_dur"), fmt_time(secs));
        }
        if let Some(i) = &self.info {
            if let Some((n, of)) = i.track {
                let of = of.map_or("?".into(), |n| n.to_string());
                let disc = if i.disc > 1 { format!("  ·  {} {}", self.t("sd_disc"), i.disc) } else { String::new() };
                add(self.t("sd_track"), format!("{n} / {of}{disc}"));
            }
            if i.explicit {
                add(self.t("sd_explicit"), "🅴".into());
            }
        }
        if let Some(liked) = self.song.liked {
            add(self.t("sd_liked"), if liked { format!("♥ {}", self.t("osd_liked")) } else { "—".into() });
        }
        if let Some(isrc) = self.info.as_ref().and_then(|i| i.isrc.clone()) {
            add("ISRC".into(), isrc);
        }
        out
    }

    fn lay_out(&mut self) {
        let facts = self.facts();
        let [unknown, yours, open, copy] = ["unknown", "sd_yours", "sd_open", "sh_link"].map(|k| self.t(k));
        let own = if self.song.artist.is_empty() { &unknown } else { &self.song.artist };
        let (artists, album) = match &self.info {
            Some(i) => (i.artists.iter().map(|(name, _)| &name[..]).collect(), &i.album[..]),
            None => (vec![&own[..]], &self.song.album[..]),
        };
        let (kit, s) = (&mut self.kit, &mut self.sheet);
        let [ink, dim, accent] = ["on_surface", "on_surface_variant", "primary"].map(|c| kit.pal[c]);
        let wrap = kit.px(WIDTH);
        s.clear();
        s.picture((PAD.0 + 2, PAD.1 + 2), self.cover.clone());
        let left = PAD.0 + self.cover.w as i32 + 4 + 18;
        let mut y = PAD.1;
        let (mut wide, h) = s.text(kit, (left, y), &self.song.title, (16, true), ink, Some(wrap));
        y += h + 2;

        // the artists side by side, as many as fit into a line
        let (mut x, mut high) = (left, kit.line((11, false)) + 2 * ROOM);
        for (i, name) in artists.iter().enumerate() {
            let comma = if i + 1 < artists.len() { kit.font((11, false)).length(", ") as i32 + 2 * ROOM } else { 0 };
            let w = kit.font((11, false)).length(name) as i32 + 2 * ROOM;
            if x > left && x + w + comma > left + wrap {
                (x, y) = (left, y + high);
            }
            let (w, h) = s.link(kit, (x, y), name, ((11, false), ink), wrap, Spot::Artist(i));
            high = high.max(h);
            x += w;
            if comma > 0 {
                x += s.text(kit, (x, y), ", ", (11, false), dim, None).0;
            }
            wide = wide.max(x - left);
        }
        y += high + 2;
        let (w, h) = s.link(kit, (left, y), album, ((10, false), dim), wrap, Spot::Album);
        wide = wide.max(w);
        y += h + 10;

        let names = facts.iter().map(|(name, _)| kit.font((9, false)).length(name).round() as i32 + 2 * ROOM).max().unwrap_or(0);
        for (name, value) in &facts {
            let (name_h, value_h) = (kit.line((9, false)) + 2 * ROOM, kit.line((10, false)) + 2 * ROOM);
            s.text(kit, (left, y + 1 + (value_h - name_h) / 2), name, (9, false), dim, None);
            let w = s.text(kit, (left + names + 14, y + 1), value, (10, false), ink, None).0;
            wide = wide.max(names + 14 + w);
            y += value_h + 2;
        }
        y = y.max(PAD.1 + self.cover.h as i32 + 4) + 16;
        s.line(y);
        y += 1 + 10;
        let mut wide = left - PAD.0 + wide;
        let mut add = |(w, h): (i32, i32), y: &mut i32| {
            wide = wide.max(w);
            *y += h;
        };
        add(s.text(kit, (PAD.0, y), &yours, (9, true), accent, None), &mut y);
        y += 4;
        add(s.text(kit, (PAD.0, y), &self.song.heard, (10, false), ink, None), &mut y);
        y += 14;
        let buttons = [(&open[..], (ButtonKind::Filled, false), Spot::Open), (&copy, (ButtonKind::Tonal, false), Spot::CopyLink)];
        s.footer(kit, y, wide, (&self.status, None), 8, &buttons);
    }

    pub fn tell(&mut self, status: String) {
        self.status = status;
        self.lay_out();
    }

    fn link(&self) -> String {
        song_link(self.song.id.as_deref(), &self.song.title, &self.song.artist)
    }

    fn deed(&self, spot: Spot) -> Deed {
        let show = |uri: Option<&String>, or: String| match uri {
            Some(uri) => Deed::Show { uri: uri.clone(), web: None },
            None => Deed::SearchSpotify(or),
        };
        let info = self.info.as_ref();
        match spot {
            Spot::Artist(i) => show(info.and_then(|s| s.artists.get(i)?.1.as_ref()), self.song.artist.clone()),
            Spot::Album => show(info.and_then(|s| s.album_uri.as_ref()), format!("{} {}", self.song.album, self.song.artist)),
            Spot::CopyLink => Deed::CopyLink(self.link()),
            Spot::Open => {
                let uri = match &self.song.id {
                    Some(id) => format!("spotify:track:{id}"),
                    None => search_links(format!("{} {}", self.song.title, self.song.artist).trim()).0,
                };
                Deed::Show { uri, web: Some(self.link()) }
            }
        }
    }
}

impl Dialog for SongDialog {
    fn title(&self) -> String {
        self.song.title.clone()
    }

    fn colors(&self) -> (Color, Color) {
        (self.kit.back, self.kit.pal["on_surface"])
    }

    fn draw(&mut self) -> Rgba {
        self.sheet.draw(&mut self.kit)
    }

    fn hand(&self, x: i32, y: i32) -> bool {
        self.sheet.at(x, y).is_some()
    }

    fn event(&mut self, e: Event, _now: f64) -> Outcome {
        match self.sheet.event(e) {
            SheetEvent::Redraw => Outcome::Redraw,
            SheetEvent::Close => Outcome::Close,
            SheetEvent::Chosen(spot) => Outcome::Do(self.deed(spot)),
            _ => Outcome::Nothing,
        }
    }

    fn due(&self) -> Option<f64> {
        self.lookup.as_ref().map(|_| self.look_at)
    }

    fn wake(&mut self, now: f64) -> Outcome {
        self.look_at = now + LOOK;
        let Some(done) = self.lookup.as_ref().and_then(Job::take) else { return Outcome::Nothing };
        self.lookup = None;
        match done {
            Some(Ok((info, cover))) => {
                self.info = Some(info);
                if let Some(cover) = cover {
                    self.cover = picture(&mut self.kit, Some(&cover));
                }
                self.lay_out();
                Outcome::Redraw
            }
            Some(Err(e)) => {
                log(&format!("could not fetch track info: {e}"));
                Outcome::Nothing
            }
            None => Outcome::Nothing,
        }
    }

    fn texts(&self) -> Vec<&str> {
        self.sheet.texts()
    }

    fn place_of(&self, text: &str) -> Option<(i32, i32)> {
        self.sheet.place_of_text(text)
    }
}
