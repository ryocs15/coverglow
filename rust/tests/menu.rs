mod common;

use coverglow::config::Config;
use coverglow::draw::painter::Ui;
use coverglow::draw::text::FontDirs;
use coverglow::lang::Lang;
use coverglow::menu::panel::{Panel, Tools};
use coverglow::menu::{Action, MenuState, Page, Row, Tail, rows};
use coverglow::palette::accent;
use coverglow::widget::{Background, Look, scheme};
use coverglow::web::{Device, Devices};
use coverglow::win::desktop::Rect;
use serde_json::{Value, json};
use std::path::Path;

fn page(name: &str) -> Page {
    match name {
        "main" => Page::Main,
        "look" => Page::Look,
        "widget" => Page::Widget,
        "notif" => Page::Notifications,
        "keys" => Page::Keys,
        "duck" => Page::Duck,
        "sleep" => Page::Sleep,
        "alarm" => Page::Alarm,
        "lang" => Page::Language,
        "share" => Page::Share,
        "devices" => Page::Devices,
        "account" => Page::Account,
        other => panic!("{other}"),
    }
}

fn settings(values: &Value) -> Config {
    let cfg = Config::load(Path::new("no such folder/config.json"));
    for (k, v) in values.as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    cfg
}

fn device(d: &Value) -> Device {
    let text = |key: &str| d[key].as_str().unwrap().to_string();
    Device { id: text("id"), name: text("name"), kind: text("type"), active: d["active"] == true }
}

fn state<'a>(c: &'a Value, cfg: &'a Config) -> MenuState<'a> {
    MenuState {
        cfg,
        lang: if c["look"]["lang"] == "tr" { Lang::Tr } else { Lang::En },
        mini: c["mini"] == true,
        shortcut: None,
        sleep_min: c["sleep"].as_u64().map(|v| v as u32),
        sleep_choice: c["choice"].as_u64().unwrap() as u32,
        apps: ["discord.exe", "game.exe", "zoom.exe"].map(String::from).to_vec(),
        startup: c["startup"].as_bool(),
        update: c["update"].as_str(),
        connected: c["connected"] == true,
        imported: c["imported"] == true,
        devices: match &c["devices"] {
            Value::Null => Devices::Loading,
            Value::Array(all) => Devices::Found(all.iter().map(device).collect()),
            other if other == "need" => Devices::Need,
            _ => Devices::Failed,
        },
    }
}

/// A row as golden_draw.py writes it: kind, label, value, on, disabled.
fn summary(r: &Row) -> Value {
    match r {
        Row::Quick(_) => json!(["quick", "", "", null, false]),
        Row::Header(l) => json!(["header", l, "", null, false]),
        Row::Title(l) => json!(["title", l, "", null, false]),
        Row::Line => json!(["sep", "", "", null, false]),
        Row::Info { label, value } => json!(["info", label, value, null, false]),
        Row::Item { label, value, tail, action, .. } => {
            let (kind, on) = match tail {
                Tail::Arrow => ("nav", Value::Null),
                Tail::None | Tail::Value => ("action", Value::Null),
                Tail::Switch(on) => ("toggle", json!(on)),
                Tail::Check(on) => ("radio", json!(on)),
            };
            json!([kind, label, value, on, action.is_none()])
        }
        Row::Choice { label, disabled, .. } => json!(["seg", label, "", null, disabled]),
        Row::Swatches { label, .. } => json!(["swatch", label, "", null, false]),
    }
}

#[test]
fn every_page_matches_python() {
    let f = common::fixture("menu");
    let one = |c: &Value, tools: &mut _| compare(&f, c, tools).err().map(|e| format!("{:.150}: {e}", c.to_string()));
    let bad: Vec<String> = std::thread::scope(|s| {
        let parts: Vec<_> = f.cases.chunks(f.cases.len().div_ceil(6)).collect();
        let jobs: Vec<_> =
            parts.into_iter().map(|p| s.spawn(move || {
                // each menu goes on with the letters and shadows of the one before, as in the app
                let mut tools = None;
                p.iter().filter_map(|c| one(c, &mut tools)).collect::<Vec<_>>()
            })).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), f.cases.len(), bad[..bad.len().min(12)].join("\n"));
}

fn compare(f: &common::Fixture, c: &Value, tools: &mut Option<Tools>) -> Result<(), String> {
    let num = |v: &Value| v.as_f64().unwrap();
    let l = &c["look"];
    let look = Look {
        ui: Ui::from_config(l["ui"].as_str().unwrap()),
        light: l["light"] == true,
        accent: accent(l["accent"].as_str().unwrap()),
        background: Background::from_config(l["bg"].as_str().unwrap()),
        scale: num(&c["dpi"]) * 0.85,
        lang: if l["lang"] == "tr" { Lang::Tr } else { Lang::En },
    };
    let seed = (num(&c["seed"][0]), num(&c["seed"][1]));
    let pal = scheme(&look, seed);
    let [left, top, right, bottom]: [i32; 4] = serde_json::from_value(c["area"].clone()).unwrap();
    let at: (i32, i32) = serde_json::from_value(c["at"].clone()).unwrap();
    let mut panel = Panel::new(FontDirs::system(), num(&c["dpi"]), at, Rect { left, top, right, bottom });
    tools.take().into_iter().for_each(|t| panel.reuse(t));
    let mut behind = |_: Rect| Some(f.image(&c["behind"]));
    let (cfg, mut now) = (settings(&c["cfg"]), 1000.0);
    let mut draw = |panel: &mut Panel, cfg: &Config, now: f64| {
        let rows = rows(panel.page(), &state(c, cfg));
        (panel.draw(&rows, &look, &pal, &mut behind, now), rows)
    };
    for before in c["before"].as_array().unwrap() {
        panel.show_page(page(before.as_str().unwrap()));
        draw(&mut panel, &cfg, now);
    }
    panel.show_page(page(c["page"].as_str().unwrap()));
    if let Some(ago) = c["slide"][2].as_f64() {
        let before = settings(&c["cfg"]); // with the old choice
        before.set(c["slide"][0].as_str().unwrap(), c["first"][c["slide"][0].as_str().unwrap()].clone());
        draw(&mut panel, &before, now);
        draw(&mut panel, &cfg, now);
        now += ago;
    }
    if c["hover"].is_string() || c["scroll"] != 0.0 {
        draw(&mut panel, &cfg, now); // it must know where the rows are
        panel.scroll_to(num(&c["scroll"]));
        let want = c["hits"].as_array().unwrap().iter().find(|h| h[0] == c["hover"]);
        if let Some(h) = want {
            let middle = |a: &Value, b: &Value| (num(a) + num(b)) / 2.0;
            panel.hover_at(middle(&h[1], &h[3]), middle(&h[2], &h[4]));
        }
    }
    let (got, rows) = draw(&mut panel, &cfg, now);

    let summaries: Vec<Value> = rows.iter().map(summary).collect();
    let mut want: Vec<Value> = c["rows"].as_array().unwrap().clone();
    for r in &mut want {
        // on / off is only told for rows with a switch or a check mark
        if r[0] != "toggle" && r[0] != "radio" {
            r[3] = Value::Null;
        }
        if r[1].is_null() {
            r[1] = json!("");
        }
    }
    if let Some((g, w)) = summaries.iter().zip(&want).find(|(g, w)| g != w) {
        return Err(format!("row {g} instead of {w}"));
    }
    if summaries.len() != want.len() {
        return Err(format!("{} rows instead of {}", summaries.len(), want.len()));
    }
    if json!([got.pos.0, got.pos.1]) != c["pos"] {
        return Err(format!("at {:?} instead of {}", got.pos, c["pos"]));
    }
    // the same click areas
    let hits: Vec<[f64; 4]> = panel.hits().iter().map(|h| h.area).collect();
    let want: Vec<[f64; 4]> = c["hits"].as_array().unwrap().iter().map(|h| [1, 2, 3, 4].map(|i| num(&h[i]))).collect();
    let near = |a: &[f64; 4], b: &[f64; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9);
    if hits.len() != want.len() || !hits.iter().zip(&want).all(|(a, b)| near(a, b)) {
        return Err(format!("{} click areas instead of {}", hits.len(), want.len()));
    }
    *tools = Some(panel.into_tools());
    f.diff(&got.img, &c["out"]).map_or(Ok(()), Err)
}

#[test]
fn a_click_gives_the_action_of_the_row() {
    let cfg = settings(&json!({"ui": "material", "theme": "dark", "bg": "solid", "locked": false, "scale": 0.85, "opacity": 100,
        "alarm": {"on": false, "time": "08:00"}, "duck": false, "notify": true, "hotkeys": false}));
    let c = json!({"look": {"lang": "en"}, "mini": false, "sleep": null, "choice": 0});
    let look = Look { ui: Ui::Material, light: false, accent: None, background: Background::Solid, scale: 1.0, lang: Lang::En };
    let pal = scheme(&look, (0.4, 0.5));
    let screen = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    let mut panel = Panel::new(FontDirs::system(), 1.0, (100, 100), screen);
    let draw = |panel: &mut Panel| {
        let rows = rows(panel.page(), &state(&c, &cfg));
        panel.draw(&rows, &look, &pal, &mut |_| None, 0.0);
    };
    draw(&mut panel);
    // window pixels: 14 is the room for the shadow; the quick buttons are 56.8 wide
    let button = |i: i32| (14 + 8 + 57 * i + 28, 14 + 8 + 20);
    assert_eq!(panel.click(button(0).0, button(0).1), Some(Some(Action::Search)));
    assert_eq!(panel.click(button(1).0, button(1).1), Some(Some(Action::Mini)));
    assert_eq!(panel.click(button(2).0, button(2).1), Some(Some(Action::Set("locked", json!(true)))));
    assert_eq!(panel.click(100, 14 + 8 + 66 + 26 + 10), Some(Some(Action::Open(Page::Look))));
    assert_eq!(panel.click(5, 300), None); // beside the menu
    panel.show_page(Page::Look);
    draw(&mut panel);
    assert_eq!(panel.click(14 + 60, 14 + 8 + 20), Some(Some(Action::Back)));
    assert_eq!(panel.click(14 + 150, 14 + 8 + 46 + 40), Some(Some(Action::Set("ui", json!("shadcn")))));
}

#[test]
fn a_reused_shadow_fits_the_design_and_the_height() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config::load(&dir.path().join("config.json"));
    let c = json!({"look": {"lang": "en"}, "mini": false, "sleep": null, "choice": 0});
    let screen = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    let new = || Panel::new(FontDirs::system(), 1.5, (100, 100), screen);
    let mut used = new();
    for ui in [Ui::Material, Ui::Shadcn, Ui::Neu, Ui::Material] {
        let look = Look { ui, light: false, accent: None, background: Background::Solid, scale: 1.0, lang: Lang::En };
        let pal = scheme(&look, (0.4, 0.5));
        for page in [Page::Main, Page::Language, Page::Main] {
            let draw = |panel: &mut Panel| {
                panel.show_page(page);
                panel.draw(&rows(page, &state(&c, &cfg)), &look, &pal, &mut |_| None, 0.0).img
            };
            assert!(draw(&mut used).data == draw(&mut new()).data, "{page:?}");
        }
    }
}
