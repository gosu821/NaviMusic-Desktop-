//! Up next and lyrics panel, now playing, ESP32 and screensaver, settings, log.

use super::widgets::{self, RowOpts};
use super::{Action, App, Route, View, theme};
use crate::core::lrc;
use crate::desk::{Act, Desk};
use crate::updater;
use egui::{RichText, Ui};
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Queue,
    Lyrics,
}

#[derive(Default)]
pub struct UiState {
    pub upd_msg: Arc<parking_lot::Mutex<String>>,
    pub upd_busy: Arc<std::sync::atomic::AtomicBool>,
    pub tools_msg: Arc<parking_lot::Mutex<String>>,
    last_lyr_line: i32,
    log_count: usize,
    token_shown: bool,
    /// "?" explanation kept open in settings
    pub help: Option<&'static str>,
    browser: String,
}

pub fn right(app: &mut App, ui: &mut Ui, tab: Tab, acts: &mut Vec<Action>) {
    let v = app.view();
    ui.horizontal(|ui| {
        if ui.selectable_label(tab == Tab::Queue, RichText::new("TIẾP THEO").font(theme::semi(13.0))).clicked() {
            app.right = Some(Tab::Queue);
        }
        if ui.selectable_label(tab == Tab::Lyrics, RichText::new("LỜI BÀI HÁT").font(theme::semi(13.0))).clicked() {
            app.right = Some(Tab::Lyrics);
        }
    });
    ui.add_space(6.0);
    match tab {
        Tab::Queue => queue(app, &v, ui, acts),
        Tab::Lyrics => lyrics(app, &v, ui, 15.0),
    }
}

fn queue(app: &App, v: &View, ui: &mut Ui, acts: &mut Vec<Action>) {
    let p = v.pal;
    let q = app.music.q.lock().clone();
    if q.is_empty() {
        ui.add_space(20.0);
        ui.label(RichText::new("Hàng chờ trống. Chọn một bài để phát, các bài tương tự sẽ tự thêm vào đây.").color(p.sub));
        return;
    }
    ui.horizontal(|ui| {
        let mut auto = app.music.autoplay.load(Ordering::Relaxed);
        if ui.checkbox(&mut auto, "Tự phát bài tương tự").changed() {
            app.music.autoplay.store(auto, Ordering::Relaxed);
            let mut s = app.settings.lock();
            s.autoplay = auto;
            s.save();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Xóa bài sau").on_hover_text("Bỏ các bài phía sau bài đang phát").clicked() {
                app.music.clear_upcoming();
            }
        });
    });
    ui.add_space(4.0);
    let cur = q.cur.unwrap_or(0);
    egui::ScrollArea::vertical().id_salt("queue").auto_shrink([false, false]).show(ui, |ui| {
        let mut auto_label = false;
        for (i, e) in q.items.iter().enumerate() {
            if i < cur.saturating_sub(3) {
                continue; // keep a little history visible
            }
            if e.song.auto && !auto_label && i > cur {
                auto_label = true;
                ui.add_space(6.0);
                ui.label(RichText::new("TỰ PHÁT TIẾP").size(11.0).color(p.sub));
            }
            let r = widgets::song_row(ui, v, &e.song, &e.song.artist_text(), RowOpts { index: None, current: i == cur, show_thumb: true }, acts);
            if i == cur && app.ui_state.last_lyr_line == -99 {
                r.scroll_to_me(Some(egui::Align::Center));
            }
            if r.clicked() {
                acts.push(Action::Jump(i));
            }
            r.context_menu(|ui| {
                if i > 0 && ui.button("Lên trên").clicked() {
                    acts.push(Action::Move(i, i - 1));
                    ui.close();
                }
                if i + 1 < q.items.len() && ui.button("Xuống dưới").clicked() {
                    acts.push(Action::Move(i, i + 1));
                    ui.close();
                }
                if i != cur && ui.button("Phát tiếp theo").clicked() {
                    acts.push(Action::Move(i, if i > cur { cur + 1 } else { cur }));
                    ui.close();
                }
                if ui.button("Bỏ khỏi hàng chờ").clicked() {
                    acts.push(Action::Remove(i));
                    ui.close();
                }
            });
        }
    });
}

/// Lyrics of the playing song: timed (highlighted line, click to jump) or plain text.
fn lyrics(app: &mut App, v: &View, ui: &mut Ui, size: f32) {
    let p = v.pal;
    let l = app.music.lyrics.lock().clone();
    let n = app.music.now();
    if n.song.is_none() {
        ui.label(RichText::new("Chưa phát bài nào").color(p.sub));
        return;
    }
    if l.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new("Đang tìm lời…").color(p.sub));
        });
        return;
    }
    egui::ScrollArea::vertical().id_salt(("lyrics", size as i32)).auto_shrink([false, false]).show(ui, |ui| {
        if let Some(lines) = &l.synced {
            let idx = lrc::index_at(lines, n.pos_ms as i64 + 300);
            for (i, line) in lines.iter().enumerate() {
                let on = i as i32 == idx;
                let col = if on { p.text } else if (i as i32) < idx { p.sub.gamma_multiply(0.8) } else { p.sub };
                let t = RichText::new(&line.text).font(if on { theme::semi(size * 1.25) } else { theme::semi(size) }).color(col);
                let r = ui.add(egui::Label::new(t).wrap().sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                if r.clicked() {
                    app.music.seek(line.t.max(0) as u64);
                }
                if on && idx != app.ui_state.last_lyr_line {
                    r.scroll_to_me(Some(egui::Align::Center));
                }
                ui.add_space(size * 0.45);
            }
            app.ui_state.last_lyr_line = idx;
        } else if let Some(t) = &l.plain {
            ui.label(RichText::new(t).size(size).color(p.text));
        } else {
            ui.label(RichText::new("Không tìm thấy lời cho bài này").color(p.sub));
        }
        if !l.source.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new(&l.source).size(11.5).color(p.sub));
        }
    });
}

pub fn now_playing(app: &mut App, ui: &mut Ui, acts: &mut Vec<Action>) {
    let v = app.view();
    let p = v.pal;
    let n = app.music.now();
    let Some(song) = n.song.clone() else {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            widgets::dots(ui, "NAVIMUSIC", 4.0, p.text, true);
            ui.add_space(10.0);
            ui.label(RichText::new("Chưa phát bài nào. Tìm một bài ở ô tìm kiếm bên trái.").color(p.sub));
        });
        return;
    };
    let w = ui.available_width();
    let h = ui.available_height();
    let cover = (w * 0.42).min(h - 140.0).clamp(200.0, 560.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(cover);
            ui.add_space(10.0);
            widgets::thumb(ui, &v, &crate::img::big_thumb(&song.thumb, 1080), egui::vec2(cover, cover), 14);
            ui.add_space(12.0);
            ui.label(RichText::new(&song.title).font(theme::semi(24.0)));
            ui.horizontal_wrapped(|ui| {
                for a in &song.artists {
                    let r = ui.add(egui::Label::new(RichText::new(&a.name).size(15.0).color(p.sub)).sense(egui::Sense::click()));
                    if let Some(id) = &a.id
                        && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                    {
                        acts.push(Action::Go(Route::Browse { id: id.clone(), params: None }));
                    }
                }
                if let Some(al) = &song.album {
                    ui.label(RichText::new("·").color(p.sub));
                    let r = ui.add(egui::Label::new(RichText::new(&al.name).size(15.0).color(p.sub)).sense(egui::Sense::click()));
                    if let Some(id) = &al.id
                        && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                    {
                        acts.push(Action::Go(Route::Browse { id: id.clone(), params: None }));
                    }
                }
            });
            if let Some(nx) = &n.next {
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Tiếp theo: {} · {}", nx.title, nx.artist_text())).size(13.0).color(p.sub));
            }
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            lyrics(app, &v, ui, 20.0);
        });
    });
}

// ------------------------------------------------------------ ESP32 and screensaver

fn card<R>(ui: &mut Ui, v: &View, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(v.pal.card)
        .stroke(egui::Stroke::new(1.0, v.pal.line))
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(theme::semi(12.5)).color(v.pal.sub));
            ui.add_space(8.0);
            add(ui)
        })
        .inner
}

pub fn esp(app: &mut App, ui: &mut Ui) {
    let v = app.view();
    let p = v.pal;
    let d: Arc<Desk> = app.desk.clone();
    let dv = d.view.lock().clone();
    let con = d.link.is_connected();
    egui::ScrollArea::vertical().id_salt("esp").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 8.0);
        widgets::dots(ui, "ESP32", 3.2, p.text, false);
        ui.add_space(12.0);
        // clock + stats like the ESP32 top bar
        card(ui, &v, "MÁY TÍNH", |ui| {
            ui.horizontal(|ui| {
                widgets::dots(ui, &chrono::Local::now().format("%H:%M").to_string(), 6.0, p.text, true);
                ui.add_space(30.0);
                for (lab, val) in [
                    ("CPU %", if dv.cpu >= 0 { dv.cpu.to_string() } else { "--".into() }),
                    ("RAM %", if dv.ram >= 0 { dv.ram.to_string() } else { "--".into() }),
                    (if dv.bat < 0 { "NGUỒN" } else if dv.chg { "PIN % +" } else { "PIN %" }, if dv.bat >= 0 { dv.bat.to_string() } else { "AC".into() }),
                ] {
                    ui.vertical(|ui| {
                        widgets::dots(ui, &val, 3.6, p.text, true);
                        ui.label(RichText::new(lab).size(11.0).color(p.sub));
                    });
                    ui.add_space(18.0);
                }
            });
            ui.label(RichText::new(chrono::Local::now().format("%d/%m/%Y").to_string()).color(p.sub));
        });
        ui.add_space(10.0);
        card(ui, &v, "KẾT NỐI", |ui| {
            ui.horizontal(|ui| {
                let (rr, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(rr.center(), 5.0, if con { p.ok } else { p.accent });
                ui.label(RichText::new(d.link.status()).font(theme::semi(14.0)));
            });
            let ver = dv.esp_ver(&d.link);
            ui.label(RichText::new(if con {
                format!("Desktop mode · firmware {}", if ver.is_empty() { "chưa rõ".into() } else { format!("v{ver}") })
            } else {
                "Bật ESP32 và Bluetooth của laptop. App tự tìm và nối lại.".into()
            }).color(p.sub));
            ui.add_space(6.0);
            let sh = &dv.shown;
            if !sh.title.is_empty() {
                ui.label(format!("Đang gửi: {} · {}", sh.title, sh.artist));
                ui.label(RichText::new(if sh.next_title.is_empty() { "Bài tiếp theo: chưa có".to_string() } else { format!("Bài tiếp theo: {} · {}", sh.next_title, sh.next_artist) }).color(p.sub));
                if !sh.internal && !sh.app.is_empty() {
                    ui.label(RichText::new(format!("Nguồn: {}", sh.app.rsplit('!').next().unwrap_or(&sh.app))).size(12.0).color(p.sub));
                }
            }
            for s in [&dv.cover_status, &dv.lyr_status] {
                if !s.is_empty() {
                    ui.label(RichText::new(s).size(12.0).color(p.sub));
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Gửi lại lên ESP32").clicked() {
                    d.act(Act::Resend);
                }
                let mut ly = app.settings.lock().lyrics;
                if ui.checkbox(&mut ly, "Lời bài hát trên ESP32").changed() {
                    let mut s = app.settings.lock();
                    s.lyrics = ly;
                    s.save();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Âm lượng laptop");
                let mut vol = dv.vol.max(0);
                let r = ui.add(egui::Slider::new(&mut vol, 0..=100).suffix("%"));
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    d.act(Act::Volume(vol));
                }
            });
            if !sh.internal && !sh.title.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Điều khiển trình phát khác:").color(p.sub));
                    if widgets::icon_btn(ui, &v, &theme::PREV, 28.0, false, "Bài trước").clicked() {
                        d.act(Act::OtherPrev);
                    }
                    if widgets::icon_btn(ui, &v, if sh.playing { &theme::PAUSE } else { &theme::PLAY }, 28.0, false, "Phát / dừng").clicked() {
                        d.act(Act::OtherToggle);
                    }
                    if widgets::icon_btn(ui, &v, &theme::NEXT, 28.0, false, "Bài sau").clicked() {
                        d.act(Act::OtherNext);
                    }
                });
            }
        });
        ui.add_space(10.0);
        card(ui, &v, "MÀN CHỜ ESP32", |ui| {
            let mut s = app.settings.lock().clone();
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui.radio_value(&mut s.saver_mode, 0, "Đồng hồ").changed();
                changed |= ui.radio_value(&mut s.saver_mode, 1, "Ảnh nền Windows").changed();
                changed |= ui.radio_value(&mut s.saver_mode, 2, "Ảnh tự chọn").changed();
            });
            ui.horizontal(|ui| {
                ui.label("Đổi ảnh sau");
                let r = ui.add(egui::Slider::new(&mut s.saver_sec, 10..=600).suffix(" giây"));
                changed |= r.drag_stopped() || (r.changed() && !r.dragged());
            });
            if s.saver_mode == 2 {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Thêm ảnh").clicked()
                        && let Some(files) = crate::dialog::pick_images()
                    {
                        for f in files {
                            if !s.saver_images.contains(&f) {
                                s.saver_images.push(f);
                            }
                        }
                        s.saver_images.truncate(20);
                        changed = true;
                    }
                    if !s.saver_images.is_empty() && ui.button("Xóa hết").clicked() {
                        s.saver_images.clear();
                        changed = true;
                    }
                    ui.label(RichText::new(format!("{} / 20 ảnh", s.saver_images.len())).color(p.sub));
                });
                let mut remove = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, f) in s.saver_images.iter().enumerate() {
                        ui.vertical(|ui| {
                            let uri = format!("file://{}", f.replace('\\', "/"));
                            ui.add(egui::Image::from_uri(uri).fit_to_exact_size(egui::vec2(120.0, 80.0)).corner_radius(6));
                            if ui.small_button("Bỏ").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove {
                    s.saver_images.remove(i);
                    changed = true;
                }
            }
            if !dv.saver_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&dv.saver_status).size(12.0).color(p.sub));
            }
            if changed {
                s.save();
                *app.settings.lock() = s;
                d.act(Act::SaverChanged);
            }
        });
        ui.add_space(10.0);
        card(ui, &v, "FIRMWARE ESP32", |ui| {
            fw_update(app, &v, ui, &d, &dv);
        });
        ui.add_space(30.0);
    });
}

fn fw_update(app: &App, v: &View, ui: &mut Ui, d: &Arc<Desk>, dv: &crate::desk::DeskView) {
    let p = v.pal;
    let st = updater::STATE.lock().clone();
    let ver = dv.esp_ver(&d.link);
    ui.label(format!(
        "ESP32: {}{}",
        if ver.is_empty() { if d.link.is_connected() { "chưa rõ".into() } else { "chưa kết nối".to_string() } } else { ver.clone() },
        st.fw.as_ref().map(|f| format!("  ·  mới nhất {}", f.tag)).unwrap_or_default()
    ));
    let busy = app.ui_state.upd_busy.load(Ordering::Relaxed);
    ui.horizontal(|ui| {
        let can = st.fw.as_ref().is_some_and(|f| !f.url.is_empty()) && d.link.is_connected() && !busy && !dv.ota_busy;
        if ui.add_enabled(can, egui::Button::new("Cập nhật ESP32")).clicked() {
            let (tok, url) = (app.settings.lock().gh_token.clone(), st.fw.clone().unwrap().url);
            let (msg, b, d2) = (app.ui_state.upd_msg.clone(), app.ui_state.upd_busy.clone(), d.clone());
            b.store(true, Ordering::Relaxed);
            std::thread::spawn(move || {
                match updater::download(&tok, &url, |pc| *msg.lock() = format!("Đang tải firmware: {pc}%")) {
                    Ok(bin) => {
                        msg.lock().clear();
                        d2.act(Act::Ota(bin));
                    }
                    Err(e) => *msg.lock() = format!("Lỗi tải firmware: {e}"),
                }
                b.store(false, Ordering::Relaxed);
            });
        }
        if ui.add_enabled(d.link.is_connected() && !dv.ota_busy, egui::Button::new("Nạp file .bin")).on_hover_text("Chọn file firmware_ota.bin trên máy").clicked()
            && let Some(path) = crate::dialog::pick_bin()
        {
            match std::fs::read(&path) {
                Ok(b) => d.act(Act::Ota(b)),
                Err(e) => *app.ui_state.upd_msg.lock() = format!("Không đọc được file: {e}"),
            }
        }
    });
    if dv.ota_busy {
        ui.add(egui::ProgressBar::new(dv.ota_pct as f32 / 100.0).show_percentage());
    }
    for s in [&dv.ota_status, &*app.ui_state.upd_msg.lock()] {
        if !s.is_empty() {
            ui.label(RichText::new(s.as_str()).size(12.0).color(p.sub));
        }
    }
}

// ------------------------------------------------------------ settings

pub fn settings(app: &mut App, ui: &mut Ui) {
    let v = app.view();
    let p = v.pal;
    let ctx = ui.ctx().clone();
    egui::ScrollArea::vertical().id_salt("settings").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 8.0);
        widgets::dots(ui, "CÀI ĐẶT", 3.2, p.text, false);
        ui.add_space(12.0);
        let mut theme_pick = None;
        let mut help = app.ui_state.help;
        account_card(app, &v, ui, &mut help);
        ui.add_space(10.0);
        card(ui, &v, "CHUNG", |ui| {
            let mut s = app.settings.lock().clone();
            ui.horizontal(|ui| {
                ui.label("Giao diện");
                for (k, t) in [("light", "Sáng"), ("dark", "Tối"), ("system", "Theo Windows")] {
                    if ui.selectable_label(s.theme == k, t).clicked() {
                        theme_pick = Some(k);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.checkbox(&mut s.auto_start, "Khởi động cùng Windows").changed() {
                    crate::install::auto_start(s.auto_start);
                    s.save();
                    *app.settings.lock() = s.clone();
                }
                widgets::help(ui, &v, &mut help, "autostart", "App chạy ẩn ở khay hệ thống khi mở máy, để ESP32 luôn có dữ liệu.");
            });
            widgets::help_text(ui, &v, &help, "autostart", "App chạy ẩn ở khay hệ thống khi mở máy, để ESP32 luôn có dữ liệu.");
        });
        if let Some(t) = theme_pick {
            app.set_theme(&ctx, t);
        }
        ui.add_space(10.0);
        card(ui, &v, "PHÁT NHẠC", |ui| {
            let mut s = app.settings.lock().clone();
            let mut save = false;
            let mut auto = app.music.autoplay.load(Ordering::Relaxed);
            if ui.checkbox(&mut auto, "Tự phát bài tương tự khi hết hàng chờ").changed() {
                app.music.autoplay.store(auto, Ordering::Relaxed);
                s.autoplay = auto;
                save = true;
            }
            const REGION: &str = "Gợi ý, bảng xếp hạng và kết quả tìm theo khu vực này. Có hiệu lực sau khi mở lại app.";
            ui.horizontal(|ui| {
                ui.label("Khu vực nội dung");
                for (hl, gl, t) in [("vi", "VN", "Việt Nam"), ("en", "US", "Mỹ (tiếng Anh)")] {
                    if ui.selectable_label(s.hl == hl && s.gl == gl, t).clicked() {
                        s.hl = hl.into();
                        s.gl = gl.into();
                        save = true;
                    }
                }
                widgets::help(ui, &v, &mut help, "region", REGION);
            });
            widgets::help_text(ui, &v, &help, "region", REGION);
            ui.add_space(6.0);
            const VERIFY: &str = "Chỉ cần khi chưa đăng nhập và bài không phát được vì YouTube nghi là bot. Cookie đọc trên máy này, không gửi đi đâu khác ngoài YouTube.";
            ui.horizontal(|ui| {
                ui.label("Khi YouTube hỏi xác minh, dùng trình duyệt");
                egui::ComboBox::from_id_salt("cookies")
                    .selected_text(if s.cookies_browser.is_empty() { "Không dùng".to_string() } else { s.cookies_browser.clone() })
                    .show_ui(ui, |ui| {
                        for b in ["", "edge", "chrome", "firefox", "brave", "opera"] {
                            if ui.selectable_label(s.cookies_browser == b, if b.is_empty() { "Không dùng" } else { b }).clicked() {
                                s.cookies_browser = b.into();
                                *app.music.tools.cookies_browser.lock() = b.into();
                                save = true;
                            }
                        }
                    });
                widgets::help(ui, &v, &mut help, "verify", VERIFY);
            });
            widgets::help_text(ui, &v, &help, "verify", VERIFY);
            if save {
                s.save();
                *app.settings.lock() = s;
            }
            ui.add_space(8.0);
            let tools = app.music.tools.clone();
            let ts = tools.status.lock().clone();
            const TOOLS: &str = "yt-dlp (Unlicense) và deno (MIT) lấy luồng âm thanh của bài. Chúng chạy như chương trình riêng, tải về khi phát bài đầu tiên.";
            ui.horizontal(|ui| {
                ui.label(format!("Bộ lấy luồng nhạc: yt-dlp + deno ({})", if tools.ready() { "đã có" } else { "chưa tải" }));
                widgets::help(ui, &v, &mut help, "tools", TOOLS);
            });
            widgets::help_text(ui, &v, &help, "tools", TOOLS);
            if !ts.is_empty() {
                ui.label(RichText::new(ts).size(12.0).color(p.sub));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(tools.ready(), egui::Button::new("Cập nhật yt-dlp")).clicked() {
                    let msg = app.ui_state.tools_msg.clone();
                    *msg.lock() = "Đang cập nhật yt-dlp…".into();
                    let t = tools.clone();
                    std::thread::spawn(move || {
                        *msg.lock() = match t.update() {
                            Ok(s) => s.lines().last().unwrap_or("Xong").to_string(),
                            Err(e) => e,
                        }
                    });
                }
                if ui.button("Kiểm tra phiên bản").clicked() {
                    let msg = app.ui_state.tools_msg.clone();
                    let t = tools.clone();
                    std::thread::spawn(move || {
                        *msg.lock() = match t.version() {
                            Some(v) => format!("yt-dlp {v}"),
                            None => "Chưa có yt-dlp".into(),
                        }
                    });
                }
            });
            let m = app.ui_state.tools_msg.lock().clone();
            if !m.is_empty() {
                ui.label(RichText::new(m).size(12.0).color(p.sub));
            }
        });
        ui.add_space(10.0);
        card(ui, &v, "CẬP NHẬT", |ui| {
            let mut s = app.settings.lock().clone();
            let mut save = false;
            ui.horizontal(|ui| {
                ui.label("Token GitHub (chỉ đọc)");
                let r = ui.add(egui::TextEdit::singleline(&mut s.gh_token).password(!app.ui_state.token_shown).desired_width(260.0));
                save |= r.lost_focus() && r.changed() || r.changed();
                if ui.small_button(if app.ui_state.token_shown { "Ẩn" } else { "Hiện" }).clicked() {
                    app.ui_state.token_shown = !app.ui_state.token_shown;
                }
                widgets::help(ui, &v, &mut help, "token", "Dùng để tải bản mới của app và firmware từ GitHub. Token chỉ lưu trên máy này.");
            });
            widgets::help_text(ui, &v, &help, "token", "Dùng để tải bản mới của app và firmware từ GitHub. Token chỉ lưu trên máy này.");
            save |= ui.checkbox(&mut s.upd_check, "Tự kiểm tra bản mới").changed();
            save |= ui.checkbox(&mut s.upd_notify, "Thông báo khi có bản mới").changed();
            save |= ui.checkbox(&mut s.upd_auto, "Tự cập nhật app").changed();
            if save {
                s.save();
                *app.settings.lock() = s.clone();
            }
            let st = updater::STATE.lock().clone();
            ui.add_space(6.0);
            ui.label(format!("App: {}{}", updater::CURRENT, st.app.as_ref().map(|a| format!("  ·  mới nhất {}", a.tag)).unwrap_or_default()));
            ui.label(RichText::new(if !st.last_error.is_empty() {
                format!("Lỗi: {}", st.last_error)
            } else {
                match st.checked_at {
                    Some(t) => format!("Kiểm tra lúc {}{}", t.format("%H:%M"), if updater::app_new() { " · có bản app mới" } else { "" }),
                    None => "Chưa kiểm tra".into(),
                }
            }).size(12.0).color(p.sub));
            let busy = app.ui_state.upd_busy.load(Ordering::Relaxed);
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Kiểm tra ngay")).clicked() {
                    let (tok, b) = (s.gh_token.clone(), app.ui_state.upd_busy.clone());
                    b.store(true, Ordering::Relaxed);
                    std::thread::spawn(move || {
                        updater::check(&tok);
                        b.store(false, Ordering::Relaxed);
                    });
                }
                if ui.add_enabled(updater::app_new() && !busy, egui::Button::new("Cập nhật app")).clicked() {
                    install_update(app);
                }
            });
            let m = app.ui_state.upd_msg.lock().clone();
            if !m.is_empty() {
                ui.label(RichText::new(m).size(12.0).color(p.sub));
            }
            if let Some(a) = &st.app
                && updater::app_new()
                && !a.notes.is_empty()
            {
                ui.add_space(4.0);
                ui.label(RichText::new(&a.notes).size(12.0).color(p.sub));
            }
        });
        ui.add_space(10.0);
        const ABOUT: &str = "Nghe YouTube Music và đưa bài hát, lời, ảnh bìa lên màn hình ESP32 NaviMusic. Chỉ phát trực tuyến, không lưu nhạc về máy.";
        card(ui, &v, "GIỚI THIỆU", |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("NaviMusic Desktop {} · viết bằng Rust", updater::CURRENT));
                widgets::help(ui, &v, &mut help, "about", ABOUT);
            });
            widgets::help_text(ui, &v, &help, "about", ABOUT);
        });
        ui.add_space(30.0);
        app.ui_state.help = help;
    });
}

/// Google account: sign in (app window or a browser's sign-in), name, sign out.
fn account_card(app: &mut App, v: &View, ui: &mut Ui, help: &mut Option<&'static str>) {
    let p = v.pal;
    const ACC: &str = "Đăng nhập bằng Chrome mở một cửa sổ Chrome riêng (không đụng tới Chrome đang dùng), bạn đăng nhập như bình thường, app lấy cookie rồi tự đóng cửa sổ đó. Đăng nhập để có trang chủ gợi ý theo gu của bạn, Bài hát đã thích, Danh sách phát, Đã nghe gần đây và nút Thích. Bạn nhập mật khẩu trên trang của Google; app chỉ giữ cookie đăng nhập trên máy này và chỉ gửi cho YouTube.";
    card(ui, v, "TÀI KHOẢN YOUTUBE MUSIC", |ui| {
        let a = app.acct.lock().clone();
        let busy = app.acct_busy.load(Ordering::Relaxed);
        match a {
            Some(a) => {
                ui.horizontal(|ui| {
                    widgets::thumb(ui, v, &a.photo, egui::vec2(40.0, 40.0), 20);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&a.name).font(theme::semi(14.5)));
                        ui.label(RichText::new(if a.handle.is_empty() { "Đã đăng nhập" } else { &a.handle }).size(12.0).color(p.sub));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Đăng xuất").clicked() {
                            app.sign_out();
                        }
                    });
                });
            }
            None => {
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new("Đăng nhập bằng Chrome").font(theme::semi(13.5)))).clicked() {
                        app.sign_in(Some("@chrome".into()));
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Cửa sổ của app")).clicked() {
                        app.sign_in(None);
                    }
                    ui.label(RichText::new("hoặc lấy từ").color(p.sub));
                    if app.ui_state.browser.is_empty() {
                        app.ui_state.browser = "edge".into();
                    }
                    egui::ComboBox::from_id_salt("acct-browser").selected_text(app.ui_state.browser.clone()).show_ui(ui, |ui| {
                        for b in ["edge", "chrome", "firefox", "brave", "opera"] {
                            ui.selectable_value(&mut app.ui_state.browser, b.to_string(), b);
                        }
                    });
                    if ui.add_enabled(!busy, egui::Button::new("Lấy đăng nhập")).clicked() {
                        app.sign_in(Some(app.ui_state.browser.clone()));
                    }
                    widgets::help(ui, v, help, "account", ACC);
                });
                widgets::help_text(ui, v, help, "account", ACC);
            }
        }
        if busy {
            ui.spinner();
        }
        let m = app.acct_msg.lock().clone();
        if !m.is_empty() {
            ui.label(RichText::new(m).size(12.0).color(p.sub));
        }
    });
}

pub fn install_update(app: &App) {
    let st = updater::STATE.lock().clone();
    let Some(a) = st.app else { return };
    let (tok, msg, b, quit) = (app.settings.lock().gh_token.clone(), app.ui_state.upd_msg.clone(), app.ui_state.upd_busy.clone(), app.quit.clone());
    b.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let tag = a.tag.clone();
        match updater::download(&tok, &a.url, |pc| *msg.lock() = format!("Đang tải {tag}: {pc}%")) {
            Ok(exe) => {
                *msg.lock() = "Đang cài, app sẽ tự mở lại…".into();
                match updater::install_app(&exe) {
                    Ok(()) => quit.store(true, Ordering::Relaxed),
                    Err(e) => *msg.lock() = format!("Lỗi cài: {e}"),
                }
            }
            Err(e) => *msg.lock() = format!("Lỗi cập nhật: {e}"),
        }
        b.store(false, Ordering::Relaxed);
    });
}

pub fn log(app: &mut App, ui: &mut Ui) {
    let v = app.view();
    widgets::dots(ui, "NHẬT KÝ", 3.2, v.pal.text, false);
    ui.add_space(10.0);
    let lines = crate::log::snapshot();
    let n = crate::log::count();
    let stick = n != app.ui_state.log_count;
    app.ui_state.log_count = n;
    egui::ScrollArea::vertical().id_salt("log").auto_shrink([false, false]).stick_to_bottom(stick).show(ui, |ui| {
        for l in lines {
            ui.label(RichText::new(l).monospace().size(12.0));
        }
    });
}
