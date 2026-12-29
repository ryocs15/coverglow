//! Colours: Material You, shadcn/ui and Neumorphic palettes, all following the album cover.

use crate::num::py_round_u8;
use indexmap::IndexMap;

pub type Rgb = [u8; 3];
/// Role name ("primary", "surface", ...) to colour.
pub type Palette = IndexMap<&'static str, Rgb>;
/// Hue and saturation, 0..1.
pub type Seed = (f64, f64);
type Oklch = (f64, f64, f64);

pub const DEFAULT_SEED: Seed = (0.39, 0.70); // Spotify green

/// Fixed colour choices.
pub const ACCENTS: [(&str, Seed); 8] = [
    ("green", (0.39, 0.7)),
    ("blue", (0.6, 0.65)),
    ("purple", (0.75, 0.55)),
    ("pink", (0.92, 0.6)),
    ("red", (0.0, 0.65)),
    ("orange", (0.07, 0.8)),
    ("teal", (0.48, 0.6)),
    ("mono", (0.0, 0.0)),
];

// shadcn/ui v4 "zinc" theme: github.com/shadcn-ui/ui, apps/v4/registry/themes.ts.
// "strong" is chart-4: the track / empty bar tone.
const ZINC_LIGHT: [(&str, Oklch); 13] = [
    ("background", (1.0, 0.0, 0.0)),
    ("foreground", (0.141, 0.005, 285.823)),
    ("card", (1.0, 0.0, 0.0)),
    ("primary", (0.21, 0.006, 285.885)),
    ("primary-foreground", (0.985, 0.0, 0.0)),
    ("secondary", (0.967, 0.001, 286.375)),
    ("secondary-foreground", (0.21, 0.006, 285.885)),
    ("muted-foreground", (0.552, 0.016, 285.938)),
    ("accent", (0.967, 0.001, 286.375)),
    ("accent-foreground", (0.21, 0.006, 285.885)),
    ("border", (0.92, 0.004, 286.32)),
    ("ring", (0.705, 0.015, 286.067)),
    ("strong", (0.92, 0.004, 286.32)),
];

const ZINC_DARK: [(&str, Oklch); 12] = [
    ("background", (0.141, 0.005, 285.823)),
    ("foreground", (0.985, 0.0, 0.0)),
    ("card", (0.21, 0.006, 285.885)),
    ("primary", (0.92, 0.004, 286.32)),
    ("primary-foreground", (0.21, 0.006, 285.885)),
    ("secondary", (0.274, 0.006, 286.033)),
    ("secondary-foreground", (0.985, 0.0, 0.0)),
    ("muted-foreground", (0.705, 0.015, 286.067)),
    ("accent", (0.274, 0.006, 286.033)),
    ("accent-foreground", (0.985, 0.0, 0.0)),
    ("ring", (0.552, 0.016, 285.938)),
    ("strong", (0.37, 0.013, 285.805)),
];

#[rustfmt::skip]
/// shadcn/ui v4 colour themes (same themes.ts): light primary, light primary-foreground, dark
/// primary, dark primary-foreground. "From cover" picks the one nearest to the cover.
const SHADCN_THEMES: [(&str, [Oklch; 4]); 17] = [
    ("amber", [(0.555, 0.163, 48.998), (0.987, 0.022, 95.277), (0.473, 0.137, 46.201), (0.987, 0.022, 95.277)]),
    ("blue", [(0.488, 0.243, 264.376), (0.97, 0.014, 254.604), (0.424, 0.199, 265.638), (0.97, 0.014, 254.604)]),
    ("cyan", [(0.52, 0.105, 223.128), (0.984, 0.019, 200.873), (0.45, 0.085, 224.283), (0.984, 0.019, 200.873)]),
    ("emerald", [(0.508, 0.118, 165.612), (0.979, 0.021, 166.113), (0.432, 0.095, 166.913), (0.979, 0.021, 166.113)]),
    ("fuchsia", [(0.518, 0.253, 323.949), (0.977, 0.017, 320.058), (0.452, 0.211, 324.591), (0.977, 0.017, 320.058)]),
    ("green", [(0.527, 0.154, 150.069), (0.982, 0.018, 155.826), (0.448, 0.119, 151.328), (0.982, 0.018, 155.826)]),
    ("indigo", [(0.457, 0.24, 277.023), (0.962, 0.018, 272.314), (0.398, 0.195, 277.366), (0.962, 0.018, 272.314)]),
    ("lime", [(0.841, 0.238, 128.85), (0.405, 0.101, 131.063), (0.768, 0.233, 130.85), (0.405, 0.101, 131.063)]),
    ("orange", [(0.553, 0.195, 38.402), (0.98, 0.016, 73.684), (0.47, 0.157, 37.304), (0.98, 0.016, 73.684)]),
    ("pink", [(0.525, 0.223, 3.958), (0.971, 0.014, 343.198), (0.459, 0.187, 3.815), (0.971, 0.014, 343.198)]),
    ("purple", [(0.496, 0.265, 301.924), (0.977, 0.014, 308.299), (0.438, 0.218, 303.724), (0.977, 0.014, 308.299)]),
    ("red", [(0.505, 0.213, 27.518), (0.971, 0.013, 17.38), (0.444, 0.177, 26.899), (0.971, 0.013, 17.38)]),
    ("rose", [(0.514, 0.222, 16.935), (0.969, 0.015, 12.422), (0.455, 0.188, 13.697), (0.969, 0.015, 12.422)]),
    ("sky", [(0.5, 0.134, 242.749), (0.977, 0.013, 236.62), (0.443, 0.11, 240.79), (0.977, 0.013, 236.62)]),
    ("teal", [(0.511, 0.096, 186.391), (0.984, 0.014, 180.72), (0.437, 0.078, 188.216), (0.984, 0.014, 180.72)]),
    ("violet", [(0.491, 0.27, 292.581), (0.969, 0.016, 293.756), (0.432, 0.232, 292.759), (0.969, 0.016, 293.756)]),
    ("yellow", [(0.852, 0.199, 91.936), (0.421, 0.095, 57.708), (0.795, 0.184, 86.047), (0.421, 0.095, 57.708)]),
];

struct NeuTheme {
    name: &'static str,
    dark: bool,
    /// background, light shadow, dark shadow, text, muted text, line, accent
    colors: [&'static str; 7],
    glass: &'static str,
}

/// Neumorphic (soft UI): the themes of RYOCS. The one whose accent hue is nearest to the album
/// cover is used; grey covers get the base theme (dark: graphite).
#[rustfmt::skip]
const NEU_THEMES: [NeuTheme; 14] = [
    NeuTheme { name: "base", dark: false, colors: ["#e9eaec", "#ffffff", "#c5c7cc", "#4a4d55", "#65686f", "#dcdde1", "#8fb996"], glass: "#e9ecf1" },
    NeuTheme { name: "sand", dark: false, colors: ["#ece6dc", "#fffaf2", "#cfc6b6", "#4d463c", "#6d6355", "#ddd5c7", "#c98b55"], glass: "#ebe4d8" },
    NeuTheme { name: "ice", dark: false, colors: ["#e4ebf2", "#fbfdff", "#c3ccd8", "#3f4a57", "#5d6978", "#d3dce6", "#5f95c9"], glass: "#e3eaf3" },
    NeuTheme { name: "sage", dark: false, colors: ["#e3e9e2", "#fafdf9", "#c3cdc2", "#3f4a40", "#5d695d", "#d3dbd2", "#5e9468"], glass: "#e2e9e1" },
    NeuTheme { name: "lavender", dark: false, colors: ["#e8e5ef", "#fdfcff", "#c9c4d6", "#49445a", "#686279", "#dad6e4", "#9a85c9"], glass: "#e7e3ef" },
    NeuTheme { name: "rose", dark: false, colors: ["#efe4e4", "#fffafa", "#d2c3c3", "#574547", "#736062", "#e1d3d3", "#c27b88"], glass: "#eee2e3" },
    NeuTheme { name: "mint", dark: false, colors: ["#e2eeea", "#fafffd", "#c1d2cc", "#38494a", "#576a68", "#d0e0da", "#3f9d8a"], glass: "#e1ede9" },
    NeuTheme { name: "peach", dark: false, colors: ["#f1e6df", "#fffaf6", "#d6c5ba", "#54453c", "#725f53", "#e4d5cb", "#e08e6d"], glass: "#f0e4dc" },
    NeuTheme { name: "night", dark: true, colors: ["#252b38", "#2f3646", "#1a1f29", "#d8deea", "#9aa4b8", "#343c4d", "#7fb0e6"], glass: "#e9ecf1" },
    NeuTheme { name: "forest", dark: true, colors: ["#232a26", "#2c3530", "#19201c", "#d6e0d9", "#96a59c", "#313b35", "#8fb996"], glass: "#e9ecf1" },
    NeuTheme { name: "coffee", dark: true, colors: ["#2d2723", "#38302b", "#211c19", "#e6dcd3", "#ab9c8f", "#3d342e", "#d08c5e"], glass: "#e9ecf1" },
    NeuTheme { name: "graphite", dark: true, colors: ["#1c1d20", "#25272b", "#121315", "#e4e5e8", "#9a9da5", "#2a2c31", "#d6d8dd"], glass: "#e9ecf1" },
    NeuTheme { name: "ocean", dark: true, colors: ["#1f2b31", "#29373e", "#151e22", "#d5e3e8", "#93a9b1", "#2c3a41", "#5cc0c7"], glass: "#e9ecf1" },
    NeuTheme { name: "plum", dark: true, colors: ["#2b2330", "#362c3c", "#1e1822", "#e6dbe9", "#ab9cb1", "#3a3040", "#c58fd6"], glass: "#e9ecf1" },
];

/// Python's colorsys.rgb_to_hls, channels 0..1.
pub fn rgb_to_hls([r, g, b]: [f64; 3]) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (sum, range) = (max + min, max - min);
    let l = sum / 2.0;
    if max == min {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 { range / sum } else { range / (2.0 - max - min) };
    let (rc, gc, bc) = ((max - r) / range, (max - g) / range, (max - b) / range);
    let h = if r == max {
        bc - gc
    } else if g == max {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    ((h / 6.0).rem_euclid(1.0), l, s)
}

/// Python's colorsys.hls_to_rgb.
pub fn hls_to_rgb(h: f64, l: f64, s: f64) -> [f64; 3] {
    if s == 0.0 {
        return [l; 3];
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let m1 = 2.0 * l - m2;
    [h + 1.0 / 3.0, h, h - 1.0 / 3.0].map(|hue| {
        let hue = hue.rem_euclid(1.0);
        if hue < 1.0 / 6.0 {
            m1 + (m2 - m1) * hue * 6.0
        } else if hue < 0.5 {
            m2
        } else if hue < 2.0 / 3.0 {
            m1 + (m2 - m1) * (2.0 / 3.0 - hue) * 6.0
        } else {
            m1
        }
    })
}

fn to_rgb(c: [f64; 3]) -> Rgb {
    c.map(|v| py_round_u8(v * 255.0))
}

fn hue_of(c: Rgb) -> f64 {
    rgb_to_hls(c.map(|v| v as f64 / 255.0)).0
}

/// "#rrggbb" to a colour; only used on constants and values the app wrote itself.
pub fn hexc(h: &str) -> Rgb {
    [1, 3, 5].map(|i| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0))
}

/// CSS oklch() to sRGB.
pub fn oklch(l: f64, c: f64, h: f64) -> Rgb {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    to_rgb(
        [
            4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
            -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
            -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
        ]
        .map(|c| {
            let c = c.clamp(0.0, 1.0);
            if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
        }),
    )
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| {
        let (a, b) = (a[i] as f64, b[i] as f64);
        py_round_u8(a + (b - a) * t)
    })
}

/// WCAG relative luminance.
pub fn lum(c: Rgb) -> f64 {
    let [r, g, b] = c.map(|v| {
        let x = v as f64 / 255.0;
        if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// fg moved towards `toward` (the text colour) until small text has `need`:1 contrast on bg.
pub fn readable(fg: Rgb, bg: Rgb, toward: Rgb, need: f64) -> Rgb {
    let lb = lum(bg);
    (0..=10)
        .map(|i| mix(fg, toward, i as f64 / 10.0))
        .find(|c| {
            let lc = lum(*c);
            (lc.max(lb) + 0.05) / (lc.min(lb) + 0.05) >= need
        })
        .unwrap_or(toward)
}

/// Only the roles both palettes have (neu has extra hi / lo).
pub fn mix_scheme(a: &Palette, b: &Palette, t: f64) -> Palette {
    a.iter().filter_map(|(k, ca)| Some((*k, mix(*ca, *b.get(k)?, t)))).collect()
}

/// Material You.
pub fn build_scheme((h, s): Seed, light: bool) -> Palette {
    let sp = if s >= 0.15 { s.clamp(0.40, 0.85) } else { s * 0.6 };
    let sn = sp * 0.28; // low saturation for neutral surfaces
    let tone = |tone: f64, sat: f64| to_rgb(hls_to_rgb(h, tone / 100.0, sat));
    let white = [255; 3];
    // role, light, dark
    [
        ("primary", tone(40.0, sp), tone(80.0, sp)),
        ("on_primary", white, tone(18.0, sp)),
        ("primary_container", tone(88.0, sp), tone(30.0, sp * 0.8)),
        ("on_primary_container", tone(15.0, sp), tone(90.0, sp)),
        ("secondary_container", tone(88.0, sp * 0.35), tone(26.0, sp * 0.35)),
        ("on_secondary_container", tone(16.0, sp * 0.35), tone(90.0, sp * 0.35)),
        ("surface", tone(95.0, sn), tone(11.0, sn)),
        ("surface_high", tone(91.0, sn), tone(16.0, sn)),
        ("surface_highest", tone(87.0, sn), tone(23.0, sn)),
        ("on_surface", tone(10.0, sn), tone(92.0, sn)),
        ("on_surface_variant", tone(32.0, sn), tone(76.0, sn)),
        ("outline", tone(55.0, sn), tone(55.0, sn)),
        ("border", tone(85.0, sn), tone(24.0, sn)),
    ]
    .into_iter()
    .map(|(k, l, d)| (k, if light { l } else { d }))
    .collect()
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

/// The first item with the smallest distance, like Python's min().
fn nearest<T>(items: impl Iterator<Item = (T, f64)>) -> Option<T> {
    items.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(item, _)| item)
}

/// shadcn colour theme for a cover colour; None (plain zinc) for grey covers.
pub fn pick_shadcn((h, sat): Seed) -> Option<&'static str> {
    if sat < 0.15 {
        return None;
    }
    nearest(SHADCN_THEMES.iter().map(|(name, [(l, c, hue), ..])| {
        (*name, hue_distance(hue_of(oklch(*l, *c, *hue)), h))
    }))
}

/// shadcn/ui 'zinc' theme (neutral). theme: one of its colour themes; else if accent is given it
/// becomes the primary colour, otherwise black / white.
pub fn build_shadcn(light: bool, accent: Option<Seed>, theme: Option<&str>) -> Palette {
    let zinc: &[(&str, Oklch)] = if light { &ZINC_LIGHT } else { &ZINC_DARK };
    let mut t: IndexMap<&str, Rgb> = zinc.iter().map(|(k, (l, c, h))| (*k, oklch(*l, *c, *h))).collect();
    if !light {
        // dark theme border: white 10% (on top of the card background)
        t.insert("border", mix(t["card"], [255; 3], 0.10));
    }
    let mut p: Palette = [
        ("surface", "card"),
        ("surface_high", "secondary"),
        ("surface_highest", "strong"),
        ("on_surface", "foreground"),
        ("on_surface_variant", "muted-foreground"),
        ("outline", "ring"),
        ("primary", "primary"),
        ("on_primary", "primary-foreground"),
        ("border", "border"),
        ("primary_container", "accent"),
        ("on_primary_container", "accent-foreground"),
        ("secondary_container", "secondary"),
        ("on_secondary_container", "secondary-foreground"),
    ]
    .into_iter()
    .map(|(role, name)| (role, t[name]))
    .collect();
    if let Some((h, s)) = accent.filter(|a| a.1 > 0.05) {
        let l = if light { 0.48 } else { 0.62 };
        p.insert("primary", to_rgb(hls_to_rgb(h, l, s.clamp(0.55, 0.85))));
        p.insert("on_primary", if light { [255; 3] } else { hexc("#09090b") });
    }
    if let Some((_, colors)) = SHADCN_THEMES.iter().find(|(name, _)| Some(*name) == theme) {
        let [pl, fl, pd, fd] = colors.map(|(l, c, h)| oklch(l, c, h));
        p.insert("primary", if light { pl } else { pd });
        p.insert("on_primary", if light { fl } else { fd });
    }
    p
}

fn neu_theme((h, sat): Seed, light: bool) -> &'static NeuTheme {
    let named = |name: &str| NEU_THEMES.iter().find(|t| t.name == name);
    let grey = if light { "base" } else { "graphite" };
    // Graphite is only for grey covers
    let fitting = NEU_THEMES.iter().filter(|t| t.dark != light && t.name != "graphite");
    let found = if sat < 0.15 {
        named(grey)
    } else {
        nearest(fitting.map(|t| (t, hue_distance(hue_of(hexc(t.colors[6])), h))))
    };
    found.unwrap_or(&NEU_THEMES[0])
}

/// RYOCS theme for a cover colour.
pub fn pick_neu(seed: Seed, light: bool) -> &'static str {
    neu_theme(seed, light).name
}

pub fn build_neu(light: bool, seed: Seed) -> Palette {
    let theme = neu_theme(seed, light);
    let [bg, hi, lo, text, muted, line, accent] = theme.colors.map(hexc);
    // text on the accent: white if it reaches 4.5:1, else the accent darkened (RYOCS --yeYazi)
    let l = lum(accent);
    let on_accent = if 1.05 / (l + 0.05) >= 4.5 {
        [255; 3]
    } else {
        mix(accent, [0; 3], if l > 0.35 { 0.72 } else { 0.85 })
    };
    [
        ("surface", bg),
        ("surface_high", bg),
        ("surface_highest", line),
        ("secondary_container", bg),
        ("on_secondary_container", text),
        ("primary_container", accent),
        ("primary", accent),
        ("on_surface", text),
        ("on_surface_variant", muted),
        ("outline", muted),
        ("border", line),
        ("hi", hi),
        ("lo", lo),
        ("cz", hexc(theme.glass)),
        ("on_primary", on_accent),
        ("on_primary_container", on_accent),
    ]
    .into_iter()
    .collect()
}

/// Seed of a fixed colour choice; None for "auto" (from the cover) and unknown names.
pub fn accent(name: &str) -> Option<Seed> {
    ACCENTS.iter().find(|(n, _)| *n == name).map(|(_, seed)| *seed)
}
