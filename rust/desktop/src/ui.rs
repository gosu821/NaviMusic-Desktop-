//! Cua so chinh (egui): 5 tab NHAC, TIM NHAC, MAN CHO, CAI DAT, NHAT KY, kieu Nothing den/trang, giong ban C#.

use crate::{install, net, player, sys, updater, ytmrs};
use eframe::egui::{
    self, Align, Color32, ColorImage, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use navimusic_core::desk::Desk;
use navimusic_core::link::Link;
use navimusic_core::settings::Settings;
use navimusic_core::util::mmss;
use navimusic_core::ytm::{self, Song};
use navimusic_core::{log, proto};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    card: Color32,
    card2: Color32,
    text: Color32,
    sub: Color32,
    line: Color32,
    accent: Color32,
    on_text: Color32,
    ok: Color32,
}

const DARK: Pal = Pal {
    bg: Color32::from_rgb(0x00, 0x00, 0x00),
    card: Color32::from_rgb(0x11, 0x11, 0x11),
    card2: Color32::from_rgb(0x1D, 0x1D, 0x1D),
    text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    sub: Color32::from_rgb(0x8C, 0x8C, 0x8C),
    line: Color32::from_rgb(0x2B, 0x2B, 0x2B),
    accent: Color32::from_rgb(0xD7, 0x19, 0x21),
    on_text: Color32::from_rgb(0x00, 0x00, 0x00),
    ok: Color32::from_rgb(0x3D, 0xDC, 0x84),
};

const LIGHT: Pal = Pal {
    bg: Color32::from_rgb(0xF1, 0xF1, 0xF1),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card2: Color32::from_rgb(0xEA, 0xEA, 0xEA),
    text: Color32::from_rgb(0x00, 0x00, 0x00),
    sub: Color32::from_rgb(0x6E, 0x6E, 0x6E),
    line: Color32::from_rgb(0xDC, 0xDC, 0xDC),
    accent: Color32::from_rgb(0xD7, 0x19, 0x21),
    on_text: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    ok: Color32::from_rgb(0x1E, 0x9E, 0x58),
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Music,
    Find,
    Saver,
    Set,
    Log,
}

enum Msg {
    Found(u64, Result<Vec<Song>, String>),
    Img(String, Option<ColorImage>),
    Upd(String, Option<f32>),
    UpdDone,
}

/// Phan dung chung giua cua so, khay va luong nen.
pub struct Shared {
    pub desk: Arc<Mutex<Desk>>,
    pub link: Arc<Link>,
    pub settings: Arc<Mutex<Settings>>,
    pub ytm: Arc<ytmrs::YtmRs>,
    pub builtin: Arc<player::Builtin>,
    pub dir: PathBuf,
    pub show: AtomicBool,
}

impl Shared {
    /// Tab Tim nhac phat bang trinh phat rieng (true) hay ytm-rs (false).
    fn use_builtin(&self) -> bool {
        match self.settings.lock().unwrap().player.as_str() {
            "builtin" => true,
            "ytm-rs" => false,
            _ => !self.ytm.connected(),
        }
    }
    fn save(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.settings.lock().unwrap();
        f(&mut s);
        s.save(&self.dir);
    }
}

pub struct NaviApp {
    sh: Arc<Shared>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tab: Tab,
    dark: bool,
    icons: bool,
    cover: (Option<String>, Option<TextureHandle>),
    tex: HashMap<String, Option<TextureHandle>>,
    pending: HashSet<String>,
    saver_tex: HashMap<String, Option<TextureHandle>>,
    vol: i32,
    vol_at: Instant,
    sec: i32,
    find_q: String,
    find_status: String,
    find_list: Vec<Song>,
    find_seq: u64,
    tok: String,
    upd_msg: String,
    upd_pct: Option<f32>,
    upd_busy: bool,
    first: bool,
}

const ICON_PREV: &str = "\u{E892}";
const ICON_NEXT: &str = "\u{E893}";
const ICON_PLAY: &str = "\u{E768}";
const ICON_PAUSE: &str = "\u{E769}";
const ICON_CLOSE: &str = "\u{E8BB}";
const ICON_MIN: &str = "\u{E921}";
const ICON_THEME: &str = "\u{E706}";
const ICON_ADD: &str = "\u{E710}";

fn fonts(ctx: &egui::Context) -> bool {
    let mut f = FontDefinitions::default();
    let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()))
        .join("Fonts");
    let mut load = |name: &str, files: &[&str]| -> bool {
        for file in files {
            if let Ok(b) = std::fs::read(dir.join(file)) {
                f.font_data
                    .insert(name.into(), Arc::new(FontData::from_owned(b)));
                return true;
            }
        }
        false
    };
    let ui = load("ui", &["segoeui.ttf"]);
    let semi = load("semi", &["seguisb.ttf", "segoeuib.ttf"]);
    let mono = load("mono", &["consola.ttf", "cascadiamono.ttf"]);
    let icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    if ui {
        f.families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "ui".into());
    }
    if mono {
        f.families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "mono".into());
    }
    let mut semi_fam = vec![];
    if semi {
        semi_fam.push("semi".to_string());
    }
    semi_fam.extend(f.families[&FontFamily::Proportional].clone());
    f.families.insert(FontFamily::Name("semi".into()), semi_fam);
    let mut icon_fam = vec![];
    if icons {
        icon_fam.push("icons".to_string());
    }
    icon_fam.extend(f.families[&FontFamily::Proportional].clone());
    f.families
        .insert(FontFamily::Name("icons".into()), icon_fam);
    ctx.set_fonts(f);
    icons
}

fn to_color_image(b: &[u8], w: u32, h: u32) -> Option<ColorImage> {
    let img = navimusic_core::image::decode(b)
        .ok()?
        .resize_to_fill(w, h, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

fn pct_of(s: &str) -> f32 {
    s.rsplit(':')
        .next()
        .and_then(|x| x.trim().trim_end_matches('%').parse::<f32>().ok())
        .unwrap_or(0.0)
}

fn vi_date(now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    let d = [
        "Chủ Nhật",
        "Thứ Hai",
        "Thứ Ba",
        "Thứ Tư",
        "Thứ Năm",
        "Thứ Sáu",
        "Thứ Bảy",
    ][now.weekday().num_days_from_sunday() as usize];
    format!("{d}, {}", now.format("%d/%m/%Y"))
}

// ------------------------------------------------------------------ chu ma tran diem 5x7
fn glyph(c: char) -> [&'static str; 7] {
    match c {
        '0' => [
            "01110", "10001", "10011", "10101", "11001", "10001", "01110",
        ],
        '1' => [
            "00100", "01100", "00100", "00100", "00100", "00100", "01110",
        ],
        '2' => [
            "01110", "10001", "00001", "00010", "00100", "01000", "11111",
        ],
        '3' => [
            "11111", "00010", "00100", "00010", "00001", "10001", "01110",
        ],
        '4' => [
            "00010", "00110", "01010", "10010", "11111", "00010", "00010",
        ],
        '5' => [
            "11111", "10000", "11110", "00001", "00001", "10001", "01110",
        ],
        '6' => [
            "00110", "01000", "10000", "11110", "10001", "10001", "01110",
        ],
        '7' => [
            "11111", "00001", "00010", "00100", "01000", "01000", "01000",
        ],
        '8' => [
            "01110", "10001", "10001", "01110", "10001", "10001", "01110",
        ],
        '9' => [
            "01110", "10001", "10001", "01111", "00001", "00010", "01100",
        ],
        'A' => [
            "01110", "10001", "10001", "11111", "10001", "10001", "10001",
        ],
        'B' => [
            "11110", "10001", "10001", "11110", "10001", "10001", "11110",
        ],
        'C' => [
            "01110", "10001", "10000", "10000", "10000", "10001", "01110",
        ],
        'D' => [
            "11100", "10010", "10001", "10001", "10001", "10010", "11100",
        ],
        'E' => [
            "11111", "10000", "10000", "11110", "10000", "10000", "11111",
        ],
        'F' => [
            "11111", "10000", "10000", "11110", "10000", "10000", "10000",
        ],
        'G' => [
            "01110", "10001", "10000", "10111", "10001", "10001", "01111",
        ],
        'H' => [
            "10001", "10001", "10001", "11111", "10001", "10001", "10001",
        ],
        'I' => [
            "01110", "00100", "00100", "00100", "00100", "00100", "01110",
        ],
        'J' => [
            "00111", "00010", "00010", "00010", "00010", "10010", "01100",
        ],
        'K' => [
            "10001", "10010", "10100", "11000", "10100", "10010", "10001",
        ],
        'L' => [
            "10000", "10000", "10000", "10000", "10000", "10000", "11111",
        ],
        'M' => [
            "10001", "11011", "10101", "10101", "10001", "10001", "10001",
        ],
        'N' => [
            "10001", "10001", "11001", "10101", "10011", "10001", "10001",
        ],
        'O' => [
            "01110", "10001", "10001", "10001", "10001", "10001", "01110",
        ],
        'P' => [
            "11110", "10001", "10001", "11110", "10000", "10000", "10000",
        ],
        'Q' => [
            "01110", "10001", "10001", "10001", "10101", "10010", "01101",
        ],
        'R' => [
            "11110", "10001", "10001", "11110", "10100", "10010", "10001",
        ],
        'S' => [
            "01111", "10000", "10000", "01110", "00001", "00001", "11110",
        ],
        'T' => [
            "11111", "00100", "00100", "00100", "00100", "00100", "00100",
        ],
        'U' => [
            "10001", "10001", "10001", "10001", "10001", "10001", "01110",
        ],
        'V' => [
            "10001", "10001", "10001", "10001", "10001", "01010", "00100",
        ],
        'W' => [
            "10001", "10001", "10001", "10101", "10101", "10101", "01010",
        ],
        'X' => [
            "10001", "10001", "01010", "00100", "01010", "10001", "10001",
        ],
        'Y' => [
            "10001", "10001", "10001", "01010", "00100", "00100", "00100",
        ],
        'Z' => [
            "11111", "00001", "00010", "00100", "01000", "10000", "11111",
        ],
        ':' => [
            "00000", "01100", "01100", "00000", "01100", "01100", "00000",
        ],
        '%' => [
            "11000", "11001", "00010", "00100", "01000", "10011", "00011",
        ],
        '-' => [
            "00000", "00000", "00000", "11111", "00000", "00000", "00000",
        ],
        '.' => [
            "00000", "00000", "00000", "00000", "00000", "01100", "01100",
        ],
        '/' => [
            "00000", "00001", "00010", "00100", "01000", "10000", "00000",
        ],
        '+' => [
            "00000", "00100", "00100", "11111", "00100", "00100", "00000",
        ],
        _ => ["00000"; 7],
    }
}

fn dots(ui: &mut Ui, text: &str, dot: f32, color: Color32, ghost: bool) -> egui::Response {
    let t: Vec<char> = text.to_uppercase().chars().collect();
    let p = dot * 1.5;
    let size = if t.is_empty() {
        Vec2::ZERO
    } else {
        vec2(t.len() as f32 * 6.0 * p - p + dot * 0.5, 7.0 * p)
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect.expand(1.0));
    let gc = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28);
    let r = dot / 2.0;
    for (i, ch) in t.iter().enumerate() {
        let g = glyph(*ch);
        let ox = rect.min.x + i as f32 * 6.0 * p;
        for (y, row) in g.iter().enumerate() {
            for (x, b) in row.bytes().enumerate() {
                let on = b == b'1';
                if !on && !ghost {
                    continue;
                }
                painter.circle_filled(
                    pos2(ox + x as f32 * p + r, rect.min.y + y as f32 * p + r),
                    r,
                    if on { color } else { gc },
                );
            }
        }
    }
    resp
}

impl NaviApp {
    pub fn new(cc: &eframe::CreationContext<'_>, sh: Arc<Shared>) -> NaviApp {
        let icons = fonts(&cc.egui_ctx);
        let (tx, rx) = channel();
        let s = sh.settings.lock().unwrap().clone();
        NaviApp {
            sh,
            tx,
            rx,
            // NAVIMUSIC_TAB=0..4 chi dung khi chup man hinh tren CI
            tab: match std::env::var("NAVIMUSIC_TAB")
                .ok()
                .and_then(|t| t.parse::<u8>().ok())
            {
                Some(1) => Tab::Find,
                Some(2) => Tab::Saver,
                Some(3) => Tab::Set,
                Some(4) => Tab::Log,
                _ => Tab::Music,
            },
            dark: true,
            icons,
            cover: (None, None),
            tex: HashMap::new(),
            pending: HashSet::new(),
            saver_tex: HashMap::new(),
            vol: -1,
            vol_at: Instant::now() - Duration::from_secs(10),
            sec: s.saver_sec.clamp(10, 600),
            find_q: String::new(),
            find_status: String::new(),
            find_list: Vec::new(),
            find_seq: 0,
            tok: s.gh_token,
            upd_msg: String::new(),
            upd_pct: None,
            upd_busy: false,
            first: true,
        }
    }

    fn pal(&self) -> Pal {
        if self.dark { DARK } else { LIGHT }
    }

    fn style(&mut self, ctx: &egui::Context) {
        let theme = self.sh.settings.lock().unwrap().theme.clone();
        self.dark = theme == "dark" || (theme == "system" && install::system_dark());
        let p = self.pal();
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = p.bg;
        v.window_fill = p.card;
        v.extreme_bg_color = p.card2;
        v.override_text_color = Some(p.text);
        v.selection.bg_fill = p.accent;
        v.selection.stroke = Stroke::new(1.0, p.on_text);
        v.slider_trailing_fill = true;
        v.widgets.inactive.bg_fill = p.card2;
        v.widgets.inactive.weak_bg_fill = p.card2;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line);
        v.widgets.hovered.weak_bg_fill = p.line;
        v.widgets.hovered.bg_fill = p.line;
        v.widgets.active.weak_bg_fill = p.line;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        v.hyperlink_color = p.accent;
        ctx.set_visuals(v);
    }

    fn icon(&self, s: &str, fallback: &str, size: f32) -> RichText {
        if self.icons {
            RichText::new(s).font(FontId::new(size, FontFamily::Name("icons".into())))
        } else {
            RichText::new(fallback).size(size + 2.0)
        }
    }

    // ------------------------------------------------------------ phan dung lai
    fn card<R>(p: Pal, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        Frame::new()
            .fill(p.card)
            .corner_radius(CornerRadius::same(20))
            .inner_margin(Margin::same(20))
            .outer_margin(Margin::same(6))
            .show(ui, |ui| {
                // the luon xep doc, ke ca khi nam trong hang ngang
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    add(ui)
                })
                .inner
            })
            .inner
    }

    fn cap(&self, ui: &mut Ui, t: &str) {
        ui.label(RichText::new(t).size(11.0).color(self.pal().sub));
        ui.add_space(4.0);
    }

    fn sub(&self, ui: &mut Ui, t: &str) {
        if !t.is_empty() {
            ui.label(RichText::new(t).size(12.5).color(self.pal().sub));
        }
    }

    fn pill(&self, ui: &mut Ui, t: &str, solid: bool, enabled: bool) -> egui::Response {
        let p = self.pal();
        let (fill, fg) = if solid {
            (p.text, p.on_text)
        } else {
            (Color32::TRANSPARENT, p.text)
        };
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(t).size(13.0).color(fg))
                .fill(fill)
                .stroke(Stroke::new(1.0, if solid { p.text } else { p.line }))
                .corner_radius(18)
                .min_size(vec2(0.0, 34.0)),
        )
    }

    fn round(
        &self,
        ui: &mut Ui,
        icon: &str,
        fb: &str,
        d: f32,
        solid: bool,
        tip: &str,
    ) -> egui::Response {
        let p = self.pal();
        let (fill, fg) = if solid {
            (p.text, p.on_text)
        } else {
            (Color32::TRANSPARENT, p.text)
        };
        ui.add(
            egui::Button::new(self.icon(icon, fb, 13.0).color(fg))
                .fill(fill)
                .stroke(Stroke::new(1.0, if solid { p.text } else { p.line }))
                .corner_radius(d / 2.0)
                .min_size(vec2(d, d)),
        )
        .on_hover_text(tip)
    }

    fn switch(&self, ui: &mut Ui, on: &mut bool, label: &str) -> bool {
        let p = self.pal();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(14.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
                if resp.clicked() {
                    *on = !*on;
                    changed = true;
                }
                let pa = ui.painter();
                pa.rect(
                    rect,
                    12.0,
                    if *on { p.text } else { p.card2 },
                    Stroke::new(1.0, if *on { p.text } else { p.line }),
                    egui::StrokeKind::Inside,
                );
                let cx = if *on {
                    rect.right() - 12.0
                } else {
                    rect.left() + 12.0
                };
                pa.circle_filled(
                    pos2(cx, rect.center().y),
                    8.0,
                    if *on { p.on_text } else { p.sub },
                );
                resp.on_hover_cursor(CursorIcon::PointingHand);
            });
        });
        ui.add_space(8.0);
        changed
    }

    fn texture(&mut self, ctx: &egui::Context, url: &str, w: u32, h: u32) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        if let Some(t) = self.tex.get(url) {
            return t.clone();
        }
        if self.pending.insert(url.to_string()) {
            let (tx, u, c) = (self.tx.clone(), url.to_string(), ctx.clone());
            std::thread::spawn(move || {
                let img = net::image(&u).and_then(|b| to_color_image(&b, w, h));
                let _ = tx.send(Msg::Img(u, img));
                c.request_repaint();
            });
        }
        None
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Found(seq, r) => {
                    if seq == self.find_seq {
                        match r {
                            Ok(l) => {
                                self.find_status = if l.is_empty() {
                                    "KHÔNG CÓ KẾT QUẢ".into()
                                } else {
                                    format!("{} BÀI", l.len())
                                };
                                self.find_list = l.into_iter().take(30).collect();
                            }
                            Err(e) => self.find_status = format!("LỖI: {e}"),
                        }
                    }
                }
                Msg::Img(u, img) => {
                    self.pending.remove(&u);
                    let t = img.map(|i| ctx.load_texture(&u, i, TextureOptions::LINEAR));
                    self.tex.insert(u, t);
                }
                Msg::Upd(m, p) => {
                    self.upd_msg = m;
                    if p.is_some() {
                        self.upd_pct = p;
                    }
                }
                Msg::UpdDone => {
                    self.upd_busy = false;
                    self.upd_pct = None;
                }
            }
        }
    }

    // ------------------------------------------------------------ thanh tieu de + tab
    fn title_bar(&mut self, ui: &mut Ui) {
        let p = self.pal();
        let (status, con) = (self.sh.link.status(), self.sh.link.connected());
        let r = ui.horizontal(|ui| {
            ui.set_height(56.0);
            dots(ui, "NAVIMUSIC", 3.0, p.text, true);
            ui.add_space(10.0);
            let (dr, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(dr.center(), 4.0, p.accent);
            ui.add_space(18.0);
            Frame::new()
                .stroke(Stroke::new(1.0, p.line))
                .corner_radius(14)
                .inner_margin(Margin::symmetric(12, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (dr, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(
                            dr.center(),
                            4.0,
                            if con { p.ok } else { p.accent },
                        );
                        ui.add_space(4.0);
                        ui.label(RichText::new(&status).size(12.5));
                    });
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self
                    .round(ui, ICON_CLOSE, "×", 36.0, false, "Thu xuống khay")
                    .clicked()
                {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
                }
                if self
                    .round(ui, ICON_MIN, "–", 36.0, false, "Thu nhỏ")
                    .clicked()
                {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if self
                    .round(ui, ICON_THEME, "◐", 36.0, false, "Sáng / Tối")
                    .clicked()
                {
                    let d = self.dark;
                    self.sh
                        .save(|s| s.theme = if d { "light".into() } else { "dark".into() });
                }
                // phan trong con lai de keo cua so
                let rest = ui.available_rect_before_wrap();
                let resp = ui.interact(rest, ui.scope_id().with("drag"), Sense::click_and_drag());
                if resp.drag_started() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if resp.double_clicked() {
                    let m = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!m));
                }
            });
        });
        let _ = r;
        ui.add_space(6.0);
        let upd = updater::app_new().is_some()
            || updater::fw_new(&self.sh.desk.lock().unwrap().esp_ver()).is_some();
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            for (t, name) in [
                (Tab::Music, "NHẠC"),
                (Tab::Find, "TÌM NHẠC"),
                (Tab::Saver, "MÀN CHỜ"),
                (Tab::Set, "CÀI ĐẶT"),
                (Tab::Log, "NHẬT KÝ"),
            ] {
                let on = self.tab == t;
                let resp = ui.add(
                    egui::Button::new(RichText::new(name).size(12.0).color(if on {
                        p.on_text
                    } else {
                        p.text
                    }))
                    .fill(if on { p.text } else { Color32::TRANSPARENT })
                    .stroke(Stroke::new(1.0, if on { p.text } else { p.line }))
                    .corner_radius(16)
                    .min_size(vec2(0.0, 32.0)),
                );
                if resp.clicked() {
                    self.tab = t;
                }
                if t == Tab::Set && upd {
                    ui.painter().circle_filled(
                        resp.rect.right_top() + vec2(-4.0, 4.0),
                        4.0,
                        p.accent,
                    );
                }
                ui.add_space(2.0);
            }
        });
        ui.add_space(10.0);
    }

    // ------------------------------------------------------------ NHAC
    fn page_music(&mut self, ui: &mut Ui) {
        let p = self.pal();
        let ctx = ui.ctx().clone();
        let (v, cover) = {
            let d = self.sh.desk.lock().unwrap();
            let v = d.view();
            let key = v.now.key();
            let c = if self.cover.0.as_deref() != Some(key.as_str()) {
                Some(d.cover(&key))
            } else {
                None
            };
            (v, c)
        };
        let n = &v.now;
        if let Some(th) = cover
            && (th.is_some() || n.title.is_empty())
        {
            let key = n.key();
            self.cover = (
                Some(key.clone()),
                th.and_then(|b| to_color_image(&b, 460, 460))
                    .map(|i| ctx.load_texture(format!("cover:{key}"), i, TextureOptions::LINEAR)),
            );
        }
        if self.vol_at.elapsed() > Duration::from_millis(1500) && v.vol >= 0 {
            self.vol = v.vol;
        }
        let right_w = 320.0;
        ui.horizontal_top(|ui| {
            let left_w = (ui.available_width() - right_w - 4.0).max(300.0);
            ui.allocate_ui(vec2(left_w, ui.available_height()), |ui| {
                Self::card(self.pal(), ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(210.0, 210.0), Sense::hover());
                        ui.painter().rect_filled(rect, 16.0, p.card2);
                        match &self.cover.1 {
                            Some(t) => {
                                egui::Image::new(t).corner_radius(16).paint_at(ui, rect);
                            }
                            None => {
                                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(
                                    egui::Rect::from_center_size(rect.center(), vec2(30.0, 42.0)),
                                ));
                                dots(&mut c, "+", 4.0, p.sub, false);
                            }
                        }
                        ui.add_space(24.0);
                        ui.vertical(|ui| {
                            self.cap(ui, "ĐANG PHÁT");
                            let title = if n.title.is_empty() {
                                "Chưa có bài đang phát"
                            } else {
                                n.title.as_str()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title)
                                        .size(24.0)
                                        .family(FontFamily::Name("semi".into())),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(RichText::new(&n.artist).size(14.0).color(p.sub))
                                    .truncate(),
                            );
                            let app = n
                                .app
                                .rsplit('!')
                                .next()
                                .unwrap_or("")
                                .replace(".exe", "")
                                .to_uppercase();
                            if !app.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new(app).size(11.0).color(p.sub));
                            }
                            if !n.next_title.is_empty() {
                                let nx = format!(
                                    "Tiếp: {}{}",
                                    n.next_title,
                                    if n.next_artist.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", n.next_artist)
                                    }
                                );
                                ui.add(
                                    egui::Label::new(RichText::new(nx).size(12.5).color(p.sub))
                                        .truncate(),
                                );
                            }
                            ui.add_space(18.0);
                            let pos = n.pos_now(sys::mono_ms());
                            let frac = if n.dur_ms > 0 {
                                (pos as f32 / n.dur_ms as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let (br, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 4.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(br, 2.0, p.line);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(br.min, vec2(br.width() * frac, 4.0)),
                                2.0,
                                p.accent,
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(mmss(pos.min(if n.dur_ms > 0 {
                                        n.dur_ms
                                    } else {
                                        pos
                                    })))
                                    .size(11.0)
                                    .color(p.sub),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(mmss(n.dur_ms)).size(11.0).color(p.sub));
                                });
                            });
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if self
                                    .round(ui, ICON_PREV, "⏮", 40.0, false, "Bài trước")
                                    .clicked()
                                {
                                    self.sh.desk.lock().unwrap().prev();
                                }
                                ui.add_space(6.0);
                                let (ic, fb) = if n.playing {
                                    (ICON_PAUSE, "⏸")
                                } else {
                                    (ICON_PLAY, "▶")
                                };
                                if self.round(ui, ic, fb, 46.0, true, "Phát / Dừng").clicked() {
                                    self.sh.desk.lock().unwrap().play_pause();
                                }
                                ui.add_space(6.0);
                                if self
                                    .round(ui, ICON_NEXT, "⏭", 40.0, false, "Bài sau")
                                    .clicked()
                                {
                                    self.sh.desk.lock().unwrap().next();
                                }
                            });
                            ui.add_space(22.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    vec2(80.0, 18.0),
                                    egui::Label::new(
                                        RichText::new("ÂM LƯỢNG").size(11.0).color(p.sub),
                                    ),
                                );
                                let w = ui.available_width() - 44.0;
                                ui.spacing_mut().slider_width = w.max(60.0);
                                let mut vv = self.vol.max(0);
                                let r =
                                    ui.add(egui::Slider::new(&mut vv, 0..=100).show_value(false));
                                if r.changed() {
                                    self.vol_at = Instant::now();
                                    let nv = sys::vol_set(vv);
                                    if nv >= 0 {
                                        self.vol = nv;
                                        self.sh.desk.lock().unwrap().vol = nv;
                                    }
                                }
                                if (r.drag_stopped() || (r.clicked() && !r.dragged()))
                                    && self.sh.link.connected()
                                    && self.vol >= 0
                                {
                                    self.sh.link.cfg(&format!("V{}", self.vol));
                                }
                                ui.label(
                                    RichText::new(if self.vol >= 0 {
                                        format!("{}%", self.vol)
                                    } else {
                                        String::new()
                                    })
                                    .size(11.0)
                                    .color(p.sub),
                                );
                            });
                            if let Some(l) = &v.lyr_lines {
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new(format!("LỜI · {} DÒNG", l.len()))
                                        .size(11.0)
                                        .color(p.sub),
                                );
                            }
                        });
                    });
                });
            });
            ui.allocate_ui(vec2(right_w, ui.available_height()), |ui| {
                ui.vertical(|ui| {
                    let now = chrono::Local::now();
                    Self::card(self.pal(), ui, |ui| {
                        self.cap(ui, "GIỜ");
                        dots(ui, &now.format("%H:%M").to_string(), 5.5, p.text, true);
                        ui.add_space(10.0);
                        self.sub(ui, &vi_date(now));
                    });
                    Self::card(self.pal(), ui, |ui| {
                        self.cap(ui, "MÁY TÍNH");
                        ui.columns(3, |c| {
                            let cell = |ui: &mut Ui, val: String, cap: &str| {
                                dots(ui, &val, 3.0, p.text, true);
                                ui.add_space(6.0);
                                ui.label(RichText::new(cap).size(11.0).color(p.sub));
                            };
                            cell(
                                &mut c[0],
                                if v.cpu >= 0 {
                                    v.cpu.to_string()
                                } else {
                                    "--".into()
                                },
                                "CPU %",
                            );
                            cell(
                                &mut c[1],
                                if v.ram >= 0 {
                                    v.ram.to_string()
                                } else {
                                    "--".into()
                                },
                                "RAM %",
                            );
                            let bc = if v.bat < 0 {
                                "NGUỒN"
                            } else if v.chg {
                                "PIN % +"
                            } else {
                                "PIN %"
                            };
                            cell(
                                &mut c[2],
                                if v.bat >= 0 {
                                    v.bat.to_string()
                                } else {
                                    "AC".into()
                                },
                                bc,
                            );
                        });
                    });
                    Self::card(self.pal(), ui, |ui| {
                        self.cap(ui, "ESP32");
                        let con = self.sh.link.connected();
                        let t = if !con {
                            "Chưa kết nối".to_string()
                        } else if !v.esp_fw.is_empty() {
                            format!("Desktop mode · v{}", v.esp_fw)
                        } else if !v.esp_ver.is_empty() {
                            "Desktop mode · v8.36 (bản cũ)".into()
                        } else {
                            "Desktop mode · firmware cũ".into()
                        };
                        ui.label(RichText::new(t).size(14.0));
                    });
                });
            });
        });
    }

    // ------------------------------------------------------------ TIM NHAC
    /// `found`: dong ket qua tim; con lai la dong TIEP THEO (`own` = hang cho cua trinh phat rieng).
    fn song_row(&mut self, ui: &mut Ui, song: &Song, found: bool, own: bool) {
        let p = self.pal();
        let ctx = ui.ctx().clone();
        let tex = self.texture(&ctx, &song.thumb, 80, 80);
        let resp = ui
            .horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().rect_filled(r, 8.0, p.card2);
                if let Some(t) = tex {
                    egui::Image::new(&t).corner_radius(8).paint_at(ui, r);
                }
                ui.add_space(10.0);
                let bw = if found { 80.0 } else { 0.0 };
                ui.allocate_ui(vec2((ui.available_width() - bw).max(40.0), 40.0), |ui| {
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(RichText::new(&song.title).size(14.0)).truncate());
                        let mut sub = song.artist.clone();
                        if !song.album.is_empty() {
                            sub += &format!(" · {}", song.album);
                        }
                        if song.duration_sec > 0 {
                            sub += &format!(" · {}", mmss(song.duration_sec * 1000));
                        }
                        ui.add(
                            egui::Label::new(RichText::new(sub).size(12.5).color(p.sub)).truncate(),
                        );
                    });
                });
                if found {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self
                            .round(ui, ICON_ADD, "+", 32.0, false, "Phát sau bài này")
                            .clicked()
                        {
                            if self.sh.use_builtin() {
                                self.sh.builtin.add_next(song.clone());
                                self.find_status =
                                    format!("ĐÃ THÊM: {}", song.title.to_uppercase());
                            } else if !self.sh.ytm.connected() {
                                self.find_status = "CHƯA NỐI YTM-RS".into();
                            } else if !self.sh.ytm.has_queue() {
                                self.find_status =
                                    "YTM-RS BẢN CŨ CHƯA NHẬN THÊM BÀI: LÊN BẢN NIGHTLY".into();
                            } else {
                                self.sh.ytm.send(ytm::enqueue(&song.id, true));
                                self.find_status =
                                    format!("ĐÃ THÊM: {}", song.title.to_uppercase());
                            }
                        }
                        if self
                            .round(ui, ICON_PLAY, "▶", 32.0, false, "Phát ngay")
                            .clicked()
                        {
                            self.find_status = format!("ĐANG MỞ: {}", song.title.to_uppercase());
                            if self.sh.use_builtin() {
                                self.sh.builtin.play_now(song.clone());
                            } else {
                                self.sh.ytm.play_now(&song.id);
                            }
                        }
                    });
                }
            })
            .response;
        if !found {
            let r = ui
                .interact(
                    resp.rect,
                    ui.scope_id().with(("next", song.index, &song.id)),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Phát bài này");
            if r.clicked() {
                if own {
                    self.sh.builtin.jump(song.index as usize);
                } else {
                    self.sh.ytm.send(ytm::jump(song.index, &song.id));
                }
            }
        }
        ui.add_space(8.0);
    }

    fn page_find(&mut self, ui: &mut Ui) {
        let right_w = 320.0;
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            let left_w = (ui.available_width() - right_w - 4.0).max(300.0);
            ui.allocate_ui(vec2(left_w, h), |ui| {
                Self::card(self.pal(), ui, |ui| {
                    ui.set_min_height(h - 52.0);
                    ui.horizontal(|ui| {
                        let te = ui.add(egui::TextEdit::singleline(&mut self.find_q).desired_width(ui.available_width() - 70.0).margin(Margin::symmetric(12, 9)));
                        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if self.pill(ui, "Tìm", true, true).clicked() || enter {
                            let q = self.find_q.trim().to_string();
                            if !q.is_empty() {
                                self.find_seq += 1;
                                self.find_status = "ĐANG TÌM…".into();
                                let (tx, seq, c) = (self.tx.clone(), self.find_seq, ui.ctx().clone());
                                std::thread::spawn(move || {
                                    let _ = tx.send(Msg::Found(seq, net::search(&q)));
                                    c.request_repaint();
                                });
                            }
                        }
                    });
                    ui.add_space(8.0);
                    let st = self.find_status.clone();
                    self.cap(ui, &st);
                    let list = self.find_list.clone();
                    egui::ScrollArea::vertical().id_salt("find").auto_shrink([false, false]).show(ui, |ui| {
                        for s in &list {
                            self.song_row(ui, s, true, false);
                        }
                    });
                });
            });
            ui.allocate_ui(vec2(right_w, h), |ui| {
                Self::card(self.pal(), ui, |ui| {
                    ui.set_min_height(h - 52.0);
                    let own = self.sh.use_builtin();
                    if own {
                        self.cap(ui, "NAVIMUSIC · TIẾP THEO");
                        self.sub(ui, &self.sh.builtin.status());
                        ui.add_space(8.0);
                        let up: Vec<Song> = self.sh.builtin.up_next(15).into_iter().map(|(i, mut s)| { s.index = i as i64; s }).collect();
                        egui::ScrollArea::vertical().id_salt("next").auto_shrink([false, false]).show(ui, |ui| {
                            for s in &up {
                                self.song_row(ui, s, false, true);
                            }
                        });
                        return;
                    }
                    self.cap(ui, "YTM-RS · TIẾP THEO");
                    self.sub(ui, &self.sh.ytm.status());
                    ui.add_space(8.0);
                    if !self.sh.ytm.connected() && self.pill(ui, "Mở ytm-rs", false, true).clicked() && !ytmrs::open(None) {
                        rfd::MessageDialog::new()
                            .set_title("ytm-rs")
                            .set_description("Chưa tìm thấy ytm-rs trên máy. Cài từ github.com/grapedjuice/ytm-rs/releases.")
                            .set_level(rfd::MessageLevel::Info)
                            .show();
                    }
                    let up: Vec<Song> = self.sh.ytm.snap().map(|s| s.up_next.into_iter().take(15).collect()).unwrap_or_default();
                    egui::ScrollArea::vertical().id_salt("next").auto_shrink([false, false]).show(ui, |ui| {
                        for s in &up {
                            self.song_row(ui, s, false, false);
                        }
                    });
                });
            });
        });
    }

    // ------------------------------------------------------------ MAN CHO
    fn page_saver(&mut self, ui: &mut Ui) {
        let p = self.pal();
        let s = self.sh.settings.lock().unwrap().clone();
        let status = self.sh.desk.lock().unwrap().view().saver_status;
        egui::ScrollArea::vertical()
            .id_salt("saver")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Self::card(self.pal(), ui, |ui| {
                    self.cap(ui, "MÀN CHỜ");
                    let mut mode = s.saver_mode;
                    for (m, t) in [(0, "Đồng hồ"), (1, "Ảnh nền Windows"), (2, "Ảnh tự chọn")]
                    {
                        if ui
                            .radio_value(&mut mode, m, RichText::new(t).size(14.0))
                            .changed()
                        {
                            self.sh.save(|x| x.saver_mode = mode);
                            self.sh.desk.lock().unwrap().saver_changed();
                        }
                        ui.add_space(4.0);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            vec2(110.0, 20.0),
                            egui::Label::new(RichText::new("Đổi ảnh sau").size(14.0)),
                        );
                        ui.spacing_mut().slider_width = (ui.available_width() - 70.0).max(80.0);
                        let r = ui.add(
                            egui::Slider::new(&mut self.sec, 10..=600)
                                .step_by(10.0)
                                .show_value(false),
                        );
                        if r.drag_stopped() || (r.changed() && !r.dragged()) {
                            let sec = self.sec;
                            self.sh.save(|x| x.saver_sec = sec);
                            if self.sh.link.connected() {
                                self.sh.link.cfg(&format!("AS{sec}"));
                            }
                        }
                        ui.label(
                            RichText::new(format!("{} giây", self.sec))
                                .size(11.0)
                                .color(p.sub),
                        );
                    });
                    ui.add_space(8.0);
                    self.sub(ui, &status);
                    ui.add_space(12.0);
                    if self.pill(ui, "Gửi lại lên ESP32", false, true).clicked() {
                        self.sh.desk.lock().unwrap().saver_changed();
                    }
                });
                ui.scope(|ui| {
                    if s.saver_mode != 2 {
                        ui.multiply_opacity(0.5);
                    }
                    Self::card(self.pal(), ui, |ui| {
                        self.cap(ui, "ẢNH TỰ CHỌN");
                        ui.horizontal(|ui| {
                            if self.pill(ui, "Thêm ảnh", true, true).clicked()
                                && let Some(files) = rfd::FileDialog::new()
                                    .add_filter(
                                        "Ảnh",
                                        &["jpg", "jpeg", "png", "bmp", "gif", "webp"],
                                    )
                                    .pick_files()
                            {
                                let mode = s.saver_mode;
                                self.sh.save(|x| {
                                    for f in files {
                                        let f = f.to_string_lossy().into_owned();
                                        if !x.saver_images.contains(&f) && x.saver_images.len() < 20
                                        {
                                            x.saver_images.push(f);
                                        }
                                    }
                                    x.saver_mode = 2;
                                });
                                let _ = mode;
                                self.sh.desk.lock().unwrap().saver_changed();
                            }
                            if self.pill(ui, "Xóa hết", false, true).clicked() {
                                self.sh.save(|x| x.saver_images.clear());
                                self.sh.desk.lock().unwrap().saver_changed();
                            }
                        });
                        ui.add_space(8.0);
                        let ctx = ui.ctx().clone();
                        ui.horizontal_wrapped(|ui| {
                            for f in s.saver_images.clone() {
                                let tex = self
                                    .saver_tex
                                    .entry(f.clone())
                                    .or_insert_with(|| {
                                        std::fs::read(&f)
                                            .ok()
                                            .and_then(|b| to_color_image(&b, 300, 200))
                                            .map(|i| {
                                                ctx.load_texture(
                                                    format!("saver:{f}"),
                                                    i,
                                                    TextureOptions::LINEAR,
                                                )
                                            })
                                    })
                                    .clone();
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(150.0, 100.0), Sense::hover());
                                ui.painter().rect_filled(r, 12.0, p.card2);
                                if let Some(t) = tex {
                                    egui::Image::new(&t).corner_radius(12).paint_at(ui, r);
                                }
                                let xr = egui::Rect::from_min_size(
                                    pos2(r.right() - 32.0, r.top() + 6.0),
                                    vec2(26.0, 26.0),
                                );
                                let x = ui
                                    .interact(xr, ui.scope_id().with(("del", &f)), Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                ui.painter().circle_filled(xr.center(), 13.0, p.card);
                                ui.painter().text(
                                    xr.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if self.icons { ICON_CLOSE } else { "×" },
                                    FontId::new(10.0, FontFamily::Name("icons".into())),
                                    p.text,
                                );
                                if x.clicked() {
                                    self.sh.save(|s| s.saver_images.retain(|y| y != &f));
                                    self.sh.desk.lock().unwrap().saver_changed();
                                }
                                ui.add_space(10.0);
                            }
                        });
                    });
                });
            });
    }

    // ------------------------------------------------------------ CAI DAT
    fn page_set(&mut self, ui: &mut Ui) {
        let p = self.pal();
        let mut s = self.sh.settings.lock().unwrap().clone();
        let (esp_ver, ota_status, ota_busy) = {
            let d = self.sh.desk.lock().unwrap();
            let v = d.view();
            (v.esp_ver, v.ota_status, v.ota_busy)
        };
        let con = self.sh.link.connected();
        let st = updater::STATE.lock().unwrap().clone();
        egui::ScrollArea::vertical()
            .id_salt("set")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |c| {
                    Self::card(self.pal(), &mut c[0], |ui| {
                        self.cap(ui, "GIAO DIỆN");
                        let mut th = s.theme.clone();
                        for (k, t) in [
                            ("light", "Sáng"),
                            ("dark", "Tối"),
                            ("system", "Theo Windows"),
                        ] {
                            if ui
                                .radio_value(&mut th, k.to_string(), RichText::new(t).size(14.0))
                                .changed()
                            {
                                self.sh.save(|x| x.theme = th.clone());
                            }
                            ui.add_space(4.0);
                        }
                    });
                    Self::card(self.pal(), &mut c[0], |ui| {
                        self.cap(ui, "CHUNG");
                        if self.switch(ui, &mut s.auto_start, "Khởi động cùng Windows") {
                            let on = s.auto_start;
                            self.sh.save(|x| x.auto_start = on);
                            install::autostart(on);
                        }
                        if self.switch(ui, &mut s.lyrics, "Lời bài hát trên ESP32") {
                            let on = s.lyrics;
                            self.sh.save(|x| x.lyrics = on);
                        }
                    });
                    Self::card(self.pal(), &mut c[0], |ui| {
                        self.cap(ui, "NGUỒN NHẠC (TAB TÌM NHẠC)");
                        let mut pl = s.player.clone();
                        for (k, t) in [
                            (
                                "auto",
                                "Tự động: ytm-rs nếu đang mở, không thì trình phát NaviMusic",
                            ),
                            ("builtin", "Trình phát NaviMusic (trong app)"),
                            ("ytm-rs", "ytm-rs"),
                        ] {
                            if ui
                                .radio_value(&mut pl, k.to_string(), RichText::new(t).size(14.0))
                                .changed()
                            {
                                self.sh.save(|x| x.player = pl.clone());
                            }
                            ui.add_space(4.0);
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Âm lượng trình phát").size(14.0));
                            ui.spacing_mut().slider_width = (ui.available_width() - 50.0).max(60.0);
                            let mut v = s.player_vol;
                            let r = ui.add(egui::Slider::new(&mut v, 0..=100).show_value(false));
                            if r.changed() {
                                self.sh.builtin.set_volume(v);
                            }
                            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                                self.sh.save(|x| x.player_vol = v);
                            } else if r.changed() {
                                self.sh.settings.lock().unwrap().player_vol = v;
                            }
                            ui.label(
                                RichText::new(format!("{v}%"))
                                    .size(11.0)
                                    .color(self.pal().sub),
                            );
                        });
                    });
                    Self::card(self.pal(), &mut c[1], |ui| {
                        self.cap(ui, "CẬP NHẬT");
                        let app_tag = st
                            .app
                            .as_ref()
                            .map(|a| format!("  ·  mới nhất {}", a.tag))
                            .unwrap_or_default();
                        let fw_tag = st
                            .fw
                            .as_ref()
                            .map(|a| format!("  ·  mới nhất {}", a.tag))
                            .unwrap_or_default();
                        let ev = if !esp_ver.is_empty() {
                            esp_ver.clone()
                        } else if con {
                            "chưa rõ".into()
                        } else {
                            "chưa kết nối".into()
                        };
                        ui.label(
                            RichText::new(format!(
                                "App: {}{app_tag}\nESP32: {ev}{fw_tag}",
                                updater::CURRENT
                            ))
                            .size(14.0),
                        );
                        let app_new = updater::app_new();
                        let fw_new = updater::fw_new(&esp_ver);
                        let u = if !st.last_error.is_empty() {
                            format!("Lỗi: {}", st.last_error)
                        } else if st.checked_at.is_empty() {
                            "Chưa kiểm tra".into()
                        } else {
                            format!(
                                "Kiểm tra lúc {}{}{}",
                                st.checked_at,
                                if app_new.is_some() {
                                    " · có bản app mới"
                                } else {
                                    ""
                                },
                                if fw_new.is_some() {
                                    " · có firmware mới"
                                } else {
                                    ""
                                }
                            )
                        };
                        self.sub(ui, &u);
                        ui.add_space(12.0);
                        self.sub(ui, "Token GitHub");
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.tok)
                                    .password(true)
                                    .desired_width(f32::INFINITY)
                                    .margin(Margin::symmetric(12, 9)),
                            )
                            .changed()
                        {
                            let t = self.tok.trim().to_string();
                            self.sh.save(|x| x.gh_token = t);
                        }
                        ui.add_space(10.0);
                        if self.switch(ui, &mut s.upd_check, "Tự kiểm tra bản mới") {
                            let on = s.upd_check;
                            self.sh.save(|x| x.upd_check = on);
                        }
                        if self.switch(ui, &mut s.upd_notify, "Thông báo khi có bản mới") {
                            let on = s.upd_notify;
                            self.sh.save(|x| x.upd_notify = on);
                        }
                        if self.switch(ui, &mut s.upd_auto, "Tự cập nhật app") {
                            let on = s.upd_auto;
                            self.sh.save(|x| x.upd_auto = on);
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if self.pill(ui, "Kiểm tra ngay", false, true).clicked() {
                                self.upd_msg = "Đang kiểm tra…".into();
                                let (tx, tok, c, d) = (
                                    self.tx.clone(),
                                    self.sh.settings.lock().unwrap().gh_token.clone(),
                                    ui.ctx().clone(),
                                    self.sh.desk.clone(),
                                );
                                std::thread::spawn(move || {
                                    let ok = updater::check(&tok);
                                    let ev = d.lock().unwrap().esp_ver();
                                    let m = if !ok {
                                        format!(
                                            "Lỗi: {}",
                                            updater::STATE.lock().unwrap().last_error
                                        )
                                    } else if updater::app_new().is_some()
                                        || updater::fw_new(&ev).is_some()
                                    {
                                        "Có bản mới".into()
                                    } else {
                                        "Đang dùng bản mới nhất".into()
                                    };
                                    let _ = tx.send(Msg::Upd(m, None));
                                    c.request_repaint();
                                });
                            }
                            if self
                                .pill(
                                    ui,
                                    "Cập nhật app",
                                    true,
                                    app_new.is_some() && !self.upd_busy,
                                )
                                .clicked()
                                && let Some(rel) = app_new.clone()
                            {
                                self.upd_busy = true;
                                self.upd_pct = Some(0.0);
                                let (tx, tok, c) = (
                                    self.tx.clone(),
                                    self.sh.settings.lock().unwrap().gh_token.clone(),
                                    ui.ctx().clone(),
                                );
                                std::thread::spawn(move || {
                                    let tx2 = tx.clone();
                                    let c2 = c.clone();
                                    let done = updater::install_update(&tok, &rel, move |m, p| {
                                        let _ = tx2.send(Msg::Upd(m, p));
                                        c2.request_repaint();
                                    });
                                    if done {
                                        crate::quit();
                                    }
                                    let _ = tx.send(Msg::UpdDone);
                                    c.request_repaint();
                                });
                            }
                            let fw = st.fw.clone().filter(|f| !f.url.is_empty());
                            if self
                                .pill(
                                    ui,
                                    "Cập nhật ESP32",
                                    false,
                                    fw.is_some() && con && !self.upd_busy && !ota_busy,
                                )
                                .clicked()
                                && let Some(f) = fw
                            {
                                self.update_fw(ui.ctx(), f);
                            }
                            if self.pill(ui, "Nạp file .bin", false, true).clicked() {
                                self.fw_file();
                            }
                        });
                        let msg = if ota_busy || (!ota_status.is_empty() && !self.upd_busy) {
                            ota_status.clone()
                        } else {
                            self.upd_msg.clone()
                        };
                        let bar = if ota_busy {
                            Some(pct_of(&ota_status))
                        } else if self.upd_busy {
                            self.upd_pct
                        } else {
                            None
                        };
                        if let Some(f) = bar {
                            ui.add_space(8.0);
                            let (br, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 4.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(br, 2.0, p.line);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    br.min,
                                    vec2(br.width() * (f / 100.0).clamp(0.0, 1.0), 4.0),
                                ),
                                2.0,
                                p.accent,
                            );
                            ui.add_space(6.0);
                        }
                        self.sub(ui, &msg);
                    });
                });
            });
    }

    fn update_fw(&mut self, ctx: &egui::Context, f: updater::Rel) {
        if !self.sh.link.connected() {
            self.upd_msg = "ESP32 chưa kết nối".into();
            return;
        }
        let ok = rfd::MessageDialog::new()
            .set_title("Cập nhật ESP32")
            .set_description(format!(
                "Gửi firmware {} sang ESP32 qua Bluetooth?\nGiữ ESP32 gần máy và không tắt nguồn trong lúc gửi (khoảng 1-3 phút).",
                f.tag
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .set_level(rfd::MessageLevel::Info)
            .show();
        if ok != rfd::MessageDialogResult::Ok {
            return;
        }
        self.upd_busy = true;
        self.upd_pct = Some(0.0);
        let (tx, tok, c, d) = (
            self.tx.clone(),
            self.sh.settings.lock().unwrap().gh_token.clone(),
            ctx.clone(),
            self.sh.desk.clone(),
        );
        std::thread::spawn(move || {
            let tag = f.tag.clone();
            let (tx2, c2) = (tx.clone(), c.clone());
            match updater::download(&tok, &f.url, move |p| {
                let _ = tx2.send(Msg::Upd(
                    format!("Đang tải firmware {tag}: {p}%"),
                    Some(p as f32),
                ));
                c2.request_repaint();
            }) {
                Ok(bin) => d.lock().unwrap().start_fw_ota(bin),
                Err(e) => {
                    let _ = tx.send(Msg::Upd(format!("Lỗi tải firmware: {e}"), None));
                }
            }
            let _ = tx.send(Msg::UpdDone);
            c.request_repaint();
        });
    }

    fn fw_file(&mut self) {
        if !self.sh.link.connected() {
            self.upd_msg = "ESP32 chưa kết nối".into();
            return;
        }
        if !self.sh.link.has(proto::OTA) {
            self.upd_msg =
                "Firmware trên ESP32 chưa hỗ trợ cập nhật qua Bluetooth: nạp bằng dây 1 lần".into();
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Firmware ESP32", &["bin"])
            .pick_file()
        else {
            return;
        };
        let bin = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.upd_msg = format!("Không đọc được file: {e}");
                return;
            }
        };
        if !updater::fw_valid(&bin) {
            self.upd_msg = "File không phải firmware ESP32 (dùng firmware_ota.bin)".into();
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ok = rfd::MessageDialog::new()
            .set_title("Cập nhật ESP32")
            .set_description(format!(
                "Gửi {name} ({} KB) sang ESP32 qua Bluetooth?",
                bin.len() / 1024
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .set_level(rfd::MessageLevel::Info)
            .show();
        if ok == rfd::MessageDialogResult::Ok {
            self.sh.desk.lock().unwrap().start_fw_ota(bin);
        }
    }

    // ------------------------------------------------------------ NHAT KY
    fn page_log(&mut self, ui: &mut Ui) {
        let lines = log::snapshot();
        Self::card(self.pal(), ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("log")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(lines.join("\n")).font(FontId::monospace(12.0)),
                        )
                        .wrap(),
                    );
                });
        });
    }
}

impl eframe::App for NaviApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.sh.show.swap(false, Ordering::SeqCst) {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // nut dong / Alt+F4: thu xuong khay (Thoat that o menu khay)
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        self.poll(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.first {
            self.first = false;
            log::add("APP", "Giao diện sẵn sàng");
        }
        self.style(&ctx);
        let p = self.pal();
        Frame::new()
            .fill(p.bg)
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 10,
                bottom: 18,
            })
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.title_bar(ui);
                match self.tab {
                    Tab::Music => self.page_music(ui),
                    Tab::Find => self.page_find(ui),
                    Tab::Saver => self.page_saver(ui),
                    Tab::Set => self.page_set(ui),
                    Tab::Log => self.page_log(ui),
                }
            });
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        let c = self.pal().bg;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }
}
