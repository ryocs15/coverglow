//! The yearly recap as a picture for others.

use super::normal::opaque;
use super::*;
use crate::draw::image::Mask;
use crate::draw::scale::{Filter, resize};
use crate::draw::text::{Anchor, fit_text};
use crate::fmt::{fmt_dur, fmt_int};
use crate::lang::{t_in, upper};
use crate::palette::readable;
use crate::summary::YearData;

const WIDE: f64 = 420.0;
const HIGH: f64 = 760.0;
const S: f64 = 2.0;
/// Left and right edge.
const X0: f64 = 28.0;

fn best(all: &[f64]) -> usize {
    (0..all.len()).rev().max_by(|a, b| all[*a].total_cmp(&all[*b])).unwrap_or(0) // of equal ones the first
}

impl Widget {
    pub fn recap(&mut self, year: i32, data: &YearData) -> Rgb {
        let lang = self.look.lang;
        let t = |key: &str| t_in(lang, key, &[]);
        let font = |px, weight| TextFont::new(&self.dirs, self.look.ui, weight, px, S);
        let bold = |px| font(px, Weight::Semibold);
        let (mut cap, mut big, mut mid, mut name) = (bold(12.0), bold(46.0), bold(17.0), bold(15.0));
        let mut sub = font(12.0, Weight::Regular);

        // from the primary colour to the surface
        let size = ((WIDE * S) as usize, (HIGH * S) as usize);
        let mut img = Rgba::new(size.0, size.1, opaque(self.pal["surface"]));
        let gradient = Mask { w: 256, h: 256, data: (0..=255u8).flat_map(|y| [y; 256]).collect() };
        let mask = resize(&gradient, size.0, size.1, Filter::Bicubic).map(|v| ((255 - v) as f64 * 0.85) as u8);
        img.paste_masked(&Rgba::new(size.0, size.1, opaque(self.pal["primary_container"])), &mask, 0, 0);

        let (on, soft) = (opaque(self.pal["on_surface"]), opaque(self.pal["on_surface_variant"]));
        let accent = opaque(readable(self.pal["primary"], self.pal["surface"], self.pal["on_surface"], 4.5));
        let write = |img: &mut Rgba, font: &mut TextFont, (x, y): (f64, f64), text: &str, color, anchor| {
            font.draw(img, x * S, y * S, text, color, anchor);
        };
        let title = upper(lang, &t_in(lang, "wr_title", &[("y", &year.to_string())]));
        write(&mut img, &mut cap, (X0, 34.0), &title, accent, Anchor::LM);
        write(&mut img, &mut big, (X0, 84.0), &fmt_dur(data.total, lang), on, Anchor::LM);
        let plays = format!("{}  ·  {} {}", t("wr_total"), fmt_int(data.plays as i64, lang), t("wr_plays"));
        write(&mut img, &mut sub, (X0, 122.0), &plays, soft, Anchor::LM);

        let artists: Vec<(&str, &str, f64)> = data.artists.iter().map(|(a, sec)| (&a[..], "", *sec)).collect();
        let split = |key: &str| key.find('\t').unwrap_or(key.len());
        let songs: Vec<(&str, &str, f64)> =
            data.songs.iter().map(|(k, sec)| (&k[..split(k)], k.get(split(k) + 1..).unwrap_or(""), *sec)).collect();
        let mut y = 170.0;
        for (label, rows) in [("wr_artists", artists), ("wr_tracks", songs)] {
            write(&mut img, &mut cap, (X0, y), &t(label), accent, Anchor::LM);
            let most = rows.first().map_or(1.0, |r| r.2.max(f64::MIN_POSITIVE));
            for (i, (main, more, sec)) in rows.into_iter().enumerate() {
                let ry = y + 30.0 + i as f64 * 32.0;
                write(&mut img, &mut name, (X0, ry), &(i + 1).to_string(), accent, Anchor::LM);
                let time = fmt_dur(sec, lang);
                let room = (WIDE - X0 - 24.0 - 30.0) * S - sub.length(&time) - 10.0 * S;
                let main = fit_text(main, &mut name, room);
                write(&mut img, &mut name, (X0 + 24.0, ry - 1.0), &main, on, Anchor::LM);
                let w = name.length(&main);
                if !more.is_empty() && room - w > 40.0 * S {
                    let more = fit_text(&format!(" · {more}"), &mut sub, room - w);
                    sub.draw(&mut img, (X0 + 24.0) * S + w, ry * S, &more, soft, Anchor::LM);
                }
                write(&mut img, &mut sub, (WIDE - X0, ry), &time, soft, Anchor::RM);
                let mut bar = |to: f64, color, alpha| {
                    let shape = Shape::rect((X0 + 24.0) * S, (ry + 12.0) * S, to * S, (ry + 14.0) * S, S);
                    self.painter.rr(&mut img, shape, color, alpha);
                };
                bar(WIDE - X0, self.pal["on_surface"], 18);
                bar(X0 + 24.0 + (WIDE - 2.0 * X0 - 24.0) * sec / most, self.pal["primary"], 210);
            }
            y += 30.0 + 5.0 * 32.0 + 12.0;
        }
        y -= 12.0;

        let word = |key: &str, i: usize| t(key).split_whitespace().nth(i).unwrap_or("").to_string();
        let known = |text: String, known: bool| if known { text } else { "–".into() };
        let facts = [
            ("wr_month", known(word("months_full", best(&data.months)), data.total > 0.0)),
            ("wr_day", known(word("weekdays", best(&data.weekdays)), data.total > 0.0)),
            ("wr_hour", known(format!("{:02}:00", best(&data.hours)), data.hours.iter().any(|h| *h > 0.0))),
            ("wr_streak", t_in(lang, "st_days", &[("n", &data.streak.to_string())])),
        ];
        let (w, h) = ((WIDE - 2.0 * X0 - 10.0) / 2.0, 62.0);
        for (i, (label, value)) in facts.into_iter().enumerate() {
            let x = X0 + (i % 2) as f64 * (w + 10.0);
            let y = y + 14.0 + (i / 2) as f64 * (h + 10.0);
            let shape = Shape::rect(x * S, y * S, (x + w) * S, (y + h) * S, 16.0 * S);
            self.painter.rr(&mut img, shape, self.pal["surface_high"], 255);
            let value = fit_text(&value, &mut mid, (w - 24.0) * S);
            write(&mut img, &mut mid, (x + 14.0, y + 22.0), &value, on, Anchor::LM);
            write(&mut img, &mut sub, (x + 14.0, y + 44.0), &t(label), soft, Anchor::LM);
        }
        let high = y + 14.0 + 2.0 * (h + 10.0) + 18.0;
        img.crop(0, 0, img.w as i32, py_round(high * S) as i32).to_rgb()
    }
}
