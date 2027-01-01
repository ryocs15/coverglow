//! The widget's picture. Everything is laid out in logical pixels (380 wide) and drawn at `scale`
//! physical pixels each.

pub(crate) mod card;
mod list;
mod lyrics;
mod mini;
mod normal;
mod recap;
mod share;
mod stats;
mod toast;

pub use list::{Body, ListRow, ListView, Tab, Thumb};
pub use lyrics::LyricsView;
pub use mini::MINI_H;
pub use stats::{StatsView, Top};
pub use toast::{MESSAGE, Message, SongToast, TOAST, TOAST_NEXT, ToastButtons, ToastLabel, toast_buttons};

use crate::draw::image::{Rgb, Rgba};
use crate::draw::painter::{Painter, Shape, Style, Ui};
use crate::draw::quantize::seed_from_image;
use crate::draw::text::{FontDirs, IconFont, TextFont, Weight};
use crate::lang::Lang;
use crate::num::py_round;
use crate::summary::Period;
use crate::palette::{self, DEFAULT_SEED, Palette, Rgb as Color, Seed};
use std::collections::HashMap;

pub const W: f64 = 380.0;
/// Height of the card without the list below it.
pub const MAIN_H: f64 = 268.0;
/// Progress bar: from, to, middle.
pub const BAR_X0: f64 = 24.0;
pub const BAR_X1: f64 = W - 24.0;
const BAR_CY: f64 = 160.0;
/// The strip that is redrawn while a song plays.
const STRIP_Y0: f64 = 144.0;
const STRIP_Y1: f64 = 194.0;
/// Height with the list at its longest: the window is made this large once.
pub const TOTAL_H: f64 = MAIN_H + list::GAP + list::HEAD + 5.0 * list::ROW + list::PAD;
/// Where the rows of the list begin.
pub const LIST_TOP: f64 = MAIN_H + list::GAP + list::HEAD;
/// Corner radius of the card.
pub const CARD_R: f64 = 28.0;
/// Length of a wave of the progress bar; its height is given with each frame.
pub const LAM: f64 = 36.0;
const CTRL_CY: f64 = 228.0;
const CX: f64 = W / 2.0;

/// Segoe Fluent Icons.
pub(crate) mod icon {
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{E769}';
    pub const PREV: char = '\u{E892}';
    pub const NEXT: char = '\u{E893}';
    pub const SHUFFLE: char = '\u{E8B1}';
    pub const REPEAT: char = '\u{E8EE}';
    pub const REPEAT_ONE: char = '\u{E8ED}';
    pub const MUSIC: char = '\u{E8D6}';
    pub const OPEN: char = '\u{E8A7}';
    pub const INFO: char = '\u{E946}';
    pub const VOLUME: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
    pub const HEART: char = '\u{EB51}';
    pub const HEART_FULL: char = '\u{EB52}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const CALENDAR: char = '\u{E787}';
}

/// What a click hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Art,
    Like,
    /// The "Spotify is closed" chip.
    Open,
    Artist,
    Album,
    Seek,
    Shuffle,
    Repeat,
    Prev,
    Play,
    Next,
    // the list below
    Tab(Tab),
    Collapse,
    /// The button that logs in to Spotify.
    Connect,
    /// A row of the list, from the top.
    Row(usize),
    /// A line of the lyrics.
    Line(usize),
    /// Timing of the lyrics.
    Earlier,
    InTime,
    Later,
    // the Stats tab
    Period(Period),
    /// From an opened month to its year, from a year to all time.
    PeriodUp,
    Bar(usize),
    Top(Top),
    TopRow(usize),
    /// The most played song on this day last year.
    LastYear,
    /// Search in the listening history.
    SearchHistory,
    /// The summary of the opened year.
    Recap,
}

/// A clickable area in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct HitBox {
    pub hit: Hit,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Song<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Track<'a> {
    Live(Song<'a>),
    /// Spotify is closed: the last song played.
    Offline(Song<'a>),
    None,
}

/// Everything the picture depends on besides the look, the cover and the progress.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub track: Track<'a>,
    pub playing: bool,
    pub shuffle: bool,
    /// 0 off, 1 this song, 2 the list.
    pub repeat: u8,
    pub liked: bool,
    /// Connected to Spotify, with permission to change likes.
    pub can_like: bool,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    /// Percent; shown over the cover for a moment after a change.
    pub volume: Option<u8>,
    /// Minutes left on the sleep timer; 0: until the song ends.
    pub sleep_min: Option<u32>,
    /// Corner radius of the play button: 28 playing, 16 paused, between while it changes.
    pub play_r: f64,
    /// The card below; None: switched off.
    pub list: Option<&'a ListView>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    Solid,
    /// Blurred wallpaper.
    Glass,
    /// Translucent.
    Clear,
}

impl Background {
    pub fn from_config(name: &str) -> Background {
        match name {
            "glass" => Background::Glass,
            "clear" => Background::Clear,
            _ => Background::Solid,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub ui: Ui,
    pub light: bool,
    /// None: the colour comes from the cover.
    pub accent: Option<Seed>,
    pub background: Background,
    /// Physical pixels per logical pixel: display scaling times the chosen size.
    pub scale: f64,
    pub lang: Lang,
}

/// The progress strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    /// Played part, 0 to 1.
    pub frac: f64,
    /// Shown times in seconds.
    pub shown: f64,
    pub end: f64,
    /// Height and position of the wave.
    pub amp: f64,
    pub phase: f64,
    /// The mouse is on the bar or drags it.
    pub active: bool,
}

/// The colours for a look and the colour taken from the cover.
pub fn scheme(look: &Look, cover: Seed) -> Palette {
    match look.ui {
        Ui::Material => palette::build_scheme(look.accent.unwrap_or(cover), look.light),
        // from the cover: the shadcn colour theme nearest to it
        Ui::Shadcn if look.accent.is_none() => {
            palette::build_shadcn(look.light, None, palette::pick_shadcn(cover))
        }
        Ui::Shadcn => palette::build_shadcn(look.light, look.accent, None),
        Ui::Neu => palette::build_neu(look.light, cover),
    }
}

struct Fonts {
    status: TextFont,
    title: TextFont,
    artist: TextFont,
    album: TextFont,
    time: TextFont,
    mini_title: TextFont,
    button: TextFont,
    body: TextFont,
    tiny: TextFont,
}

/// Chooses a font, for Widget::text.
type Pick = fn(&mut Fonts) -> &mut TextFont;

impl Fonts {
    fn new(dirs: &FontDirs, look: &Look) -> Fonts {
        let font = |weight, px| TextFont::new(dirs, look.ui, weight, px, look.scale);
        Fonts {
            status: font(Weight::Semibold, 11.0),
            title: font(Weight::Semibold, 19.0),
            artist: font(Weight::Regular, 14.0),
            album: font(Weight::Regular, 12.0),
            time: font(Weight::Regular, 12.0),
            mini_title: font(Weight::Semibold, 15.0),
            button: font(Weight::Semibold, 13.0),
            body: font(Weight::Regular, 13.0),
            tiny: font(Weight::Regular, 10.0),
        }
    }
}

pub struct Widget {
    look: Look,
    mini: bool,
    dirs: FontDirs,
    painter: Painter,
    pal: Palette,
    seed: Seed,
    cover: Option<Rgb>,
    /// The cover as shown: 120 logical pixels (mini mode: 56), round corners.
    art: Option<Rgba>,
    /// Blurred wallpaper behind the widget.
    glass: Option<Rgb>,
    /// The empty cards as last drawn, until their look changes.
    cards: Vec<(Shape, Rgba)>,
    fonts: Fonts,
    icons: HashMap<u32, IconFont>,
    /// Drawn waves by height (in quarters) and colour.
    waves: HashMap<(i32, Color), Rgba>,
    /// Mini mode's title, if it is too long.
    marquee: Option<mini::Marquee>,
}

impl Widget {
    pub fn new(look: Look, dirs: FontDirs) -> Widget {
        let mut w = Widget {
            look,
            mini: false,
            painter: Painter::new(Style::new(look.ui, look.scale)),
            pal: Palette::new(),
            seed: DEFAULT_SEED,
            cover: None,
            art: None,
            glass: None,
            cards: Vec::new(),
            fonts: Fonts::new(&dirs, &look),
            icons: HashMap::new(),
            waves: HashMap::new(),
            marquee: None,
            dirs,
        };
        w.recolor();
        w
    }

    pub fn set_look(&mut self, look: Look) {
        if look == self.look {
            return;
        }
        if (look.ui, look.scale) != (self.look.ui, self.look.scale) {
            self.painter = Painter::new(Style::new(look.ui, look.scale));
            self.fonts = Fonts::new(&self.dirs, &look);
            self.icons.clear();
            self.waves.clear();
        }
        self.look = look;
        self.recolor();
        self.fit_cover();
    }

    pub fn set_mini(&mut self, mini: bool) {
        if mini != self.mini {
            self.mini = mini;
            self.marquee = None;
            self.fit_cover();
        }
    }

    /// Height of everything shown, in logical pixels.
    pub fn height(&self, list: Option<&ListView>) -> f64 {
        match list {
            _ if self.mini => MINI_H,
            Some(list) => list.bottom(),
            None => MAIN_H,
        }
    }

    /// A cover as shown in a row of the list.
    pub fn thumb(&mut self, cover: &Rgb) -> Rgba {
        let s = self.look.scale;
        self.painter.rounded_image(cover, py_round(40.0 * s) as usize, 10.0 * s)
    }

    pub fn set_cover(&mut self, cover: Option<Rgb>) {
        self.seed = cover.as_ref().map_or(DEFAULT_SEED, seed_from_image);
        self.cover = cover;
        self.recolor();
        self.fit_cover();
    }

    pub fn cover(&self) -> Option<&Rgb> {
        self.cover.as_ref()
    }

    /// The blurred wallpaper behind the widget, as large as the picture; None if there is none.
    pub fn set_glass(&mut self, behind: Option<Rgb>) {
        if behind != self.glass {
            self.glass = behind;
            self.cards.clear();
        }
    }

    /// Hue and saturation of the cover.
    pub fn seed(&self) -> Seed {
        self.seed
    }

    pub fn palette(&self) -> &Palette {
        &self.pal
    }

    /// Other colours for now, e.g. on the way to a new look; set_look and set_cover choose anew.
    pub fn set_palette(&mut self, pal: Palette) {
        self.pal = pal;
        self.waves.clear();
        self.cards.clear();
    }

    fn recolor(&mut self) {
        self.pal = scheme(&self.look, self.seed);
        self.cards.clear();
        if self.look.ui == Ui::Neu {
            (self.painter.style.hi, self.painter.style.lo) = (self.pal["hi"], self.pal["lo"]);
        }
    }

    fn fit_cover(&mut self) {
        let s = self.look.scale;
        let (size, r) = if self.mini { (56.0, 16.0) } else { (120.0, 20.0) };
        let art = |c| self.painter.rounded_image(c, py_round(size * s) as usize, r * s);
        self.art = self.cover.as_ref().map(art);
    }

    /// Logical to physical pixels.
    fn x(&self, v: f64) -> f64 {
        v * self.look.scale
    }
}
