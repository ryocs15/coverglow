//! The card behind the widget and the menu, in the chosen background style.

use super::{Background, Look};
use crate::draw::image::{Rgb, Rgba};
use crate::draw::painter::{Painter, Shape, Ui};
use crate::num::py_round;
use crate::palette::{Palette, mix};

/// One logical pixel, but at least one physical.
pub fn thin(look: &Look) -> f64 {
    py_round(look.scale).max(1.0)
}

pub struct Card<'a> {
    pub look: &'a Look,
    pub pal: &'a Palette,
    /// Blurred wallpaper behind the whole picture; None: no wallpaper.
    pub behind: Option<&'a Rgb>,
}

impl Card<'_> {
    /// Tell the painter how buttons on this card look.
    pub fn prepare(&self, p: &mut Painter) {
        let (glass, light) = (self.look.background == Background::Glass && self.behind.is_some(), self.look.light);
        p.style.see = self.look.background != Background::Solid;
        if self.look.ui == Ui::Neu {
            // dark glass: see-through buttons, no sheen (as in RYOCS)
            p.style.glass = glass && light;
            p.style.clear = self.look.background == Background::Clear || glass && !light;
            (p.style.surf, p.style.hi, p.style.lo) = (self.pal["surface"], self.pal["hi"], self.pal["lo"]);
        }
    }

    pub fn draw(&self, p: &mut Painter, img: &mut Rgba, s: Shape) {
        self.prepare(p);
        if self.look.ui == Ui::Neu {
            return self.draw_neu(p, img, s);
        }
        let surface = self.pal["surface"];
        let (x, y, w, h) = s.pixels();
        match (self.look.background, self.behind) {
            (Background::Clear, _) => {
                p.rr(img, s, surface, 150);
                self.border(p, img, s);
            }
            (Background::Glass, Some(behind)) => {
                let behind = behind.crop(x, y, x + w, y + h);
                let tone = Rgb::new(behind.w, behind.h, surface);
                let mut layer = behind.blend(&tone, if self.look.light { 0.5 } else { 0.58 }).to_rgba();
                layer.set_alpha(&p.shape_mask(layer.w, layer.h, s.moved(-x as f64, -y as f64)));
                img.composite(&layer, x, y);
                self.border(p, img, s);
            }
            _ if self.look.ui == Ui::Shadcn => {
                // 1 px border + flat fill
                p.rr(img, s, self.pal["border"], 255);
                p.rr(img, s.inset(thin(self.look)), surface, 255);
            }
            _ => p.rr(img, s, surface, 255),
        }
    }

    /// Neumorphic card: flat RYOCS background. Glass: the wallpaper in the theme's glass tone plus
    /// the RYOCS glass sheen (light only, as in RYOCS); translucent: see-through.
    fn draw_neu(&self, p: &mut Painter, img: &mut Rgba, s: Shape) {
        let opaque = |[r, g, b]: [u8; 3]| [r, g, b, 255];
        let (x, y, w, h) = s.pixels();
        let mut layer = Rgba::new(w as usize, h as usize, opaque(self.pal["surface"]));
        if let Some(behind) = self.behind.filter(|_| self.look.background == Background::Glass) {
            let behind = behind.crop(x, y, x + w, y + h).to_rgba();
            layer = if self.look.light {
                // RYOCS glass: --bg is the glass tone with 30% white
                let tone = mix(self.pal["cz"], [255; 3], 0.3);
                behind.blend(&Rgba::new(behind.w, behind.h, opaque(tone)), 0.45)
            } else {
                behind.blend(&layer, 0.58)
            };
        }
        let mask = p.shape_mask(layer.w, layer.h, s.moved(-x as f64, -y as f64));
        if self.look.background == Background::Clear {
            layer.set_alpha(&mask.fade(150));
        } else {
            layer.set_alpha(&mask);
        }
        img.composite(&layer, x, y);
        if p.style.glass {
            p.neu_glass(img, s);
        }
    }

    /// In shadcn, glass / translucent cards get a thin border too (outline only).
    fn border(&self, p: &mut Painter, img: &mut Rgba, s: Shape) {
        if self.look.ui != Ui::Shadcn {
            return;
        }
        let (x, y, w, h) = s.pixels();
        let local = Shape { r: s.r.min(p.style.r), ..s.moved(-x as f64, -y as f64) };
        let outer = p.shape_mask(w as usize, h as usize, local);
        let inner = p.shape_mask(w as usize, h as usize, local.inset(thin(self.look)));
        img.composite(&Rgba::solid(self.pal["border"], &outer.subtract(&inner)), x, y);
    }
}
