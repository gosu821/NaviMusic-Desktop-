//! Settings › ESP32: the display's connection, what it shows, its screensaver and firmware, and the
//! NaviMusic app update.

use super::desk::Act;
use super::{log, updater};
use egui::{RichText, Ui};
use std::sync::atomic::Ordering;

fn sub(ui: &Ui) -> egui::Color32 {
    ui.visuals().weak_text_color()
}

fn small(ui: &mut Ui, t: impl Into<String>) {
    let c = sub(ui);
    ui.label(RichText::new(t.into()).size(12.0).color(c));
}

pub fn show(ui: &mut Ui) {
    let Some(n) = super::get() else {
        ui.label("ESP32 chưa khởi động.");
        return;
    };
    let d = n.desk.clone();
    let dv = d.view.lock().clone();
    let con = d.link.is_connected();

    ui.heading("ESP32");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, if con { egui::Color32::from_rgb(0x3D, 0xD6, 0x8C) } else { egui::Color32::from_rgb(0xE5, 0x3E, 0x3E) });
        ui.label(RichText::new(d.link.status()).strong());
    });
    let ver = dv.esp_ver(&d.link);
    small(
        ui,
        if con {
            format!("Desktop mode · firmware {}", if ver.is_empty() { "chưa rõ".into() } else { format!("v{ver}") })
        } else {
            "Bật ESP32 và Bluetooth của laptop. App tự tìm và nối lại.".into()
        },
    );
    small(
        ui,
        format!(
            "CPU {}%  ·  RAM {}%  ·  {}",
            if dv.cpu >= 0 { dv.cpu.to_string() } else { "--".into() },
            if dv.ram >= 0 { dv.ram.to_string() } else { "--".into() },
            if dv.bat >= 0 { format!("PIN {}%{}", dv.bat, if dv.chg { " (sạc)" } else { "" }) } else { "cắm điện".into() }
        ),
    );
    let sh = &dv.shown;
    if !sh.title.is_empty() {
        ui.label(format!("Đang gửi: {} · {}", sh.title, sh.artist));
        small(ui, if sh.next_title.is_empty() { "Bài tiếp theo: chưa có".to_string() } else { format!("Bài tiếp theo: {} · {}", sh.next_title, sh.next_artist) });
        if !sh.internal && !sh.app.is_empty() {
            small(ui, format!("Nguồn: {}", sh.app.rsplit('!').next().unwrap_or(&sh.app)));
        }
    }
    for s in [&dv.cover_status, &dv.lyr_status] {
        if !s.is_empty() {
            small(ui, s.as_str());
        }
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Gửi lại lên ESP32").clicked() {
            d.act(Act::Resend);
        }
        let mut ly = n.settings.lock().lyrics;
        if ui.checkbox(&mut ly, "Lời bài hát trên ESP32").changed() {
            let mut s = n.settings.lock();
            s.lyrics = ly;
            s.save();
        }
    });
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
            small(ui, "Trình phát khác:");
            if ui.button("Trước").clicked() {
                d.act(Act::OtherPrev);
            }
            if ui.button(if sh.playing { "Dừng" } else { "Phát" }).clicked() {
                d.act(Act::OtherToggle);
            }
            if ui.button("Sau").clicked() {
                d.act(Act::OtherNext);
            }
        });
    }

    ui.add_space(14.0);
    ui.label(RichText::new("Màn chờ").strong());
    let mut s = n.settings.lock().clone();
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
        ui.horizontal(|ui| {
            if ui.button("Thêm ảnh").clicked()
                && let Some(files) = rfd::FileDialog::new().set_title("Chọn ảnh cho màn chờ ESP32").add_filter("Ảnh", &["jpg", "jpeg", "png", "bmp", "webp", "gif"]).pick_files()
            {
                for f in files {
                    let f = f.to_string_lossy().into_owned();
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
            small(ui, format!("{} / 20 ảnh", s.saver_images.len()));
        });
        let mut remove = None;
        for (i, f) in s.saver_images.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Bỏ").clicked() {
                    remove = Some(i);
                }
                small(ui, std::path::Path::new(f).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default());
            });
        }
        if let Some(i) = remove {
            s.saver_images.remove(i);
            changed = true;
        }
    }
    if !dv.saver_status.is_empty() {
        small(ui, dv.saver_status.as_str());
    }
    if changed {
        s.save();
        *n.settings.lock() = s;
        d.act(Act::SaverChanged);
    }

    ui.add_space(14.0);
    ui.label(RichText::new("Firmware ESP32").strong());
    let st = updater::STATE.lock().clone();
    ui.label(format!(
        "ESP32: {}{}",
        if ver.is_empty() { if con { "chưa rõ".into() } else { "chưa kết nối".to_string() } } else { ver.clone() },
        st.fw.as_ref().map(|f| format!("  ·  mới nhất {}", f.tag)).unwrap_or_default()
    ));
    let busy = n.busy.load(Ordering::Relaxed);
    ui.horizontal(|ui| {
        let can = st.fw.as_ref().is_some_and(|f| !f.url.is_empty()) && con && !busy && !dv.ota_busy;
        if ui.add_enabled(can, egui::Button::new("Cập nhật ESP32")).clicked() {
            let (tok, url) = (n.settings.lock().gh_token.clone(), st.fw.clone().map(|f| f.url).unwrap_or_default());
            let (msg, b, d2) = (n.msg.clone(), n.busy.clone(), d.clone());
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
        if ui.add_enabled(con && !dv.ota_busy, egui::Button::new("Nạp file .bin")).on_hover_text("Chọn file firmware_ota.bin trên máy").clicked()
            && let Some(path) = rfd::FileDialog::new().set_title("Chọn firmware ESP32").add_filter("Firmware", &["bin"]).pick_file()
        {
            match std::fs::read(&path) {
                Ok(b) => d.act(Act::Ota(b)),
                Err(e) => *n.msg.lock() = format!("Không đọc được file: {e}"),
            }
        }
    });
    if dv.ota_busy {
        ui.add(egui::ProgressBar::new(dv.ota_pct as f32 / 100.0).show_percentage());
    }
    if !dv.ota_status.is_empty() {
        small(ui, dv.ota_status.as_str());
    }

    ui.add_space(14.0);
    ui.label(RichText::new("Cập nhật NaviMusic Desktop").strong());
    ui.horizontal(|ui| {
        ui.label(format!("Phiên bản {}", updater::CURRENT));
        if updater::app_new() {
            let tag = st.app.as_ref().map(|a| a.tag.clone()).unwrap_or_default();
            if ui.add_enabled(!busy, egui::Button::new(format!("Cập nhật lên {tag}"))).clicked() {
                super::install_app_update(n);
            }
        } else if ui.add_enabled(!busy, egui::Button::new("Kiểm tra cập nhật")).clicked() {
            let (tok, b) = (n.settings.lock().gh_token.clone(), n.busy.clone());
            b.store(true, Ordering::Relaxed);
            std::thread::spawn(move || {
                updater::check(&tok);
                b.store(false, Ordering::Relaxed);
            });
        }
    });
    if !st.last_error.is_empty() {
        small(ui, format!("Lỗi: {}", st.last_error));
    } else if let Some(t) = st.checked_at {
        small(ui, format!("Kiểm tra lúc {}{}", t.format("%H:%M"), if updater::app_new() { " · có bản mới" } else { " · đang dùng bản mới nhất" }));
    }
    let m = n.msg.lock().clone();
    if !m.is_empty() {
        small(ui, m);
    }
    let mut s = n.settings.lock().clone();
    let mut save = false;
    save |= ui.checkbox(&mut s.upd_check, "Tự kiểm tra bản mới").changed();
    save |= ui.checkbox(&mut s.upd_auto, "Tự cập nhật app").changed();
    ui.horizontal(|ui| {
        ui.label("Token GitHub (chỉ đọc)");
        save |= ui.add(egui::TextEdit::singleline(&mut s.gh_token).password(true).desired_width(220.0)).changed();
    });
    small(ui, "Token chỉ lưu trên máy này, dùng để tải bản mới của app và firmware.");
    if save {
        s.save();
        *n.settings.lock() = s;
    }

    ui.add_space(14.0);
    egui::CollapsingHeader::new("Nhật ký ESP32").default_open(false).show(ui, |ui| {
        egui::ScrollArea::vertical().max_height(260.0).stick_to_bottom(true).show(ui, |ui| {
            for l in log::snapshot() {
                ui.label(RichText::new(l).monospace().size(12.0));
            }
        });
    });
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
}
