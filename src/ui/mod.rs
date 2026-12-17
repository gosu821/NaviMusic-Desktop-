//! Window: sidebar (search, pages), page area, up next / lyrics panel, player bar.

pub mod dots;
pub mod images;
mod pages;
mod panels;
pub mod theme;
pub mod widgets;

use crate::account::{self, Account};
use crate::desk::Desk;
use crate::player::music::Music;
use crate::settings::Settings;
use crate::ytm::model::{Endpoint, Item, Page, Song, Suggest};
use egui::{Color32, Ui};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use theme::Pal;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Explore,
    Charts,
    Moods,
    New,
    Search { q: String, params: Option<String> },
    Browse { id: String, params: Option<String> },
    Now,
    Esp,
    Settings,
    Log,
}

impl Route {
    pub fn browse_of(e: &Endpoint) -> Option<Route> {
        match e {
            Endpoint::Browse { browse_id, params, .. } => Some(match browse_id.as_str() {
                "FEmusic_home" if params.is_none() => Route::Home,
                "FEmusic_explore" => Route::Explore,
                "FEmusic_charts" => Route::Charts,
                "FEmusic_moods_and_genres" => Route::Moods,
                "FEmusic_new_releases" => Route::New,
                _ => Route::Browse { id: browse_id.clone(), params: params.clone() },
            }),
            Endpoint::Search { query, params } => Some(Route::Search { q: query.clone(), params: params.clone() }),
            _ => None,
        }
    }
    /// Browse id and params when the route is a YouTube Music page.
    fn source(&self) -> Option<(String, Option<String>, bool)> {
        Some(match self {
            Route::Home => ("FEmusic_home".into(), None, false),
            Route::Explore => ("FEmusic_explore".into(), None, false),
            Route::Charts => ("FEmusic_charts".into(), None, false),
            Route::Moods => ("FEmusic_moods_and_genres".into(), None, false),
            Route::New => ("FEmusic_new_releases".into(), None, false),
            Route::Browse { id, params } => (id.clone(), params.clone(), false),
            Route::Search { q, params } => (q.clone(), params.clone(), true),
            _ => return None,
        })
    }
}

pub enum Action {
    Go(Route),
    Item(Item),
    PlaySongs(Vec<Song>, usize),
    PlaySong(Song),
    PlayEndpoint(Endpoint, Option<Song>),
    PlayPage(Endpoint),
    AddNext(Vec<Song>),
    AddEnd(Vec<Song>),
    Jump(usize),
    Remove(usize),
    Move(usize, usize),
    Search(String),
    MorePage(Route),
}

/// What render code needs, borrowed for one frame.
pub struct View {
    pub pal: Pal,
    pub icons: bool,
    pub img: Arc<images::Images>,
    pub music: Arc<Music>,
    pub desk: Arc<Desk>,
}

#[derive(Default)]
pub struct Slot {
    pub page: Option<Page>,
    pub err: String,
    pub loading: bool,
    pub more_loading: bool,
}

pub struct App {
    pub music: Arc<Music>,
    pub desk: Arc<Desk>,
    pub settings: Arc<Mutex<Settings>>,
    img: Arc<images::Images>,
    icons: bool,
    dark: bool,
    pal: Pal,
    hist: Vec<Route>,
    pos: usize,
    pages: HashMap<Route, Arc<Mutex<Slot>>>,
    search: String,
    suggest: Arc<Mutex<(String, Suggest)>>,
    suggest_at: Option<std::time::Instant>,
    sugg_open: bool,
    /// Signed in Google account (None = signed out).
    pub acct: Arc<Mutex<Option<Account>>>,
    pub acct_msg: Arc<Mutex<String>>,
    pub acct_busy: Arc<AtomicBool>,
    /// Pages to reload (after signing in or out).
    reset: Arc<AtomicBool>,
    /// (song id, liked by the account; None = asking)
    liked: Arc<Mutex<(String, Option<bool>)>>,
    right: Option<panels::Tab>,
    pub quit: Arc<AtomicBool>,
    pub visible: Arc<AtomicBool>,
    selftest: Option<selftest::Run>,
    pub ui_state: panels::UiState,
    seek_drag: Option<f32>,
    last_theme_check: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, music: Arc<Music>, desk: Arc<Desk>, settings: Arc<Mutex<Settings>>, selftest: bool) -> App {
        let icons = theme::fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let dark = Self::want_dark(&settings.lock().theme);
        let pal = theme::pal(dark);
        theme::apply(&cc.egui_ctx, &pal);
        let img = Arc::new(images::Images::new(cc.egui_ctx.clone(), music.api.http().clone()));
        let search = String::new();
        let mut app = App {
            music,
            desk,
            settings,
            img,
            icons,
            dark,
            pal,
            hist: vec![Route::Home],
            pos: 0,
            pages: HashMap::new(),
            search,
            suggest: Default::default(),
            suggest_at: None,
            sugg_open: false,
            acct: Arc::new(Mutex::new(None)),
            acct_msg: Default::default(),
            acct_busy: Default::default(),
            reset: Default::default(),
            liked: Default::default(),
            right: Some(panels::Tab::Queue),
            quit: Arc::new(AtomicBool::new(false)),
            visible: Arc::new(AtomicBool::new(true)),
            selftest: selftest.then(selftest::Run::default),
            ui_state: Default::default(),
            seek_drag: None,
            last_theme_check: 0.0,
        };
        if app.selftest.is_some() {
            selftest::preload(&mut app);
        } else {
            if app.music.api.signed_in() {
                *app.acct.lock() = Account::load();
                app.refresh_account();
            }
            app.load(&Route::Home);
        }
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        app
    }

    /// Read the name and picture of the account again (also tells when the sign-in expired).
    fn refresh_account(&self) {
        let (api, acct, msg) = (self.music.api.clone(), self.acct.clone(), self.acct_msg.clone());
        std::thread::spawn(move || match api.account_info() {
            Ok((name, handle, photo)) => {
                let mut g = acct.lock();
                if let Some(a) = g.as_mut()
                    && (a.name != name || a.photo != photo || a.handle != handle)
                {
                    (a.name, a.handle, a.photo) = (name, handle, photo);
                    a.save();
                }
            }
            Err(e) => {
                crate::log::add("TÀI KHOẢN", &e);
                *msg.lock() = format!("Đăng nhập có vẻ đã hết hạn: {e}");
            }
        });
    }

    /// Sign in with the app's window (`browser` None) or by copying a browser's YouTube sign-in.
    pub fn sign_in(&self, browser: Option<String>) {
        if self.acct_busy.swap(true, Ordering::Relaxed) {
            return;
        }
        let (api, tools, acct, msg, busy, reset) = (self.music.api.clone(), self.music.tools.clone(), self.acct.clone(), self.acct_msg.clone(), self.acct_busy.clone(), self.reset.clone());
        *msg.lock() = match browser.as_deref() {
            Some("@chrome") => "Đăng nhập trong cửa sổ Chrome vừa mở. Xong thì cửa sổ tự đóng.".into(),
            Some(b) => format!("Đang đọc đăng nhập YouTube của {b}…"),
            None => "Đăng nhập trong cửa sổ vừa mở…".into(),
        };
        std::thread::spawn(move || {
            let got = match browser.as_deref() {
                Some("@chrome") => account::sign_in_browser(),
                Some(b) => account::from_browser(&tools, api.http(), b),
                None => account::sign_in_window(),
            };
            let r = got.and_then(|c| {
                api.set_cookie(Some(&c));
                api.account_info().map(|i| (c, i))
            });
            match r {
                Ok((cookie, (name, handle, photo))) => {
                    let a = Account { cookie, name, handle, photo };
                    a.save();
                    *tools.cookie_file.lock() = Some(account::cookie_file());
                    crate::log::add("TÀI KHOẢN", &format!("Đã đăng nhập {} {}", a.name, a.handle));
                    *msg.lock() = format!("Đã đăng nhập: {}", a.name);
                    *acct.lock() = Some(a);
                    reset.store(true, Ordering::Relaxed);
                }
                Err(e) => {
                    let old = acct.lock().clone();
                    api.set_cookie(old.as_ref().map(|a| a.cookie.as_str()));
                    crate::log::add("TÀI KHOẢN", &format!("Đăng nhập lỗi: {e}"));
                    *msg.lock() = format!("Chưa đăng nhập được: {e}");
                }
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    pub fn sign_out(&self) {
        Account::clear();
        self.music.api.set_cookie(None);
        *self.music.tools.cookie_file.lock() = None;
        *self.acct.lock() = None;
        *self.liked.lock() = Default::default();
        *self.acct_msg.lock() = "Đã đăng xuất".into();
        crate::log::add("TÀI KHOẢN", "Đã đăng xuất");
        self.reset.store(true, Ordering::Relaxed);
    }

    fn want_dark(t: &str) -> bool {
        match t {
            "dark" => true,
            "light" => false,
            _ => crate::sys::system_dark(),
        }
    }

    pub fn set_theme(&mut self, ctx: &egui::Context, t: &str) {
        {
            let mut s = self.settings.lock();
            s.theme = t.to_string();
            s.save();
        }
        self.dark = Self::want_dark(t);
        self.pal = theme::pal(self.dark);
        theme::apply(ctx, &self.pal);
    }

    fn route(&self) -> Route {
        self.hist[self.pos].clone()
    }

    fn go(&mut self, r: Route) {
        if self.route() == r {
            return;
        }
        self.hist.truncate(self.pos + 1);
        self.hist.push(r.clone());
        if self.hist.len() > 60 {
            self.hist.remove(0);
        }
        self.pos = self.hist.len() - 1;
        self.load(&r);
    }

    /// Start loading a page if it is not loaded (or failed).
    fn load(&mut self, r: &Route) {
        let Some((id, params, search)) = r.source() else { return };
        let slot = self.pages.entry(r.clone()).or_default().clone();
        {
            let mut s = slot.lock();
            if s.loading || s.page.is_some() {
                return;
            }
            s.loading = true;
            s.err.clear();
        }
        let api = self.music.api.clone();
        std::thread::spawn(move || {
            let res = if search { api.search(&id, params.as_deref()) } else { api.browse(&id, params.as_deref()) };
            let mut s = slot.lock();
            s.loading = false;
            match res {
                Ok(p) => s.page = Some(p),
                Err(e) => s.err = e,
            }
        });
    }

    fn reload(&mut self, r: &Route) {
        self.pages.remove(r);
        self.load(r);
    }

    fn more(&mut self, r: &Route) {
        let Some(slot) = self.pages.get(r).cloned() else { return };
        let token = {
            let mut s = slot.lock();
            if s.more_loading {
                return;
            }
            let Some(t) = s.page.as_ref().and_then(|p| p.continuation.clone()) else { return };
            s.more_loading = true;
            t
        };
        let api = self.music.api.clone();
        std::thread::spawn(move || {
            let res = api.browse_more(&token);
            let mut s = slot.lock();
            s.more_loading = false;
            if let (Ok(more), Some(p)) = (res, s.page.as_mut()) {
                // playlist continuations extend the last song list, others add shelves
                let only_songs = more.shelves.iter().all(|x| x.list && x.title.is_empty());
                if only_songs && let Some(last) = p.shelves.iter_mut().rev().find(|x| x.list) {
                    for sh in more.shelves {
                        last.items.extend(sh.items);
                    }
                } else {
                    p.shelves.extend(more.shelves);
                }
                p.continuation = more.continuation;
            } else if let Some(p) = s.page.as_mut() {
                p.continuation = None;
            }
        });
    }

    fn act(&mut self, a: Action) {
        let m = self.music.clone();
        match a {
            Action::Go(r) => self.go(r),
            Action::Item(it) => match (&it.song, &it.endpoint) {
                (Some(s), _) => m.play_song(s.clone()),
                (None, Some(e)) if e.is_play() => m.play_endpoint(e.clone(), None),
                (None, Some(e)) => {
                    if let Some(r) = Route::browse_of(e) {
                        self.go(r)
                    }
                }
                _ => {}
            },
            Action::PlaySongs(list, i) => m.play_list(list, i),
            Action::PlaySong(s) => m.play_song(s),
            Action::PlayEndpoint(e, f) => m.play_endpoint(e, f),
            Action::PlayPage(e) => {
                if e.is_play() {
                    m.play_endpoint(e, None);
                } else if let Endpoint::Browse { browse_id, params, .. } = e {
                    std::thread::spawn(move || {
                        if let Ok(p) = m.api.browse(&browse_id, params.as_deref()) {
                            match p.header.as_ref().and_then(|h| h.play.clone()) {
                                Some(pe) => m.play_endpoint(pe, None),
                                None => m.play_list(p.songs(), 0),
                            }
                        }
                    });
                }
            }
            Action::AddNext(s) => m.add_next(s),
            Action::AddEnd(s) => m.add_end(s),
            Action::Jump(i) => m.jump(i),
            Action::Remove(i) => m.remove(i),
            Action::Move(a, b) => m.move_item(a, b),
            Action::Search(q) => {
                let q = q.trim().to_string();
                if q.is_empty() {
                    return;
                }
                {
                    let mut s = self.settings.lock();
                    s.recent_searches.retain(|x| x != &q);
                    s.recent_searches.insert(0, q.clone());
                    s.recent_searches.truncate(12);
                    s.save();
                }
                self.search = q.clone();
                let r = Route::Search { q, params: None };
                self.pages.remove(&r);
                self.go(r.clone());
                self.load(&r);
            }
            Action::MorePage(r) => self.more(&r),
        }
    }

    fn view(&self) -> View {
        View { pal: self.pal, icons: self.icons, img: self.img.clone(), music: self.music.clone(), desk: self.desk.clone() }
    }

    // ------------------------------------------------------------ sidebar
    fn sidebar(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let v = self.view();
        let p = v.pal;
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            widgets::dots(ui, "NAVIMUSIC", 2.2, p.text, false);
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, p.accent);
        });
        ui.add_space(12.0);
        // search
        let te = egui::TextEdit::singleline(&mut self.search)
            .hint_text("Tìm bài hát, nghệ sĩ, đĩa nhạc")
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(10.0, 8.0));
        let r = ui.add(te);
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (r.has_focus() || r.lost_focus()) && enter {
            self.sugg_open = false;
            acts.push(Action::Search(self.search.clone()));
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            r.request_focus();
        }
        if r.gained_focus() || r.changed() {
            self.sugg_open = true;
        }
        if r.changed() {
            self.suggest_at = Some(std::time::Instant::now());
        }
        if let Some(t) = self.suggest_at
            && t.elapsed().as_millis() > 250
        {
            self.suggest_at = None;
            let q = self.search.trim().to_string();
            if !q.is_empty() {
                let (api, sg) = (self.music.api.clone(), self.suggest.clone());
                std::thread::spawn(move || {
                    if let Ok(list) = api.suggestions(&q) {
                        *sg.lock() = (q, list);
                    }
                });
            }
        }
        if self.sugg_open {
            self.suggest_popup(ui, &v, r.rect, acts);
        }
                ui.add_space(10.0);
        let route = self.route();
        let signed = self.acct.lock().is_some();
        let nav = [
            (theme::HOME, "Trang chủ", Route::Home),
            (theme::EXPLORE, "Khám phá", Route::Explore),
            (theme::CHART, "Bảng xếp hạng", Route::Charts),
            (theme::MOOD, "Tâm trạng, thể loại", Route::Moods),
            (theme::NEW, "Bản phát hành mới", Route::New),
        ];
        for (i, t, r) in nav {
            if nav_item(ui, &v, &i, t, route == r).clicked() {
                acts.push(Action::Go(r));
            }
        }
        if signed {
            ui.add_space(6.0);
            ui.label(egui::RichText::new("THƯ VIỆN").size(11.0).color(p.sub));
            for (i, t, id) in [(theme::HEART, "Bài hát đã thích", "VLLM"), (theme::LIBRARY, "Danh sách phát", "FEmusic_liked_playlists"), (theme::HISTORY, "Đã nghe gần đây", "FEmusic_history")] {
                let r = Route::Browse { id: id.into(), params: None };
                if nav_item(ui, &v, &i, t, route == r).clicked() {
                    acts.push(Action::Go(r));
                }
            }
        }
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
        for (i, t, r) in [(theme::NOW, "Đang phát", Route::Now), (theme::DEVICE, "ESP32 và màn chờ", Route::Esp), (theme::SETTINGS, "Cài đặt", Route::Settings), (theme::LOG, "Nhật ký", Route::Log)] {
            if nav_item(ui, &v, &i, t, route == r).clicked() {
                acts.push(Action::Go(r));
            }
        }
        // bottom: ESP32 status and clock
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(12.0);
            let con = self.desk.link.is_connected();
            let dv = self.desk.view.lock().clone();
            let st = if con {
                let fw = dv.esp_ver(&self.desk.link);
                format!("ESP32 · desktop mode{}", if fw.is_empty() { String::new() } else { format!(" · v{fw}") })
            } else {
                self.desk.link.status()
            };
            let r = ui.horizontal(|ui| {
                ui.add_space(6.0);
                let (rr, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(rr.center(), 4.0, if con { p.ok } else { p.accent });
                ui.add(egui::Label::new(egui::RichText::new(st).size(12.0).color(p.sub)).truncate());
            });
            if r.response.interact(egui::Sense::click()).clicked() {
                acts.push(Action::Go(Route::Esp));
            }
            ui.add_space(2.0);
            self.account_chip(ui, &v, acts);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                widgets::dots(ui, &chrono::Local::now().format("%H:%M").to_string(), 3.0, p.text, true);
            });
        });
    }
}

impl App {
    /// Suggestions below the search box: recent searches, suggested queries and quick results.
    /// Stays open while it is clicked (it does not need the text box focus).
    fn suggest_popup(&mut self, ui: &mut Ui, v: &View, anchor: egui::Rect, acts: &mut Vec<Action>) {
        let p = v.pal;
        let q = self.search.trim().to_string();
        let sg = self.suggest.lock().clone();
        let (queries, items): (Vec<String>, Vec<Item>) = if q.is_empty() {
            (self.settings.lock().recent_searches.clone(), vec![])
        } else if sg.0 == q {
            (sg.1.queries.clone(), sg.1.items.clone())
        } else {
            (vec![], vec![])
        };
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.sugg_open = false;
            return;
        }
        if queries.is_empty() && items.is_empty() {
            // nothing to show yet; close when the box is left
            if ctx.input(|i| i.pointer.any_pressed()) && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| anchor.contains(p)) {
                self.sugg_open = false;
            }
            return;
        }
        let width = 380.0f32.max(anchor.width());
        let mut pick: Option<Action> = None;
        let area = egui::Area::new(egui::Id::unique("navimusic-suggest"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 4.0))
            .show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(8).corner_radius(12).show(ui, |ui| {
                    ui.set_width(width);
                    if q.is_empty() {
                        ui.label(egui::RichText::new("TÌM GẦN ĐÂY").size(11.0).color(p.sub));
                    }
                    for s in queries.iter().take(7) {
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
                        if r.hovered() {
                            ui.painter().rect_filled(rect, 6, p.card2);
                        }
                        ui.painter().text(rect.left_center() + egui::vec2(14.0, 0.0), egui::Align2::CENTER_CENTER, widgets::ic(v, &theme::SEARCH), widgets::icon_font(12.0), p.sub);
                        ui.painter().text(rect.left_center() + egui::vec2(32.0, 0.0), egui::Align2::LEFT_CENTER, s, egui::FontId::proportional(13.5), p.text);
                        if r.clicked() {
                            pick = Some(Action::Search(s.clone()));
                            self.search = s.clone();
                        }
                    }
                    if !items.is_empty() {
                        ui.separator();
                    }
                    for it in items.iter().take(5) {
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 50.0), egui::Sense::click());
                        if r.hovered() {
                            ui.painter().rect_filled(rect, 6, p.card2);
                        }
                        let tr = egui::Rect::from_min_size(rect.left_top() + egui::vec2(6.0, 5.0), egui::vec2(40.0, 40.0));
                        let rad = if it.kind == crate::ytm::model::Kind::Artist { 20 } else { 6 };
                        widgets::paint_thumb(ui, v, &it.thumb, tr, rad);
                        let tw = width - 70.0;
                        let t = ui.painter().layout_no_wrap(it.title.clone(), theme::semi(13.5), p.text);
                        let t = if t.size().x > tw { ui.painter().layout(it.title.chars().take(48).collect::<String>() + "…", theme::semi(13.5), p.text, f32::INFINITY) } else { t };
                        ui.painter().with_clip_rect(rect).galley(rect.left_top() + egui::vec2(56.0, 7.0), t, p.text);
                        ui.painter().with_clip_rect(rect).text(rect.left_top() + egui::vec2(56.0, 28.0), egui::Align2::LEFT_TOP, &it.subtitle, egui::FontId::proportional(12.0), p.sub);
                        if r.clicked() {
                            pick = Some(Action::Item(it.clone()));
                        }
                    }
                });
            });
        let popup = area.response.rect;
        if let Some(a) = pick {
            self.sugg_open = false;
            acts.push(a);
        } else if ctx.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            && !popup.contains(pos)
            && !anchor.contains(pos)
        {
            self.sugg_open = false;
        }
    }

    /// Account at the bottom of the sidebar: picture and name, or "Đăng nhập".
    fn account_chip(&mut self, ui: &mut Ui, v: &View, acts: &mut Vec<Action>) {
        let p = v.pal;
        let a = self.acct.lock().clone();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
        if r.hovered() {
            ui.painter().rect_filled(rect, 8, p.card);
        }
        let c = egui::pos2(rect.left() + 22.0, rect.center().y);
        match &a {
            Some(a) => {
                let pr = egui::Rect::from_center_size(c, egui::vec2(28.0, 28.0));
                widgets::paint_thumb(ui, v, &a.photo, pr, 14);
                ui.painter().text(egui::pos2(rect.left() + 44.0, rect.center().y - 7.0), egui::Align2::LEFT_CENTER, &a.name, theme::semi(13.0), p.text);
                ui.painter().text(egui::pos2(rect.left() + 44.0, rect.center().y + 9.0), egui::Align2::LEFT_CENTER, if a.handle.is_empty() { "Tài khoản Google" } else { &a.handle }, egui::FontId::proportional(11.5), p.sub);
            }
            None => {
                ui.painter().circle_stroke(c, 13.0, egui::Stroke::new(1.0, p.sub));
                ui.painter().text(c, egui::Align2::CENTER_CENTER, widgets::ic(v, &theme::PERSON), widgets::icon_font(13.0), p.sub);
                let busy = self.acct_busy.load(Ordering::Relaxed);
                ui.painter().text(egui::pos2(rect.left() + 44.0, rect.center().y), egui::Align2::LEFT_CENTER, if busy { "Đang đăng nhập…" } else { "Đăng nhập Google" }, theme::semi(13.0), p.text);
            }
        }
        let r = r.on_hover_text(if a.is_some() { "Tài khoản (Cài đặt)" } else { "Đăng nhập để có thư viện và gợi ý riêng của bạn" });
        if r.clicked() {
            if a.is_some() {
                acts.push(Action::Go(Route::Settings));
            } else {
                self.sign_in(None);
            }
        }
    }
}

fn nav_item(ui: &mut Ui, v: &View, i: &theme::Ic, t: &str, on: bool) -> egui::Response {
    let p = v.pal;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
    if on || r.hovered() {
        ui.painter().rect_filled(rect, 8, if on { p.card2 } else { p.card });
    }
    let col = if on { p.text } else { p.text.gamma_multiply(0.8) };
    ui.painter().text(egui::pos2(rect.left() + 20.0, rect.center().y), egui::Align2::CENTER_CENTER, widgets::ic(v, i), widgets::icon_font(15.0), if on { p.accent } else { col });
    ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y), egui::Align2::LEFT_CENTER, t, theme::semi(14.0), col);
    r
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.quit.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // close button hides to the tray; "Thoát" in the tray menu quits
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit.load(Ordering::Relaxed) && self.selftest.is_none() && cfg!(windows) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.visible.store(false, Ordering::Relaxed);
        }
        // follow Windows light / dark
        let t = ctx.input(|i| i.time);
        if t - self.last_theme_check > 5.0 {
            self.last_theme_check = t;
            if self.settings.lock().theme == "system" {
                let d = crate::sys::system_dark();
                if d != self.dark {
                    self.dark = d;
                    self.pal = theme::pal(d);
                    theme::apply(&ctx, &self.pal);
                }
            }
        }
        // space = play / pause when no text field has focus
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.music.toggle();
        }
        if ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Extra1)) && self.pos > 0 {
            self.pos -= 1;
        }
        if ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Extra2)) && self.pos + 1 < self.hist.len() {
            self.pos += 1;
        }

        // bigger window, bigger app: scale with the window (1280 x 820 = 100%)
        if self.selftest.is_none() {
            let z = ctx.zoom_factor();
            let full = ctx.content_rect();
            let want = ((full.width() * z / 1280.0).min(full.height() * z / 820.0)).clamp(1.0, 1.6);
            let want = (want * 20.0).round() / 20.0;
            if (want - z).abs() > 0.01 {
                ctx.set_zoom_factor(want);
            }
        }
        if self.reset.swap(false, Ordering::Relaxed) {
            self.pages.clear();
            let r = self.route();
            self.load(&r);
        }
        let mut acts: Vec<Action> = vec![];
        let p = self.pal;
        // glass: blurred cover of the playing song behind see-through panels
        {
            let full = ctx.content_rect();
            ui.painter().rect_filled(full, 0, p.ink);
            let cover = self.music.now().song.map(|s| crate::img::big_thumb(&s.thumb, 120)).unwrap_or_default();
            if let Some(img) = self.img.blurred(&cover) {
                let tint = if p.dark { Color32::from_gray(150) } else { Color32::from_white_alpha(150) };
                let uv = widgets::cover_uv(egui::vec2(48.0, 48.0), full.size(), false);
                img.uv(uv).tint(tint).paint_at(ui, full);
            }
        }
        self.like_watch();
        egui::Panel::bottom("player")
            .exact_size(88.0)
            .frame(egui::Frame::new().fill(p.side).inner_margin(egui::Margin::symmetric(16, 10)))
            .show(ui, |ui| self.player_bar(ui, &mut acts));
        egui::Panel::left("side")
            .exact_size(232.0)
            .frame(egui::Frame::new().fill(p.side).inner_margin(egui::Margin::symmetric(12, 0)))
            .show(ui, |ui| self.sidebar(ui, &mut acts));
        if let Some(tab) = self.right {
            egui::Panel::right("right")
                .default_size(340.0)
                .size_range(280.0..=520.0)
                .resizable(true)
                .frame(egui::Frame::new().fill(p.side).inner_margin(egui::Margin::symmetric(12, 12)))
                .show(ui, |ui| panels::right(self, ui, tab, &mut acts));
        }
        egui::CentralPanel::no_frame().frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin { left: 24, right: 16, top: 12, bottom: 0 })).show(ui, |ui| {
            self.top_bar(ui);
            let r = self.route();
            match r {
                Route::Now => panels::now_playing(self, ui, &mut acts),
                Route::Esp => panels::esp(self, ui),
                Route::Settings => panels::settings(self, ui),
                Route::Log => panels::log(self, ui),
                _ => pages::show(self, ui, &r, &mut acts),
            }
        });
        for a in acts {
            self.act(a);
        }
        if let Some(st) = self.selftest.as_mut() {
            let next = st.step(&ctx);
            if let Some(r) = next {
                self.go(r);
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(if self.music.now().playing { 250 } else { 1000 }));
    }
}

impl App {
    fn top_bar(&mut self, ui: &mut Ui) {
        let v = self.view();
        ui.horizontal(|ui| {
            let back = widgets::icon_btn(ui, &v, &theme::BACK, 30.0, false, "Quay lại");
            let fwd = widgets::icon_btn(ui, &v, &theme::FORWARD, 30.0, false, "Tiến tới");
            let rel = widgets::icon_btn(ui, &v, &theme::REFRESH, 30.0, false, "Tải lại trang");
            if back.clicked() && self.pos > 0 {
                self.pos -= 1;
            }
            if fwd.clicked() && self.pos + 1 < self.hist.len() {
                self.pos += 1;
            }
            if rel.clicked() {
                let r = self.route();
                self.reload(&r);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dark = self.dark;
                let i = if dark { theme::SUN } else { theme::MOON };
                if widgets::icon_btn(ui, &v, &i, 30.0, false, "Đổi sáng / tối").clicked() {
                    let ctx = ui.ctx().clone();
                    let t = if dark { "light" } else { "dark" };
                    self.set_theme(&ctx, t);
                }
                let d = self.desk.view.lock().clone();
                let stats = format!(
                    "CPU {}%  RAM {}%  {}",
                    if d.cpu >= 0 { d.cpu.to_string() } else { "--".into() },
                    if d.ram >= 0 { d.ram.to_string() } else { "--".into() },
                    if d.bat >= 0 { format!("PIN {}%{}", d.bat, if d.chg { "+" } else { "" }) } else { "AC".into() }
                );
                ui.label(egui::RichText::new(stats).size(12.0).color(v.pal.sub));
            });
        });
        ui.add_space(4.0);
    }

    /// Ask YouTube Music whether the playing song is liked (once per song, when signed in).
    fn like_watch(&self) {
        if self.acct.lock().is_none() {
            return;
        }
        let Some(s) = self.music.now().song else { return };
        let mut g = self.liked.lock();
        if g.0 == s.id {
            return;
        }
        *g = (s.id.clone(), None);
        let (api, liked, id) = (self.music.api.clone(), self.liked.clone(), s.id.clone());
        std::thread::spawn(move || {
            let st = api.liked(&id).unwrap_or(false);
            let mut g = liked.lock();
            if g.0 == id {
                g.1 = Some(st);
            }
        });
    }

    fn set_like(&self, id: &str, on: bool) {
        *self.liked.lock() = (id.to_string(), Some(on));
        let (api, liked, id) = (self.music.api.clone(), self.liked.clone(), id.to_string());
        std::thread::spawn(move || {
            if let Err(e) = api.like(&id, on) {
                crate::log::add("TÀI KHOẢN", &format!("Không lưu được lượt thích: {e}"));
                let mut g = liked.lock();
                if g.0 == id {
                    g.1 = Some(!on);
                }
            }
        });
    }

    fn player_bar(&mut self, ui: &mut Ui, acts: &mut Vec<Action>) {
        let v = self.view();
        let p = v.pal;
        let n = self.music.now();
        let w = ui.available_width();
        let side_w = (w * 0.28).clamp(220.0, 360.0);
        ui.horizontal_centered(|ui| {
            // left: cover + title
            ui.allocate_ui(egui::vec2(side_w, 66.0), |ui| {
                ui.horizontal_centered(|ui| {
                    let url = n.song.as_ref().map(|s| s.thumb.clone()).unwrap_or_default();
                    if widgets::thumb(ui, &v, &url, egui::vec2(64.0, 64.0), 8).on_hover_text("Đang phát").clicked() {
                        acts.push(Action::Go(Route::Now));
                    }
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        let (t, a) = match &n.song {
                            Some(s) => (s.title.clone(), s.artist_text()),
                            None => ("Chưa phát bài nào".into(), "Tìm một bài để bắt đầu".into()),
                        };
                        ui.add(egui::Label::new(egui::RichText::new(t).font(theme::semi(14.5))).truncate());
                        let sub = if n.loading {
                            if n.status.is_empty() { "Đang mở…".to_string() } else { n.status.clone() }
                        } else if !n.error.is_empty() {
                            n.error.clone()
                        } else {
                            a
                        };
                        let col = if !n.error.is_empty() { p.accent } else { p.sub };
                        let r = ui.add(egui::Label::new(egui::RichText::new(sub).size(12.5).color(col)).truncate().sense(egui::Sense::click()));
                        if let Some(s) = &n.song
                            && let Some(id) = s.artists.first().and_then(|x| x.id.clone())
                            && r.clicked()
                        {
                            acts.push(Action::Go(Route::Browse { id, params: None }));
                        }
                        if !n.error.is_empty() {
                            r.on_hover_text(&n.error);
                        }
                    });
                });
            });
            // center: transport + seek
            let cw = (w - 2.0 * side_w - 20.0).max(260.0);
            ui.allocate_ui(egui::vec2(cw, 66.0), |ui| {
                ui.vertical_centered(|ui| {
                    let q = self.music.q.lock();
                    let (shuf, rep) = (q.shuffle, q.repeat);
                    drop(q);
                    ui.horizontal(|ui| {
                        let total = 32.0 * 4.0 + 42.0 + 8.0 * 4.0;
                        ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                        if widgets::icon_btn(ui, &v, &theme::SHUFFLE, 32.0, shuf, "Trộn bài").clicked() {
                            self.music.set_shuffle(!shuf);
                            let mut s = self.settings.lock();
                            s.shuffle = !shuf;
                            s.save();
                        }
                        if widgets::icon_btn(ui, &v, &theme::PREV, 32.0, false, "Bài trước").clicked() {
                            self.music.prev();
                        }
                        let pi = if n.playing { theme::PAUSE } else { theme::PLAY };
                        if widgets::big_btn(ui, &v, &pi, 42.0, if n.playing { "Tạm dừng (Space)" } else { "Phát (Space)" }).clicked() {
                            self.music.toggle();
                        }
                        if widgets::icon_btn(ui, &v, &theme::NEXT, 32.0, false, "Bài sau").clicked() {
                            self.music.next();
                        }
                        use crate::player::queue::Repeat;
                        let ri = if rep == Repeat::One { theme::REPEAT1 } else { theme::REPEAT };
                        let tip = match rep {
                            Repeat::Off => "Lặp lại: tắt",
                            Repeat::All => "Lặp lại: cả danh sách",
                            Repeat::One => "Lặp lại: một bài",
                        };
                        if widgets::icon_btn(ui, &v, &ri, 32.0, rep != Repeat::Off, tip).clicked() {
                            let r = rep.cycle();
                            self.music.set_repeat(r);
                            let mut s = self.settings.lock();
                            s.repeat = match r {
                                Repeat::Off => "off",
                                Repeat::All => "all",
                                Repeat::One => "one",
                            }
                            .into();
                            s.save();
                        }
                    });
                    ui.horizontal(|ui| {
                        let dur = n.dur_ms.max(1);
                        let pos = self.seek_drag.map(|f| (f * dur as f32) as u64).unwrap_or(n.pos_ms).min(dur);
                        ui.label(egui::RichText::new(widgets::mmss(pos)).size(11.5).color(p.sub));
                        let bw = (ui.available_width() - 44.0).max(60.0);
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(bw, 14.0), egui::Sense::click_and_drag());
                        let y = rect.center().y;
                        let frac = pos as f32 / dur as f32;
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left(), y - 2.0), egui::pos2(rect.right(), y + 2.0)), 2, p.card2);
                        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left(), y - 2.0), egui::pos2(rect.left() + rect.width() * frac, y + 2.0)), 2, if r.hovered() || r.dragged() { p.accent } else { p.text });
                        if r.hovered() || r.dragged() {
                            ui.painter().circle_filled(egui::pos2(rect.left() + rect.width() * frac, y), 6.0, p.text);
                        }
                        if let Some(pp) = r.interact_pointer_pos()
                            && (r.dragged() || r.clicked())
                        {
                            self.seek_drag = Some(((pp.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
                        }
                        if (r.drag_stopped() || r.clicked())
                            && let Some(f) = self.seek_drag.take()
                        {
                            self.music.seek((f * n.dur_ms as f32) as u64);
                        }
                        ui.label(egui::RichText::new(widgets::mmss(n.dur_ms)).size(11.5).color(p.sub));
                    });
                });
            });
            // right: volume, panels
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let lyr_on = self.right == Some(panels::Tab::Lyrics);
                if widgets::icon_btn(ui, &v, &theme::LYRICS, 32.0, lyr_on, "Lời bài hát").clicked() {
                    self.right = if lyr_on { None } else { Some(panels::Tab::Lyrics) };
                }
                let q_on = self.right == Some(panels::Tab::Queue);
                if widgets::icon_btn(ui, &v, &theme::LIST, 32.0, q_on, "Tiếp theo").clicked() {
                    self.right = if q_on { None } else { Some(panels::Tab::Queue) };
                }
                if self.acct.lock().is_some()
                    && let Some(s) = &n.song
                {
                    let (id, st) = self.liked.lock().clone();
                    let on = id == s.id && st == Some(true);
                    let i = if on { theme::HEART_ON } else { theme::HEART };
                    if widgets::icon_btn(ui, &v, &i, 32.0, on, if on { "Bỏ thích" } else { "Thích (lưu vào Bài hát đã thích)" }).clicked() && id == s.id && st.is_some() {
                        self.set_like(&s.id, !on);
                    }
                }
                let mut vol = self.music.volume();
                let r = ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false).trailing_fill(true));
                if r.changed() {
                    self.music.set_volume(vol);
                }
                if r.drag_stopped() || r.lost_focus() {
                    let mut s = self.settings.lock();
                    s.volume = vol;
                    s.save();
                }
                let vi = if vol <= 0.001 { theme::MUTE } else { theme::VOLUME };
                if widgets::icon_btn(ui, &v, &vi, 30.0, false, "Âm lượng trong app").clicked() {
                    self.music.set_volume(if vol > 0.0 { 0.0 } else { 0.8 });
                }
            });
        });
        let _ = Color32::BLACK;
    }
}

mod selftest {
    //! `--selftest`: open the window, show every page from saved YouTube Music responses, then exit 0.
    use super::*;

    #[derive(Default)]
    pub struct Run {
        frame: u32,
        idx: usize,
    }

    pub static OK: AtomicBool = AtomicBool::new(false);

    const PAGES: &[(&str, &[u8])] = &[
        ("home", include_bytes!("../../tests/fixtures/home.json.gz")),
        ("explore", include_bytes!("../../tests/fixtures/explore.json.gz")),
        ("charts", include_bytes!("../../tests/fixtures/charts.json.gz")),
        ("moods", include_bytes!("../../tests/fixtures/moods.json.gz")),
        ("new_releases", include_bytes!("../../tests/fixtures/new_releases.json.gz")),
        ("search_all", include_bytes!("../../tests/fixtures/search_all.json.gz")),
        ("album", include_bytes!("../../tests/fixtures/album.json.gz")),
        ("artist", include_bytes!("../../tests/fixtures/artist.json.gz")),
        ("playlist", include_bytes!("../../tests/fixtures/playlist.json.gz")),
        ("next_radio", include_bytes!("../../tests/fixtures/next_radio.json.gz")),
    ];

    fn json(gz: &[u8]) -> serde_json::Value {
        use std::io::Read;
        let mut s = String::new();
        flate2::read::GzDecoder::new(gz).read_to_string(&mut s).expect("fixture");
        serde_json::from_str(&s).expect("fixture json")
    }

    fn route_of(name: &str) -> Route {
        match name {
            "home" => Route::Home,
            "explore" => Route::Explore,
            "charts" => Route::Charts,
            "moods" => Route::Moods,
            "new_releases" => Route::New,
            "search_all" => Route::Search { q: "Son Tung MTP".into(), params: None },
            n => Route::Browse { id: format!("test:{n}"), params: None },
        }
    }

    pub fn preload(app: &mut App) {
        for (name, gz) in PAGES {
            let v = json(gz);
            if *name == "next_radio" {
                let w = crate::ytm::parse::watch_next(&v);
                assert!(w.songs.len() > 10, "selftest: queue");
                let mut q = app.music.q.lock();
                q.set(w.songs, 0);
                continue;
            }
            let page = crate::ytm::parse::page(&v);
            assert!(!page.shelves.is_empty(), "selftest: {name} has no shelves");
            app.pages.insert(route_of(name), Arc::new(Mutex::new(Slot { page: Some(page), ..Default::default() })));
        }
    }

    impl Run {
        /// Next route to show, or None. Quits after the last one.
        pub fn step(&mut self, ctx: &egui::Context) -> Option<Route> {
            self.frame += 1;
            ctx.request_repaint();
            // NAVIMUSIC_SELFTEST_SLOW=n: stay n frames on each page (for screenshots)
            let every = std::env::var("NAVIMUSIC_SELFTEST_SLOW").ok().and_then(|x| x.parse().ok()).unwrap_or(4u32);
            if !self.frame.is_multiple_of(every) {
                return None;
            }
            let all: Vec<Route> = PAGES
                .iter()
                .filter(|(n, _)| *n != "next_radio")
                .map(|(n, _)| route_of(n))
                .chain([Route::Now, Route::Esp, Route::Settings, Route::Log])
                .collect();
            if self.idx == 0 {
                // NAVIMUSIC_SELFTEST_FROM=n: start at page n (screenshots)
                self.idx = std::env::var("NAVIMUSIC_SELFTEST_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(0usize).min(all.len());
            }
            if self.idx >= all.len() {
                OK.store(true, Ordering::Relaxed);
                println!("SELFTEST OK: {} pages drawn", all.len());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return None;
            }
            self.idx += 1;
            Some(all[self.idx - 1].clone())
        }
    }
}

pub use selftest::OK as SELFTEST_OK;
