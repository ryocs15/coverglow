//! The normal (not mini) widget: card, cover, texts, buttons and the progress strip.

use super::*;
use crate::draw::image::Mask;
use crate::draw::scale::{Filter, resize};
use crate::draw::shapes::curve_line;
use crate::draw::text::{Anchor, fit_text, wrap_text};
use crate::fmt::fmt_time;
use crate::lang::t_in;
use crate::palette::{mix, readable};
use std::f64::consts::PI;

pub(super) const BLACK: Color = [0; 3];
pub(super) const WHITE: Color = [255; 3];

pub(super) fn opaque([r, g, b]: Color) -> [u8; 4] {
    [r, g, b, 255]
}

/// The picture being drawn and the clickable areas on it.
pub(super) struct Canvas {
    pub img: Rgba,
    pub hits: Vec<HitBox>,
}

impl Canvas {
    pub fn hit(&mut self, hit: Hit, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.hits.push(HitBox { hit, x0, y0, x1, y1 });
    }
}

impl Widget {
    /// The widget without the progress strip, in a picture of `size` (at least as large as the
    /// card), and what can be clicked.
    pub fn base(&mut self, view: &View, size: (usize, usize)) -> (Rgba, Vec<HitBox>) {
        if self.mini {
            return self.mini_base(view, size);
        }
        self.marquee = None;
        let mut c = Canvas { img: Rgba::new(size.0, size.1, [0; 4]), hits: Vec::new() };
        let (w, h, r) = (self.x(W), self.x(MAIN_H), self.x(CARD_R));
        self.card(&mut c.img, Shape::rect(0.0, 0.0, w, h, r));
        self.cover(&mut c, view);
        let live = matches!(view.track, Track::Live(_));
        if live {
            self.like_button(&mut c, view);
        }
        self.texts(&mut c, view);
        c.hit(Hit::Seek, BAR_X0 - 8.0, 146.0, BAR_X1 + 8.0, 174.0);
        self.controls(&mut c, view);
        (c.img, c.hits)
    }

    /// A shape given in logical pixels.
    pub(super) fn rect(&self, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Shape {
        Shape::rect(self.x(x0), self.x(y0), self.x(x1), self.x(y1), self.x(r))
    }

    pub(super) fn circle(&self, cx: f64, cy: f64, r: f64) -> Shape {
        Shape::circle(self.x(cx - r), self.x(cy - r), self.x(cx + r), self.x(cy + r))
    }

    pub(super) fn icon(&mut self, img: &mut Rgba, cx: f64, cy: f64, icon: char, px: u32, color: Color) {
        let (x, y) = (self.x(cx), self.x(cy));
        let font = self.icons.entry(px).or_insert_with(|| IconFont::new(&self.dirs, px as f64, self.look.scale));
        font.draw(img, x, y, icon, color);
    }

    // ---- card

    /// Card background in the chosen style.
    pub(super) fn card(&mut self, img: &mut Rgba, s: Shape) {
        self.painter.style.see = self.look.background != Background::Solid;
        if self.look.ui == Ui::Neu {
            return self.neu_card(img, s);
        }
        let surface = self.pal["surface"];
        match self.look.background {
            Background::Clear => {
                self.painter.rr(img, s, surface, 150);
                self.card_border(img, s);
            }
            Background::Glass if self.glass.is_some() => {
                let (x, y, w, h) = s.pixels();
                let behind = self.behind(x, y, w, h);
                let tone = Rgb::new(behind.w, behind.h, surface);
                let mut layer = behind.blend(&tone, if self.look.light { 0.5 } else { 0.58 }).to_rgba();
                layer.set_alpha(&self.painter.shape_mask(layer.w, layer.h, s.moved(-x as f64, -y as f64)));
                img.composite(&layer, x, y);
                self.card_border(img, s);
            }
            _ if self.look.ui == Ui::Shadcn => {
                // 1 px border + flat fill
                self.painter.rr(img, s, self.pal["border"], 255);
                self.painter.rr(img, s.inset(self.thin()), surface, 255);
            }
            _ => self.painter.rr(img, s, surface, 255),
        }
    }

    /// One logical pixel, but at least one physical.
    fn thin(&self) -> f64 {
        py_round(self.look.scale).max(1.0)
    }

    fn behind(&self, x: i32, y: i32, w: i32, h: i32) -> Rgb {
        self.glass.as_ref().map_or_else(|| Rgb::new(0, 0, [0; 3]), |g| g.crop(x, y, x + w, y + h))
    }

    /// Neumorphic card: flat RYOCS background. Glass: the wallpaper in the theme's glass tone plus
    /// the RYOCS glass sheen (light only, as in RYOCS); translucent: see-through.
    fn neu_card(&mut self, img: &mut Rgba, s: Shape) {
        let (surface, background) = (self.pal["surface"], self.look.background);
        let style = &mut self.painter.style;
        (style.glass, style.clear, style.surf) = (false, background == Background::Clear, surface);
        let (x, y, w, h) = s.pixels();
        let mut layer = Rgba::new(w as usize, h as usize, opaque(surface));
        if background == Background::Glass && self.glass.is_some() {
            let behind = self.behind(x, y, w, h).to_rgba();
            if self.look.light {
                // RYOCS glass: --bg is the glass tone with 30% white
                let tone = mix(self.pal["cz"], WHITE, 0.3);
                layer = behind.blend(&Rgba::new(behind.w, behind.h, opaque(tone)), 0.45);
                self.painter.style.glass = true;
            } else {
                layer = behind.blend(&layer, 0.58);
                self.painter.style.clear = true; // dark glass: see-through buttons, no sheen
            }
        }
        let mask = self.painter.shape_mask(layer.w, layer.h, s.moved(-x as f64, -y as f64));
        if background == Background::Clear {
            layer.set_alpha(&mask.fade(150));
        } else {
            layer.set_alpha(&mask);
        }
        img.composite(&layer, x, y);
        if self.painter.style.glass {
            self.painter.neu_glass(img, s);
        }
    }

    /// In shadcn, glass / translucent cards get a thin border too (outline only).
    fn card_border(&mut self, img: &mut Rgba, s: Shape) {
        if self.look.ui != Ui::Shadcn {
            return;
        }
        let (x, y, w, h) = s.pixels();
        let local = Shape { r: s.r.min(self.painter.style.r), ..s.moved(-x as f64, -y as f64) };
        let outer = self.painter.shape_mask(w as usize, h as usize, local);
        let inner = self.painter.shape_mask(w as usize, h as usize, local.inset(self.thin()));
        img.composite(&Rgba::solid(self.pal["border"], &outer.subtract(&inner)), x, y);
    }

    // ---- cover and texts

    fn cover(&mut self, c: &mut Canvas, view: &View) {
        let (x, y, size) = (16.0, 16.0, 120.0);
        let (cx, cy) = (x + size / 2.0, y + size / 2.0);
        let frame = self.rect(x, y, x + size, y + size, 20.0);
        if self.look.ui == Ui::Neu {
            self.painter.neu_raise(&mut c.img, frame);
        }
        if let Some(art) = &self.art {
            c.img.composite(art, py_round(self.x(x)) as i32, py_round(self.x(y)) as i32);
        } else {
            self.painter.rr(&mut c.img, frame, self.pal["surface_highest"], 255);
            self.icon(&mut c.img, cx, cy, icon::MUSIC, 40, self.pal["on_surface_variant"]);
        }
        if let Some(v) = view.volume {
            self.volume(&mut c.img, v);
        } else if view.hover == Some(Hit::Art) {
            self.painter.rr(&mut c.img, frame, BLACK, 110);
            let live = matches!(view.track, Track::Live(_));
            self.icon(&mut c.img, cx, cy, if live { icon::INFO } else { icon::OPEN }, 26, WHITE);
        }
        c.hit(Hit::Art, x, y, x + size, y + size);
    }

    /// Volume over the cover.
    fn volume(&mut self, img: &mut Rgba, percent: u8) {
        let (x, y, size, margin) = (16.0, 16.0, 120.0, 12.0);
        let (cx, cy) = (x + size / 2.0, y + size / 2.0);
        self.painter.rr(img, self.rect(x, y, x + size, y + size, 20.0), BLACK, 150);
        self.icon(img, cx, cy - 16.0, if percent == 0 { icon::MUTE } else { icon::VOLUME }, 24, WHITE);
        let (tx, ty) = (self.x(cx), self.x(cy + 14.0));
        self.fonts.title.draw(img, tx, ty, &format!("%{percent}"), opaque(WHITE), Anchor::MM);
        self.volume_bar(img, percent, x + margin, size - 2.0 * margin, y + size - 14.0);
    }

    pub(super) fn volume_bar(&mut self, img: &mut Rgba, percent: u8, x: f64, width: f64, y: f64) {
        let mut line = |to: f64, alpha| {
            let s = self.rect(x, y, to, y + 4.0, 2.0);
            self.painter.rr(img, s, WHITE, alpha);
        };
        line(x + width, 70);
        if percent > 0 {
            line(x + width * percent as f64 / 100.0, 255);
        }
    }

    fn like_button(&mut self, c: &mut Canvas, view: &View) {
        let (x, y) = (W - 30.0, 26.0);
        if view.hover == Some(Hit::Like) {
            self.painter.rr(&mut c.img, self.circle(x, y, 18.0), self.pal["on_surface"], 26);
        }
        let liked = view.liked && view.can_like;
        let color = match (liked, view.can_like) {
            (true, _) => "primary",
            (_, true) => "on_surface_variant",
            _ => "outline",
        };
        self.icon(&mut c.img, x, y, if liked { icon::HEART_FULL } else { icon::HEART }, 18, self.pal[color]);
        c.hit(Hit::Like, x - 18.0, y - 18.0, x + 18.0, y + 18.0);
    }

    fn texts(&mut self, c: &mut Canvas, view: &View) {
        let t = |key: &str| t_in(self.look.lang, key, &[]);
        let left = 152.0;
        let mut width = self.x(W - 18.0 - left);
        let (status, waiting);
        let song = match view.track {
            Track::Live(song) => {
                width = self.x(W - 18.0 - left - 30.0); // room for the heart
                let mut s = t(if view.playing { "playing" } else { "paused" });
                if let Some(min) = view.sleep_min {
                    s += &t_in(self.look.lang, "sleep_status", &[("m", &min.to_string())]);
                }
                status = s;
                song
            }
            Track::Offline(song) => {
                status = t("offline_chip");
                song
            }
            Track::None => {
                status = "SPOTIFY".into();
                waiting = (t("waiting_title"), t("waiting_sub"));
                Song { title: &waiting.0, artist: &waiting.1, album: "" }
            }
        };
        let unknown = t("unknown");
        let live = matches!(view.track, Track::Live(_));
        let title = if live && song.title.is_empty() { &unknown } else { song.title };

        if matches!(view.track, Track::Offline(_)) {
            self.offline_chip(c, &status, left, view.hover == Some(Hit::Open));
        } else {
            let color = readable(self.pal["primary"], self.pal["surface"], self.pal["on_surface"], 4.5);
            let (x, y) = (self.x(left), self.x(20.0));
            self.fonts.status.draw(&mut c.img, x, y, &status, opaque(color), Anchor::LM);
        }
        let mut y = 34.0;
        for line in wrap_text(title, &mut self.fonts.title, width, 2) {
            let (px, py) = (self.x(left), self.x(y));
            self.fonts.title.draw(&mut c.img, px, py, &line, opaque(self.pal["on_surface"]), Anchor::LA);
            y += 25.0;
        }
        y += 2.0;
        let album_fits = y < 122.0 - if song.artist.is_empty() { 0.0 } else { 21.0 };
        if !song.artist.is_empty() {
            self.link(c, view, Hit::Artist, song.artist, (left, y), width);
            y += 21.0;
        }
        if !song.album.is_empty() && album_fits {
            self.link(c, view, Hit::Album, song.album, (left, y), width);
        }
    }

    /// "Spotify is closed": a click opens it.
    fn offline_chip(&mut self, c: &mut Canvas, status: &str, left: f64, hover: bool) {
        let wide = self.fonts.status.length(status) / self.look.scale;
        let (x0, x1) = (left - 2.0, left + 14.0 + wide + 10.0);
        let text = self.pal["on_secondary_container"];
        let chip = mix(self.pal["secondary_container"], text, if hover { 0.12 } else { 0.0 });
        self.painter.rr(&mut c.img, self.rect(x0, 11.0, x1, 29.0, 9.0), chip, 255);
        let dot = Shape::circle(self.x(left + 4.0), self.x(17.0), self.x(left + 10.0), self.x(23.0));
        self.painter.rr(&mut c.img, dot, [232, 120, 100], 255);
        let (x, y) = (self.x(left + 15.0), self.x(20.0));
        self.fonts.status.draw(&mut c.img, x, y, status, opaque(text), Anchor::LM);
        c.hit(Hit::Open, x0, 9.0, x1, 31.0);
    }

    /// Artist or album: a click opens its page in Spotify.
    fn link(&mut self, c: &mut Canvas, view: &View, hit: Hit, text: &str, (left, y): (f64, f64), width: f64) {
        let clickable = view.track != Track::None;
        let hover = clickable && view.hover == Some(hit);
        let (px, py, thin) = (self.x(left), self.x(y), self.x(1.0).max(1.0));
        let (font, color, height) = match hit {
            Hit::Artist => (&mut self.fonts.artist, "on_surface_variant", 20.0),
            _ => (&mut self.fonts.album, "outline", 17.0),
        };
        let color = self.pal[if hover { "primary" } else { color }];
        let text = fit_text(text, font, width);
        font.draw(&mut c.img, px, py, &text, opaque(color), Anchor::LA);
        let wide = font.length(&text);
        if hover {
            let under = py + font.asc as f64 + (1.5 * self.look.scale).max(1.0);
            self.painter.rr(&mut c.img, Shape::rect(px, under, px + wide, under + thin, 0.0), color, 255);
        }
        if clickable {
            c.hit(hit, left, y, left + wide / self.look.scale, y + height);
        }
    }

    // ---- buttons

    fn controls(&mut self, c: &mut Canvas, view: &View) {
        self.mode_button(c, view, Hit::Shuffle, CX - 148.0, view.shuffle, icon::SHUFFLE);
        let repeat = if view.repeat == 1 { icon::REPEAT_ONE } else { icon::REPEAT };
        self.mode_button(c, view, Hit::Repeat, CX + 148.0, view.repeat != 0, repeat);
        self.skip_button(c, view, Hit::Prev, CX - 84.0, icon::PREV);
        self.skip_button(c, view, Hit::Next, CX + 84.0, icon::NEXT);
        self.play_button(c, view);
    }

    fn mode_button(&mut self, c: &mut Canvas, view: &View, hit: Hit, x: f64, on: bool, icon: char) {
        let circle = self.circle(x, CTRL_CY, 20.0);
        if on {
            self.painter.rr(&mut c.img, circle, self.pal["primary_container"], 255);
        }
        if view.hover == Some(hit) {
            self.painter.rr(&mut c.img, circle, self.pal["on_surface"], 26);
        }
        let color = self.pal[if on { "on_primary_container" } else { "on_surface_variant" }];
        self.icon(&mut c.img, x, CTRL_CY, icon, 18, color);
        c.hit(hit, x - 22.0, CTRL_CY - 22.0, x + 22.0, CTRL_CY + 22.0);
    }

    fn skip_button(&mut self, c: &mut Canvas, view: &View, hit: Hit, x: f64, icon: char) {
        let circle = self.circle(x, CTRL_CY, 26.0);
        let on = self.pal["on_secondary_container"];
        let pressed = view.pressed == Some(hit);
        let mut color = self.pal["secondary_container"];
        if view.hover == Some(hit) {
            color = mix(color, on, 0.10);
        }
        if self.look.ui == Ui::Neu {
            self.painter.neu_btn(&mut c.img, circle, color, pressed);
        } else {
            if pressed {
                color = mix(color, on, 0.16);
            }
            if self.look.ui == Ui::Shadcn && self.painter.style.see {
                // on glass: border + 60% fill
                self.painter.rr(&mut c.img, circle, self.pal["border"], 200);
                self.painter.rr(&mut c.img, circle.inset(self.thin()), color, 150);
            } else {
                self.painter.rr(&mut c.img, circle, color, 255);
            }
        }
        self.icon(&mut c.img, x, CTRL_CY, icon, 19, on);
        c.hit(hit, x - 26.0, CTRL_CY - 26.0, x + 26.0, CTRL_CY + 26.0);
    }

    fn play_button(&mut self, c: &mut Canvas, view: &View) {
        let (x0, y0, x1, y1) = (CX - 40.0, CTRL_CY - 29.0, CX + 40.0, CTRL_CY + 29.0);
        let shape = self.rect(x0, y0, x1, y1, view.play_r);
        let (hover, pressed) = (view.hover == Some(Hit::Play), view.pressed == Some(Hit::Play));
        let icon = if view.playing { icon::PAUSE } else { icon::PLAY };
        let on = if self.look.ui == Ui::Neu {
            let on = self.pal["on_surface"];
            let color = mix(self.pal["secondary_container"], on, if hover { 0.06 } else { 0.0 });
            self.painter.neu_btn(&mut c.img, shape, color, pressed);
            on
        } else {
            let on = self.pal["on_primary"];
            let mut color = self.pal["primary"];
            if hover {
                color = mix(color, on, 0.10);
            }
            if pressed {
                color = mix(color, on, 0.18);
            }
            self.painter.rr(&mut c.img, shape, color, 255);
            on
        };
        self.icon(&mut c.img, CX, CTRL_CY, icon, 24, on);
        c.hit(Hit::Play, x0, y0, x1, y1);
    }

    // ---- progress

    /// Where the strip belongs in the picture (physical pixels from the top).
    pub fn strip_y(&self) -> i32 {
        py_round(self.x(self.strip_rows().0)) as i32
    }

    fn strip_rows(&self) -> (f64, f64) {
        if self.mini { self.mini_strip_rows() } else { (STRIP_Y0, STRIP_Y1) }
    }

    /// The part of the base with the progress bar and the times, as wide as the card.
    pub fn strip(&mut self, base: &Rgba, s: &Strip) -> Rgba {
        let top = self.strip_y();
        let bottom = py_round(self.x(self.strip_rows().1)) as i32;
        let mut img = base.crop(0, top, py_round(self.x(W)) as i32, bottom);
        let frac = s.frac.clamp(0.0, 1.0);
        if self.mini {
            self.mini_line(&mut img, top, frac);
            return img;
        }
        let cy = self.x(BAR_CY) - top as f64;
        let (x0, x1) = (self.x(BAR_X0), self.x(BAR_X1));
        let at = x0 + (x1 - x0) * frac;
        let (wide, high) = if s.active { (6.0, 26.0) } else { (4.0, 20.0) };
        let gap = self.x(5.0 + wide / 2.0);
        let primary = self.pal["primary"];
        let half = self.x(2.0); // of the line's thickness

        if at - gap > x0 + 1.0 {
            self.played(&mut img, s, x0, at - gap, cy);
        }
        let rest = at + gap;
        if rest < x1 - 1.0 {
            let line = Shape::rect(rest, cy - half, x1, cy + half, half);
            self.painter.rr(&mut img, line, self.pal["surface_highest"], 255);
            if rest < x1 - self.x(10.0) && self.look.ui != Ui::Shadcn {
                let dot = Shape::circle(x1 - self.x(4.0), cy - half, x1, cy + half);
                self.painter.rr(&mut img, dot, primary, 255);
            }
        }
        // Material: a pill; shadcn: a circle with a border
        if self.look.ui == Ui::Shadcn {
            let r = if s.active { 9.0 } else { 7.5 };
            for (r, color) in [(self.x(r), primary), (self.x(r - 2.0), self.pal["surface"])] {
                self.painter.rr(&mut img, Shape::circle(at - r, cy - r, at + r, cy + r), color, 255);
            }
        } else {
            let (w, h) = (self.x(wide / 2.0), self.x(high / 2.0));
            self.painter.rr(&mut img, Shape::rect(at - w, cy - h, at + w, cy + h, w), primary, 255);
        }
        let (y, color) = (self.x(180.0) - top as f64, opaque(self.pal["on_surface_variant"]));
        self.fonts.time.draw(&mut img, x0, y, &fmt_time(s.shown), color, Anchor::LM);
        self.fonts.time.draw(&mut img, x1, y, &fmt_time(s.end), color, Anchor::RM);
        img
    }

    /// The played part: a wave with round ends.
    fn played(&mut self, img: &mut Rgba, s: &Strip, x0: f64, x1: f64, cy: f64) {
        let scale = self.look.scale;
        let quarters = py_round(s.amp * 4.0);
        let primary = self.pal["primary"];
        let from = ((LAM - s.phase.rem_euclid(LAM)) % LAM * scale) as i32;
        let length = (x1 - x0) as i32;
        let wave = self.wave(quarters as i32, primary);
        let (h, part) = (wave.h as f64, wave.crop(from, 0, from + length, wave.h as i32));
        let top = py_round(cy - h / 2.0);
        img.composite(&part, x0 as i32, top as i32);
        for along in [0, length] {
            let t = 2.0 * PI * ((from + along) as f64 / scale) / LAM;
            let (x, y) = (x0 + along as f64, top + h / 2.0 + quarters / 4.0 * scale * t.sin());
            let r = self.x(2.0);
            self.painter.rr(img, Shape::circle(x - r, y - r, x + r, y + r), primary, 255);
        }
    }

    /// A wave as long as the bar plus one wavelength, so any phase can be cut out of it.
    fn wave(&mut self, quarters: i32, color: Color) -> &Rgba {
        const SS: f64 = 4.0;
        let scale = self.look.scale;
        if self.waves.len() > 40 && !self.waves.contains_key(&(quarters, color)) {
            self.waves.clear();
        }
        self.waves.entry((quarters, color)).or_insert_with(|| {
            let w = ((BAR_X1 - BAR_X0 + LAM + 4.0) * scale).ceil() as usize;
            let h = (16.0 * scale).ceil() as usize;
            let mut big = Mask::new(w * 4, h * 4, [0]);
            let amp = quarters as f64 / 4.0 * scale * SS;
            let point = |x: usize| {
                let along = x as f64 / (SS * scale);
                (x as f64, big.h as f64 / 2.0 + amp * (2.0 * PI * along / LAM).sin())
            };
            let points: Vec<_> = (0..=big.w).step_by(3).map(point).collect();
            curve_line(&mut big, &points, py_round(4.0 * scale * SS).max(1.0) as i32);
            Rgba::solid(color, &resize(&big, w, h, Filter::Box))
        })
    }
}
