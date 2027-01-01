//! The open menu: its movements, changing pages, and closing at the right moment.

use super::{App, Desktop, Ears, Pane, is_on};
use crate::draw::text::FontDirs;
use crate::lang::set_lang;
use crate::menu::panel::{Panel, Picture};
use crate::menu::{Action, MenuState, Page, rows};
use crate::share::{file_name, song_link};
use crate::timing::next_due;
use crate::update::APP_VERSION;
use crate::widget::{Message, Track, scheme};
use crate::win::desktop::monitor_at;
use crate::win::hotkeys::{Keys, SHORTCUTS, chosen};
use crate::win::window::{Event, Key};
use serde_json::{Value, json};

pub(super) struct Menu {
    panel: Panel,
    opened: f64,
    alpha: u8,
    /// The next picture while it opens or changes its page.
    move_due: Option<f64>,
    /// A chosen value is sliding to its place.
    slide_due: Option<f64>,
    /// Look for clicks elsewhere: without the keyboard, Windows doesn't tell about them.
    watch_due: f64,
    /// Version of the account's data that was drawn.
    web: u64,
    was_down: bool,
    /// The keyboard went elsewhere: close if it is still gone then.
    focus_due: Option<f64>,
    /// The shortcut that waits for its new keys, and whether the last ones were in use.
    shortcut: Option<(usize, bool)>,
}

impl Menu {
    pub fn due(&self) -> f64 {
        [self.move_due, self.slide_due, self.focus_due].into_iter().flatten().fold(self.watch_due, f64::min)
    }
}

impl<D: Desktop> App<D> {
    /// Open the menu at a point of the screen; an open one moves there.
    pub(super) fn open_menu(&mut self, at: (i32, i32), now: f64) {
        self.keep_keys();
        let old = self.menu.take().map(|m| m.panel).or_else(|| self.closing.take().map(|(panel, _)| panel));
        if let Some(old) = old {
            self.d.close_menu(); // at once: there is only one window for it
            self.menu_tools = Some(old.into_tools());
        }
        let monitor = monitor_at(at, &self.d.monitors()).unwrap_or_default();
        let mut panel = Panel::new(FontDirs::system(), self.dpi, at, monitor.work);
        self.menu_tools.take().into_iter().for_each(|tools| panel.reuse(tools));
        panel.frame_ms = self.frame_ms();
        panel.open();
        self.d.open_menu(panel.window_size());
        self.menu = Some(Menu {
            panel,
            opened: now,
            alpha: 0,
            move_due: None,
            slide_due: None,
            watch_due: now + 0.04,
            web: 0,
            was_down: true,
            focus_due: None,
            shortcut: None,
        });
        self.draw_menu(now);
        self.wake_menu(now);
    }

    pub(super) fn close_menu(&mut self) {
        self.keep_keys();
        if let Some(mut menu) = self.menu.take() {
            menu.panel.close();
            self.closing = Some((menu.panel, 0.0));
        }
    }

    /// Is it open (and not on its way out)? (tests)
    pub fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    fn fade_out_menu(&mut self, now: f64) {
        let ms = self.frame_ms();
        let Some((panel, due)) = self.closing.as_mut().filter(|(_, due)| *due <= now) else { return };
        *due = next_due(*due, now, ms);
        match panel.frame(now) {
            Some(p) => {
                self.d.set_alpha(Pane::Menu, p.alpha);
                self.d.show(Pane::Menu, &p.img, p.img.h, Some(p.pos));
            }
            None => {
                self.menu_tools = self.closing.take().map(|(panel, _)| panel.into_tools());
                self.d.close_menu();
            }
        }
    }

    fn menu_state(&self, now: f64) -> MenuState<'_> {
        let mut apps: Vec<String> =
            ["discord.exe", "ms-teams.exe", "zoom.exe", "slack.exe"].map(String::from).into();
        let chosen = self.cfg.get("duck_apps").unwrap_or_default();
        apps.extend(self.sounding.iter().filter(|a| a.ends_with(".exe")).cloned());
        apps.extend(chosen.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)));
        apps.sort();
        apps.dedup();
        apps.retain(|a| a != "spotify.exe" && !a.starts_with("coverglow"));
        MenuState {
            cfg: &self.cfg,
            lang: self.look().lang,
            mini: is_on(&self.cfg, "mini"),
            shortcut: self.menu.as_ref().and_then(|m| m.shortcut),
            sleep_min: self.sound.sleep_minutes(now),
            sleep_choice: self.sound.sleep_choice(),
            apps,
            startup: self.d.installed().map(|_| self.d.startup()),
            update: self.updates.found.as_ref().map(|u| u.tag.as_str()),
            connected: self.lists.web.session().connected(),
            devices: self.lists.web.devices(),
            imported: !self.lists.imported.is_empty(),
        }
    }

    pub(super) fn draw_menu(&mut self, now: f64) {
        let Some(page) = self.menu.as_ref().map(|m| m.panel.page()) else { return };
        if page == Page::Duck {
            self.sounding = self.d.sounding(now);
        }
        let web = self.lists.web.version();
        let rows = rows(page, &self.menu_state(now));
        let look = self.look();
        let pal = scheme(&look, self.widget.seed()); // already the new colours while the widget's fade
        let ms = self.frame_ms();
        let Some(menu) = &mut self.menu else { return };
        menu.web = web;
        let picture = menu.panel.draw(&rows, &look, &pal, &mut |area| self.d.behind(area), now);
        let due = menu.slide_due.take().unwrap_or(now);
        menu.slide_due = picture.moving.then(|| next_due(due, now, ms));
        self.show_menu(picture, now);
    }

    fn show_menu(&mut self, p: Picture, now: f64) {
        let ms = self.frame_ms();
        let Some(menu) = &mut self.menu else { return };
        let due = menu.move_due.take().unwrap_or(now);
        menu.move_due = menu.panel.moves().then(|| next_due(due, now, ms));
        if std::mem::replace(&mut menu.alpha, p.alpha) != p.alpha {
            self.d.set_alpha(Pane::Menu, p.alpha);
        }
        self.d.show(Pane::Menu, &p.img, p.img.h, Some(p.pos));
    }

    pub(super) fn wake_menu(&mut self, now: f64) {
        self.fade_out_menu(now);
        let Some(menu) = &mut self.menu else { return };
        if menu.move_due.is_some_and(|t| t <= now)
            && let Some(picture) = menu.panel.frame(now)
        {
            self.show_menu(picture, now);
        }
        let Some(menu) = &mut self.menu else { return };
        if menu.slide_due.is_some_and(|t| t <= now) {
            self.draw_menu(now);
        }
        let Some(menu) = &mut self.menu else { return };
        if menu.watch_due <= now {
            menu.watch_due = now + 0.04;
            let down = self.d.mouse_down();
            if down && !menu.was_down && !menu.panel.covers(self.d.cursor()) {
                return self.close_menu();
            }
            menu.was_down = down;
            let account = matches!(menu.panel.page(), Page::Devices | Page::Account);
            if account && menu.web != self.lists.web.version() {
                self.draw_menu(now);
            }
        }
        let Some(menu) = &mut self.menu else { return };
        if menu.focus_due.is_some_and(|t| t <= now) {
            menu.focus_due = None;
            if !self.d.menu_has_focus() {
                self.close_menu();
            }
        }
    }

    /// To another page (None: one back): the rows change sides while the panel gets its new height.
    fn change_page(&mut self, page: Option<Page>, now: f64) {
        if page == Some(Page::Devices) {
            self.lists.web.load_devices();
        }
        if let Some(menu) = &mut self.menu {
            menu.panel.turn(page);
            self.draw_menu(now);
        }
    }

    pub(super) fn menu_event(&mut self, e: Event, now: f64) {
        let Some(menu) = &mut self.menu else { return }; // it came too late
        match e {
            Event::Move { x, y, .. } => self.hover_menu(Some((x, y)), now),
            Event::Leave => self.hover_menu(None, now),
            Event::Wheel { up, .. } => {
                menu.panel.wheel(up);
                self.draw_menu(now);
            }
            Event::Release { .. } if menu.panel.turns() => {} // the rows under the mouse just change
            Event::Release { x, y } => {
                match menu.panel.click(x, y) {
                    None => self.close_menu(), // on its shadow
                    Some(None) => {}
                    Some(Some(action)) => self.act_on(action, now),
                }
            }
            Event::Keys(keys) => self.take_keys(keys, now),
            Event::Key(Key::Escape | Key::Back) if menu.shortcut.is_some() => {
                self.keep_keys();
                self.draw_menu(now);
            }
            Event::Key(Key::Escape | Key::Back) => {
                if menu.panel.page() == Page::Main {
                    self.close_menu();
                } else {
                    self.change_page(None, now);
                }
            }
            Event::FocusLost if now - menu.opened >= 0.25 => menu.focus_due = Some(now + 0.06),
            Event::Close => self.close_menu(),
            _ => {}
        }
    }

    fn hover_menu(&mut self, at: Option<(i32, i32)>, now: f64) {
        if let Some(menu) = &mut self.menu {
            let (hand, changed) = menu.panel.hover(at);
            self.d.set_cursor(Pane::Menu, hand);
            if changed {
                self.draw_menu(now);
            }
        }
    }

    // ---- choosing the keys of a shortcut

    /// Tell Windows the shortcuts of the settings. Returns which of them another program has.
    pub(super) fn use_shortcuts(&mut self) -> Vec<usize> {
        let keys = is_on(&self.cfg, "hotkeys").then(|| chosen(&self.cfg));
        self.d.set_shortcuts(keys.as_ref())
    }

    /// No new keys: if a shortcut waited for them, all work again as before.
    fn keep_keys(&mut self) {
        if self.menu.as_mut().is_some_and(|m| m.shortcut.take().is_some()) {
            self.use_shortcuts();
        }
    }

    /// These keys were pressed: the waiting shortcut gets them, unless they are in use.
    fn take_keys(&mut self, keys: Keys, now: f64) {
        let Some((i, _)) = self.menu.as_ref().and_then(|m| m.shortcut) else { return };
        let mut all = chosen(&self.cfg);
        let ours = all.iter().enumerate().any(|(other, k)| other != i && *k == keys);
        all[i] = keys;
        let free = !ours && !keys.needed_elsewhere() && !self.d.set_shortcuts(Some(&all)).contains(&i);
        if free {
            let mut own = self.cfg.get("shortcuts").filter(Value::is_object).unwrap_or_else(|| json!({}));
            own[SHORTCUTS[i].0] = keys.to_string().into();
            self.cfg.set("shortcuts", own);
            self.cfg.save();
        } else {
            self.d.set_shortcuts(None); // it goes on waiting
        }
        if let Some(menu) = &mut self.menu {
            menu.shortcut = (!free).then_some((i, true));
        }
        self.draw_menu(now);
    }

    /// Do what a row of the menu says.
    fn act_on(&mut self, action: Action, now: f64) {
        self.keep_keys();
        match action {
            Action::Open(page) => return self.change_page(Some(page), now),
            Action::Back => return self.change_page(None, now),
            Action::OpenSpotify => {
                self.close_menu();
                return self.d.open_spotify(None, None);
            }
            Action::AlarmTime => {
                self.close_menu();
                return self.open_alarm();
            }
            Action::Import => {
                self.close_menu();
                return self.ask_for_import();
            }
            Action::DeleteImport => {
                self.close_menu();
                return self.ask_to_delete_import();
            }
            Action::SearchHistory => {
                self.close_menu();
                return self.open_history(now);
            }
            Action::Search => {
                self.close_menu();
                return self.open_search();
            }
            Action::Connect => {
                self.close_menu();
                return self.open_connect();
            }
            Action::Transfer(id) => {
                self.close_menu();
                return self.transfer(&id);
            }
            Action::ShareLink => {
                self.close_menu();
                return self.share_link(now);
            }
            Action::ShareCard => {
                self.close_menu();
                return self.share_card(now);
            }
            Action::Quit => {
                self.close_menu();
                self.quitting = true;
                return;
            }
            Action::Set(key, value) => self.set(key, value, now),
            Action::Scale(scale) => self.set_scale(scale, now),
            Action::Mini => self.toggle_mini(now),
            Action::Language(lang) => {
                self.cfg.set("lang", lang.code().into());
                self.cfg.save();
                set_lang(lang);
                self.widget.set_look(self.look());
            }
            Action::Sleep(minutes) => {
                self.sound.set_sleep(minutes as f64, now, &self.cfg, &mut Ears(&mut self.d, now));
            }
            Action::SleepAfterSong => {
                self.sound.sleep_after_song(now, &self.cfg, &mut Ears(&mut self.d, now));
            }
            Action::ChangeKeys(i) => {
                self.d.set_shortcuts(None); // or Windows would keep their keys from the menu
                if let Some(menu) = &mut self.menu {
                    menu.shortcut = Some((i, false));
                }
            }
            Action::ResetKeys => {
                self.cfg.remove("shortcuts");
                self.cfg.save();
                self.use_shortcuts();
            }
            Action::Alarm(on) => {
                let mut alarm = self.cfg.get("alarm").unwrap_or_default();
                alarm["on"] = on.into();
                self.cfg.set("alarm", alarm);
                self.cfg.save();
                self.sound.reset_alarm();
            }
            Action::DuckApp(exe, on) => {
                let apps = self.cfg.get("duck_apps").unwrap_or_default();
                let mut apps: Vec<Value> = apps.as_array().cloned().unwrap_or_default();
                apps.retain(|a| *a != exe);
                if on {
                    apps.push(exe.into());
                }
                self.cfg.set("duck_apps", apps.into());
                self.cfg.save();
            }
            Action::PreviewToast => {
                let st = &self.player.st;
                let song = if st.title.is_empty() {
                    ("Coverglow".into(), APP_VERSION.into())
                } else {
                    (st.title.clone(), st.artist.clone())
                };
                self.show_song_toast(song, None, now);
            }
            Action::Disconnect => self.lists.web.disconnect(),
            Action::Startup(on) => {
                self.cfg.set("startup", on.into());
                self.cfg.save();
                self.d.set_startup(on);
            }
            Action::Update => {
                self.close_menu();
                return self.install_update(now);
            }
        }
        self.render(now);
        self.draw_menu(now);
    }

    /// Title and artist on the widget.
    fn shown_song(&self) -> (String, String) {
        match self.player.track() {
            Track::Live(s) | Track::Offline(s) => (s.title.into(), s.artist.into()),
            Track::None => Default::default(),
        }
    }

    /// Spotify's id of the shown song, if Spotify means the same one as the player.
    pub(super) fn song_id(&self, title: &str) -> Option<String> {
        self.lists.web.current().filter(|c| c.name == title)?.id
    }

    fn share_link(&mut self, now: f64) {
        let (title, artist) = self.shown_song();
        if self.d.copy_text(&song_link(self.song_id(&title).as_deref(), &title, &artist)) {
            let text = self.t("sh_link_ok");
            self.say(Message { icon: '\u{E71B}', text, ..Message::default() }, 1.4, None, now);
        }
    }

    fn share_card(&mut self, now: f64) {
        let (title, artist) = self.shown_song();
        if title.is_empty() {
            return;
        }
        let card = self.widget.share_card(&title, &artist);
        let (copied, saved) = (self.d.copy_picture(&card), self.d.save_card(&file_name(&title, &artist), &card));
        let text = self.t(match (copied, saved) {
            (true, true) => "sh_card_ok",
            (true, false) => "wr_copied",
            (false, true) => "sh_card_file",
            _ => "sh_card_fail",
        });
        self.say(Message { icon: '\u{E91B}', text, ..Message::default() }, 1.4, None, now);
    }

    /// Change a setting and let it take effect.
    fn set(&mut self, key: &str, value: Value, now: f64) {
        self.cfg.set(key, value);
        self.cfg.save();
        match key {
            "theme" | "accent" => {
                self.light = super::is_light(&self.cfg, &self.d);
                self.fade_colors();
                self.hurry(now);
            }
            "ui" | "bg" => {
                self.colors.stop();
                self.widget.set_look(self.look());
                self.version += 1;
            }
            "mode" => self.d.pin(super::text(&self.cfg, "mode") == "top"),
            "opacity" => {
                self.alpha_due = None;
                let alpha = self.target_alpha();
                self.d.set_alpha(Pane::Widget, alpha);
            }
            "hotkeys" => {
                self.use_shortcuts();
            }
            "hover_opaque" | "idle_opacity" => self.step_alpha(now),
            _ => {}
        }
    }

    /// Where in the menu's window the row or button with this text is (tests).
    pub fn menu_row(&self, text: &str) -> Option<(i32, i32)> {
        let panel = &self.menu.as_ref()?.panel;
        panel.place_of(&rows(panel.page(), &self.menu_state(self.last_tick)), text)
    }
}
