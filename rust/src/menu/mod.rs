//! The right-click menu: what is on each page. Rows are made anew from the app's state for every
//! drawing; a click gives the Action the app carries out.

pub mod panel;

use crate::config::Config;
use crate::fmt::{fmt_decimal, fmt_percent};
use crate::lang::{Lang, t_in};
use crate::palette::{ACCENTS, Seed};
use crate::update::APP_VERSION;
use crate::web::Devices;
use crate::win::hotkeys::{SHORTCUTS, chosen};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Main,
    Look,
    Widget,
    Notifications,
    Keys,
    Duck,
    Sleep,
    Alarm,
    Language,
    Share,
    Devices,
    Account,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(Page),
    Back,
    /// A setting and its new value.
    Set(&'static str, Value),
    Scale(f64),
    Mini,
    Startup(bool),
    Language(Lang),
    /// Minutes; 0 switches it off.
    Sleep(u32),
    /// Until the song ends.
    SleepAfterSong,
    Alarm(bool),
    /// Choose the alarm's time in a window.
    AlarmTime,
    /// Find a song on Spotify.
    Search,
    /// Search in the listening history.
    SearchHistory,
    Import,
    DeleteImport,
    /// Log in to Spotify, also once more.
    Connect,
    Disconnect,
    /// Play on the device with this id.
    Transfer(String),
    /// Lower Spotify while this app makes sound, or don't.
    DuckApp(String, bool),
    /// Wait for the new keys of the shortcut with this number.
    ChangeKeys(usize),
    ResetKeys,
    PreviewToast,
    ShareLink,
    ShareCard,
    OpenSpotify,
    /// Install the newer version.
    Update,
    Quit,
}

/// The round-cornered buttons at the top.
#[derive(Clone, Debug)]
pub struct Quick {
    pub icon: char,
    pub label: String,
    pub on: bool,
    pub action: Action,
}

/// What stands at the right end of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    None,
    /// Opens a page.
    Arrow,
    Switch(bool),
    /// The chosen one of several.
    Check(bool),
    /// Only its value, to be changed with a click.
    Value,
}

#[derive(Clone, Debug)]
pub enum Row {
    Quick(Vec<Quick>),
    Title(String),
    Header(String),
    Line,
    Info { label: String, value: String },
    /// action None: greyed out.
    Item { icon: Option<char>, label: String, value: String, tail: Tail, action: Option<Action> },
    /// One of several values side by side.
    Choice { label: String, options: Vec<(String, Action)>, selected: Option<usize>, disabled: bool },
    /// Colours; None: from the cover.
    Swatches { label: String, options: Vec<(Option<Seed>, Action)>, selected: Option<usize> },
}

pub struct MenuState<'a> {
    pub cfg: &'a Config,
    pub lang: Lang,
    pub mini: bool,
    /// The shortcut that waits for its new keys, and whether the last ones were in use.
    pub shortcut: Option<(usize, bool)>,
    /// Minutes left (0: until the song ends), and the choice that was made.
    pub sleep_min: Option<u32>,
    pub sleep_choice: u32,
    /// Programs (file names) that may lower Spotify while they make sound.
    pub apps: Vec<String>,
    /// Does it start with Windows? None: this build must not.
    pub startup: Option<bool>,
    /// The newer version that can be installed.
    pub update: Option<&'a str>,
    /// Logged in to Spotify.
    pub connected: bool,
    pub devices: Devices,
    /// There is data from Spotify's export.
    pub imported: bool,
}

const SIZES: [(&str, f64); 4] = [("size_s", 0.75), ("size_m", 0.85), ("size_n", 1.0), ("size_l", 1.15)];

/// Segoe Fluent Icons.
pub mod icon {
    pub const SEARCH: char = '\u{E721}';
    pub const MINI: char = '\u{E73F}';
    pub const LOCK: char = '\u{E72E}';
    pub const SHARE: char = '\u{E72D}';
    pub const OPEN: char = '\u{E8A7}';
    pub const LOOK: char = '\u{E771}';
    pub const WIDGET: char = '\u{E80A}';
    pub const BELL: char = '\u{EA8F}';
    pub const MOON: char = '\u{E708}';
    pub const CLOCK: char = '\u{E823}';
    pub const DEVICE: char = '\u{E7F5}';
    pub const HISTORY: char = '\u{E81C}';
    pub const SPEAKER: char = '\u{E767}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const PERSON: char = '\u{E77B}';
    pub const GLOBE: char = '\u{E774}';
    pub const CLOSE: char = '\u{E711}';
    pub const LINK: char = '\u{E71B}';
    pub const PICTURE: char = '\u{E91B}';
    pub const IMPORT: char = '\u{E8B5}';
}

fn choice(label: String, options: Vec<(String, Action)>, selected: Option<usize>) -> Row {
    Row::Choice { label, options, selected, disabled: false }
}

/// The row, greyed out unless `on`.
fn only_if(on: bool, row: Row) -> Row {
    match row {
        _ if on => row,
        Row::Item { icon, label, value, tail, .. } => Row::Item { icon, label, value, tail, action: None },
        Row::Choice { label, options, selected, .. } => Row::Choice { label, options, selected, disabled: true },
        other => other,
    }
}

impl MenuState<'_> {
    fn t(&self, key: &str) -> String {
        t_in(self.lang, key, &[])
    }

    /// A text without the remark in brackets.
    fn short(&self, key: &str) -> String {
        self.t(key).split(" (").next().unwrap_or_default().into()
    }

    fn get(&self, key: &str) -> Value {
        self.cfg.get(key).unwrap_or_default()
    }

    fn on(&self, key: &str) -> bool {
        self.get(key) == true
    }

    fn number(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or_default()
    }

    fn on_off(&self, on: bool) -> String {
        self.t(if on { "on" } else { "off" })
    }

    fn header(&self, key: &str) -> Row {
        Row::Header(self.t(key))
    }

    fn info(&self, key: &str) -> Row {
        Row::Info { label: self.t(key), value: String::new() }
    }

    fn page(&self, icon: char, key: &str, value: String, page: Page) -> Row {
        let action = Some(Action::Open(page));
        Row::Item { icon: Some(icon), label: self.t(key), value, tail: Tail::Arrow, action }
    }

    fn action(&self, icon: char, key: &str, action: Action) -> Row {
        let (icon, value) = (Some(icon), String::new());
        Row::Item { icon, label: self.t(key), value, tail: Tail::None, action: Some(action) }
    }

    fn switch(&self, key: &str, on: bool, action: Action) -> Row {
        let value = String::new();
        Row::Item { icon: None, label: self.t(key), value, tail: Tail::Switch(on), action: Some(action) }
    }

    /// A setting that is on or off.
    fn toggle(&self, text: &str, key: &'static str) -> Row {
        let on = self.on(key);
        self.switch(text, on, Action::Set(key, json!(!on)))
    }

    /// A setting with some values to choose from: value and name.
    fn setting(&self, text: &str, key: &'static str, values: Vec<(Value, String)>) -> Row {
        let now = self.get(key);
        let same = |v: &Value| *v == now || v.is_number() && v.as_f64() == now.as_f64();
        let selected = values.iter().position(|(v, _)| same(v));
        let options = values.into_iter().map(|(v, name)| (name, Action::Set(key, v))).collect();
        choice(self.t(text), options, selected)
    }

    fn percent(&self, text: &str, key: &'static str, values: &[u32]) -> Row {
        self.setting(text, key, values.iter().map(|v| (json!(v), fmt_percent(v, self.lang))).collect())
    }

    fn sleep_left(&self, minutes: u32) -> String {
        if minutes == 0 { self.t("sleep_song") } else { t_in(self.lang, "sleep_left", &[("m", &minutes.to_string())]) }
    }

    fn alarm(&self) -> (bool, String) {
        let alarm = self.get("alarm");
        (alarm["on"] == true, alarm["time"].as_str().unwrap_or("08:00").into())
    }
}

pub fn rows(page: Page, s: &MenuState) -> Vec<Row> {
    let title = |key: &str| vec![Row::Title(s.t(key))];
    match page {
        Page::Main => main_page(s),
        Page::Look => [title("mn_appearance"), look_page(s)].concat(),
        Page::Widget => [title("mn_widget"), widget_page(s)].concat(),
        Page::Notifications => [title("mn_notif"), notifications_page(s)].concat(),
        Page::Keys => [title("m_hotkeys"), keys_page(s)].concat(),
        Page::Duck => [title("mn_duck"), duck_page(s)].concat(),
        Page::Sleep => [title("m_sleep"), sleep_page(s)].concat(),
        Page::Alarm => [title("m_alarm"), alarm_page(s)].concat(),
        Page::Language => [title("mn_language"), language_page(s)].concat(),
        Page::Share => [title("mn_share"), share_page(s)].concat(),
        Page::Devices => [title("m_devices"), devices_page(s)].concat(),
        Page::Account => [title("mn_account"), account_page(s)].concat(),
    }
}

fn main_page(s: &MenuState) -> Vec<Row> {
    let quick = |icon, key: &str, on, action| Quick { icon, label: s.t(key), on, action };
    let locked = s.on("locked");
    let theme = s.get("theme").as_str().map(|v| format!("th_{v}")).unwrap_or_default();
    let opacity = s.number("opacity");
    let look = s.t(&theme) + &if opacity < 100.0 { format!(" · {}", fmt_percent(opacity, s.lang)) } else { String::new() };
    let sleep = s.sleep_min.map(|m| s.sleep_left(m));
    let (alarm_on, alarm) = s.alarm();
    let duck = if s.on("duck") { fmt_percent(s.number("duck_level"), s.lang) } else { s.t("off") };
    let nothing = String::new;
    let mut page = vec![
        Row::Quick(vec![
            quick(icon::SEARCH, "q_search", false, Action::Search),
            quick(icon::MINI, "q_mini", s.mini, Action::Mini),
            quick(icon::LOCK, "q_lock", locked, Action::Set("locked", json!(!locked))),
            quick(icon::SHARE, "q_share", false, Action::Open(Page::Share)),
            quick(icon::OPEN, "q_open", false, Action::OpenSpotify),
        ]),
        s.header("mh_custom"),
        s.page(icon::LOOK, "mn_appearance", look, Page::Look),
        s.page(icon::WIDGET, "mn_widget", nothing(), Page::Widget),
        s.header("mh_play"),
        s.page(icon::MOON, "m_sleep", sleep.unwrap_or_else(|| s.t("off")), Page::Sleep),
        s.page(icon::CLOCK, "m_alarm", if alarm_on { alarm } else { s.t("off") }, Page::Alarm),
        s.page(icon::DEVICE, "m_devices", nothing(), Page::Devices),
        s.action(icon::HISTORY, "hs_menu", Action::SearchHistory),
        s.page(icon::SPEAKER, "mn_duck", duck, Page::Duck),
        s.header("mh_app"),
        s.page(icon::BELL, "mn_notif", s.on_off(s.on("notify")), Page::Notifications),
        s.page(icon::KEYBOARD, "m_hotkeys", s.on_off(s.on("hotkeys")), Page::Keys),
        s.page(icon::PERSON, "mn_account", s.t(if s.connected { "acc_on" } else { "acc_off" }), Page::Account),
        s.page(icon::GLOBE, "mn_language", s.lang.name().into(), Page::Language),
        Row::Line,
    ];
    let last = |icon, label, value, action| Row::Item { icon: Some(icon), label, value, tail: Tail::None, action: Some(action) };
    if let Some(tag) = s.update {
        page.push(last(icon::IMPORT, t_in(s.lang, "upd_new", &[("v", tag)]), nothing(), Action::Update));
    }
    page.push(last(icon::CLOSE, s.t("m_close"), format!("v{APP_VERSION}"), Action::Quit));
    page
}

fn look_page(s: &MenuState) -> Vec<Row> {
    let named = |values: &[(&str, &str)]| values.iter().map(|(v, key)| (json!(v), s.t(key))).collect();
    let scale = s.number("scale");
    let nearest = |a: &usize, b: &usize| {
        let off = |i: &usize| (SIZES[*i].1 - scale).abs();
        off(a).total_cmp(&off(b))
    };
    let sizes = SIZES.iter().map(|(key, v)| (s.t(key), Action::Scale(*v))).collect();
    let designs = [("material", "Material You"), ("shadcn", "shadcn/ui"), ("neu", "Neumorphic")];
    let mut out = vec![
        s.setting("m_ui", "ui", designs.map(|(v, name)| (json!(v), name.into())).to_vec()),
        s.setting("m_theme", "theme", named(&[("system", "th_system"), ("dark", "th_dark"), ("light", "th_light")])),
    ];
    if s.get("ui") != "neu" {
        // neumorphic has its own palettes: no colour to choose
        let accents = ACCENTS.iter().map(|(name, seed)| (*name, Some(*seed)));
        let colors: Vec<_> = [("auto", None)].into_iter().chain(accents).collect();
        let now = s.get("accent");
        out.push(Row::Swatches {
            label: s.t("m_accent"),
            selected: colors.iter().position(|(name, _)| now == *name),
            options: colors.into_iter().map(|(name, seed)| (seed, Action::Set("accent", json!(name)))).collect(),
        });
    }
    let backgrounds = [("solid", "bg_solid"), ("glass", "bg_glass"), ("clear", "bg_clear")];
    out.extend([
        s.setting("m_bg", "bg", backgrounds.map(|(v, key)| (json!(v), s.short(key))).to_vec()),
        choice(s.t("m_size"), sizes, (0..SIZES.len()).min_by(nearest)),
        s.info("size_hint"),
        s.header("mn_transparency"),
        s.percent("m_opacity", "opacity", &[100, 90, 80, 70, 60]),
        s.toggle("m_fade", "hover_opaque"),
        only_if(s.on("hover_opaque"), s.percent("m_idle_s", "idle_opacity", &[80, 70, 60, 50, 40, 30, 20])),
    ]);
    out
}

fn widget_page(s: &MenuState) -> Vec<Row> {
    let layers = vec![(json!("desktop"), s.t("seg_desktop")), (json!("top"), s.t("seg_top"))];
    let list = s.toggle("m_showlist", "show_queue");
    let list = match list {
        Row::Item { icon, value, tail, action, .. } => {
            Row::Item { icon, label: s.short("m_showlist"), value, tail, action }
        }
        other => other,
    };
    let start = s.startup.unwrap_or(false);
    vec![
        s.header("mh_place"),
        s.setting("m_layer", "mode", layers),
        s.switch("m_mini", s.mini, Action::Mini),
        s.toggle("m_lock", "locked"),
        only_if(s.startup.is_some(), s.switch("m_startup", start, Action::Startup(!start))),
        s.header("mh_anim"),
        s.toggle("m_wave", "wave"),
        only_if(s.on("wave"), s.toggle("m_react", "react")),
        s.setting("m_fps", "fps", vec![(json!(30), s.t("fps_30")), (json!(60), s.t("fps_60"))]),
        s.header("mh_list"),
        list,
        s.setting("m_rows_s", "queue_rows", (2..=5).map(|n| (json!(n), n.to_string())).collect()),
    ]
}

fn notifications_page(s: &MenuState) -> Vec<Row> {
    let notify = s.on("notify");
    let corners = [("br", "↘"), ("tr", "↗"), ("bl", "↙"), ("tl", "↖")];
    let seconds = [2.0, 3.5, 6.0, 10.0].map(|v: f64| {
        let text = format!("{v} {}", s.t("sec"));
        (json!(v), fmt_decimal(text, s.lang))
    });
    vec![
        s.header("mh_toast"),
        s.toggle("m_notify", "notify"),
        only_if(notify, s.toggle("m_tgames", "toast_games")),
        only_if(notify && s.connected, s.toggle("m_tnext", "toast_next")),
        only_if(notify, s.setting("m_tpos", "toast_pos", corners.map(|(v, name)| (json!(v), name.into())).to_vec())),
        only_if(notify, s.setting("m_tsecs", "toast_secs", seconds.to_vec())),
        only_if(notify, s.toggle("m_topen", "toast_open")),
        only_if(notify, s.action(icon::BELL, "m_tprev", Action::PreviewToast)),
        s.header("mh_remind"),
        s.toggle("m_memory", "memory"),
    ]
}

fn keys_page(s: &MenuState) -> Vec<Row> {
    let mut out = vec![s.toggle("hk_enable", "hotkeys"), s.toggle("m_osd", "osd"), s.header("hk_list")];
    let (on, all) = (s.on("hotkeys"), chosen(s.cfg));
    out.extend(all.into_iter().enumerate().map(|(i, keys)| {
        let value = match s.shortcut {
            Some((waits, taken)) if waits == i => s.t(if taken { "hk_taken" } else { "hk_press" }),
            _ => keys.to_string(),
        };
        let action = on.then_some(Action::ChangeKeys(i));
        Row::Item { icon: None, label: s.t(SHORTCUTS[i].0), value, tail: Tail::Value, action }
    }));
    out.push(s.info("hk_hint"));
    let action = (on && s.cfg.get("shortcuts").is_some()).then_some(Action::ResetKeys);
    out.push(Row::Item { icon: None, label: s.t("hk_reset"), value: String::new(), tail: Tail::None, action });
    out
}

/// "ms-teams.exe" as people know it.
fn app_name(exe: &str) -> String {
    let known = [
        ("discord.exe", "Discord"),
        ("ms-teams.exe", "Microsoft Teams"),
        ("zoom.exe", "Zoom"),
        ("slack.exe", "Slack"),
        ("msedgewebview2.exe", "Edge WebView"),
        ("msedge.exe", "Edge"),
    ];
    if let Some((_, name)) = known.iter().find(|(e, _)| *e == exe) {
        return (*name).into();
    }
    let name = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters.flat_map(char::to_lowercase)).collect())
}

fn duck_page(s: &MenuState) -> Vec<Row> {
    let (on, chosen) = (s.on("duck"), s.get("duck_apps"));
    let mut out = vec![
        s.toggle("m_duck", "duck"),
        only_if(on, s.percent("m_ducklvl", "duck_level", &[10, 20, 30, 50, 70])),
        s.header("mh_duckapps"),
    ];
    out.extend(s.apps.iter().map(|exe| {
        let ticked = chosen.as_array().is_some_and(|c| c.iter().any(|v| v == exe));
        let action = on.then(|| Action::DuckApp(exe.clone(), !ticked));
        let (label, value) = (app_name(exe), String::new());
        Row::Item { icon: None, label, value, tail: Tail::Switch(ticked), action }
    }));
    out.push(s.info("duck_hint"));
    out
}

fn sleep_page(s: &MenuState) -> Vec<Row> {
    let song = s.sleep_min == Some(0);
    let now = if s.sleep_min.is_some() { s.sleep_choice } else { 0 };
    let mut out: Vec<Row> = [0, 15, 30, 45, 60, 90]
        .map(|n: u32| Row::Item {
            icon: None,
            label: if n == 0 { s.t("sleep_off") } else { t_in(s.lang, "sleep_n", &[("n", &n.to_string())]) },
            value: String::new(),
            tail: Tail::Check(n == now && !song),
            action: Some(Action::Sleep(n)),
        })
        .into();
    let (label, value) = (s.t("sleep_song"), String::new());
    out.insert(1, Row::Item { icon: None, label, value, tail: Tail::Check(song), action: Some(Action::SleepAfterSong) });
    if let Some(m) = s.sleep_min.filter(|m| *m > 0) {
        out.push(Row::Info { label: s.sleep_left(m), value: String::new() });
    }
    out
}

fn alarm_page(s: &MenuState) -> Vec<Row> {
    let (on, time) = s.alarm();
    vec![
        s.switch("al_on", on, Action::Alarm(!on)),
        Row::Item {
            icon: Some(icon::CLOCK),
            label: t_in(s.lang, "al_set", &[("t", &time)]),
            value: String::new(),
            tail: Tail::None,
            action: Some(Action::AlarmTime),
        },
    ]
}

fn language_page(s: &MenuState) -> Vec<Row> {
    Lang::ALL
        .map(|lang| Row::Item {
            icon: None,
            label: lang.name().into(),
            value: String::new(),
            tail: Tail::Check(s.lang == lang),
            action: Some(Action::Language(lang)),
        })
        .into()
}

fn share_page(s: &MenuState) -> Vec<Row> {
    vec![
        s.action(icon::LINK, "sh_link", Action::ShareLink),
        s.action(icon::PICTURE, "sh_card", Action::ShareCard),
    ]
}

fn devices_page(s: &MenuState) -> Vec<Row> {
    match &s.devices {
        Devices::Loading => vec![s.info("loading")],
        Devices::Need => vec![s.action(icon::PERSON, "m_connect", Action::Connect)],
        Devices::Failed => vec![s.info("dev_err")],
        Devices::Found(all) if all.is_empty() => vec![s.info("dev_none")],
        Devices::Found(all) => all
            .iter()
            .map(|d| Row::Item {
                icon: None,
                label: d.name.clone(),
                value: d.kind.clone(),
                tail: Tail::Check(d.active),
                action: Some(Action::Transfer(d.id.clone())),
            })
            .collect(),
    }
}

fn account_page(s: &MenuState) -> Vec<Row> {
    let mut out = if s.connected {
        vec![
            Row::Info { label: format!("✓ {}", s.t("acc_on")), value: String::new() },
            s.action(icon::PERSON, "m_reconnect", Action::Connect),
            s.action(icon::CLOSE, "m_disconnect", Action::Disconnect),
        ]
    } else {
        vec![s.action(icon::PERSON, "m_connect", Action::Connect)]
    };
    out.extend([Row::Line, s.action(icon::IMPORT, "m_import", Action::Import)]);
    if s.imported {
        out.push(s.action(icon::CLOSE, "m_impdel", Action::DeleteImport));
    }
    out
}
