//! YouTube Music pages: header, filter chips, shelves of songs, cards or mood buttons.

use super::widgets::{self, RowOpts};
use super::{Action, App, Route, View, theme};
use crate::ytm::model::{Endpoint, Header, Kind, Page, Shelf};
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui, r: &Route, acts: &mut Vec<Action>) {
    if !app.pages.contains_key(r) {
        app.load(r);
    }
    let Some(slot) = app.pages.get(r).cloned() else { return };
    let (page, err, loading, more_loading) = {
        let s = slot.lock();
        (s.page.clone(), s.err.clone(), s.loading, s.more_loading)
    };
    let v = app.view();
    let Some(page) = page else {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            if loading {
                ui.spinner();
                ui.label(RichText::new("Đang tải…").color(v.pal.sub));
            } else if !err.is_empty() {
                ui.label(RichText::new(&err).color(v.pal.accent));
                if ui.button("Thử lại").clicked() {
                    app.pages.remove(r);
                }
            }
        });
        return;
    };
    let title = match r {
        Route::Home => "Trang chủ",
        Route::Explore => "Khám phá",
        Route::Charts => "Bảng xếp hạng",
        Route::Moods => "Tâm trạng và thể loại",
        Route::New => "Bản phát hành mới",
        Route::Browse { id, .. } if id == "FEmusic_liked_playlists" => "Danh sách phát",
        Route::Browse { id, .. } if id == "FEmusic_history" => "Đã nghe gần đây",
        _ => "",
    };
    egui::ScrollArea::vertical().id_salt(format!("{r:?}")).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width() - 8.0);
        if !title.is_empty() {
            ui.add_space(6.0);
            widgets::dots(ui, title, 3.2, v.pal.text, false);
            ui.add_space(14.0);
        }
        if let Route::Search { q, params } = r {
            ui.label(RichText::new(format!("Kết quả cho \"{q}\"")).font(theme::semi(22.0)));
            ui.add_space(6.0);
            chips(ui, &v, &page, Some((q, params)), acts);
        } else if *r == Route::Home && !page.chips.is_empty() {
            chips(ui, &v, &page, None, acts);
        }
        if let Some(h) = &page.header {
            header(ui, &v, h, &page, acts);
        }
        let in_page = page.header.is_some();
        for (si, sh) in page.shelves.iter().enumerate() {
            shelf(ui, &v, sh, si, in_page, acts);
        }
        if page.continuation.is_some() {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if more_loading {
                    ui.spinner();
                } else {
                    let b = ui.button("Tải thêm");
                    // auto load when the button scrolls into view
                    if b.clicked() || ui.is_rect_visible(b.rect) {
                        acts.push(Action::MorePage(r.clone()));
                    }
                }
            });
        }
        ui.add_space(30.0);
    });
}

fn chips(ui: &mut Ui, v: &View, page: &Page, search: Option<(&String, &Option<String>)>, acts: &mut Vec<Action>) {
    ui.horizontal_wrapped(|ui| {
        if let Some((q, params)) = search {
            let on = params.is_none();
            if ui.selectable_label(on, "Tất cả").clicked() && !on {
                acts.push(Action::Go(Route::Search { q: q.clone(), params: None }));
            }
            for (t, e) in &page.chips {
                if let Endpoint::Search { params: p, .. } = e {
                    let sel = p == params;
                    if ui.selectable_label(sel, t).clicked() && !sel {
                        acts.push(Action::Go(Route::Search { q: q.clone(), params: p.clone() }));
                    }
                }
            }
        } else {
            for (t, e) in &page.chips {
                if ui.selectable_label(false, t).clicked()
                    && let Some(r) = Route::browse_of(e)
                {
                    acts.push(Action::Go(r));
                }
            }
        }
    });
    ui.add_space(10.0);
    let _ = v;
}

fn header(ui: &mut Ui, v: &View, h: &Header, page: &Page, acts: &mut Vec<Action>) {
    let p = v.pal;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let sz = 200.0;
        let round = h.play.as_ref().is_some_and(|e| matches!(e, Endpoint::Watch { .. })) && h.radio.is_some();
        widgets::thumb(ui, v, &crate::img::big_thumb(&h.thumb, 544), egui::vec2(sz, sz), if round { 100 } else { 10 });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(&h.title).font(theme::semi(30.0)));
            if let Some(a) = &h.author {
                let r = ui.add(egui::Label::new(RichText::new(&a.name).size(15.0).color(p.text)).sense(egui::Sense::click()));
                if let Some(id) = &a.id
                    && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                {
                    acts.push(Action::Go(Route::Browse { id: id.clone(), params: None }));
                }
            }
            if !h.subtitle.is_empty() {
                ui.label(RichText::new(&h.subtitle).size(13.0).color(p.sub));
            }
            if !h.second.is_empty() {
                ui.label(RichText::new(&h.second).size(13.0).color(p.sub));
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                let songs = page.songs();
                if widgets::pill(ui, v, Some(&theme::PLAY), "Phát", true).clicked() {
                    match &h.play {
                        Some(e) => acts.push(Action::PlayEndpoint(e.clone(), None)),
                        None if !songs.is_empty() => acts.push(Action::PlaySongs(songs.clone(), 0)),
                        None => {}
                    }
                }
                if !songs.is_empty() && widgets::pill(ui, v, Some(&theme::SHUFFLE), "Trộn bài", false).clicked() {
                    let mut s = songs.clone();
                    fastrand::shuffle(&mut s);
                    acts.push(Action::PlaySongs(s, 0));
                }
                if let Some(rd) = &h.radio
                    && widgets::pill(ui, v, Some(&theme::RADIO), "Radio", false).clicked()
                {
                    acts.push(Action::PlayEndpoint(rd.clone(), None));
                }
                if !songs.is_empty() && widgets::pill(ui, v, Some(&theme::ADD), "Thêm vào hàng chờ", false).clicked() {
                    acts.push(Action::AddEnd(songs));
                }
            });
        });
    });
    if !h.description.is_empty() {
        ui.add_space(8.0);
        egui::CollapsingHeader::new(RichText::new("Giới thiệu").color(p.sub)).id_salt("desc").show(ui, |ui| {
            ui.label(RichText::new(&h.description).size(13.0).color(p.sub));
        });
    }
    ui.add_space(14.0);
}

fn shelf(ui: &mut Ui, v: &View, sh: &Shelf, si: usize, in_page: bool, acts: &mut Vec<Action>) {
    let p = v.pal;
    ui.add_space(6.0);
    if !sh.title.is_empty() {
        ui.horizontal(|ui| {
            widgets::section_title(ui, v, &sh.strapline, &sh.title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(m) = &sh.more
                    && ui.button("Xem thêm").clicked()
                    && let Some(r) = Route::browse_of(m)
                {
                    acts.push(Action::Go(r));
                }
                if let Some(pa) = &sh.play_all
                    && widgets::pill(ui, v, Some(&theme::PLAY), "Phát tất cả", false).clicked()
                {
                    acts.push(Action::PlayEndpoint(pa.clone(), None));
                }
            });
        });
        ui.add_space(4.0);
    }
    if sh.grid {
        let cols = ((ui.available_width() / 210.0).floor() as usize).max(2);
        let w = (ui.available_width() - (cols as f32 - 1.0) * 10.0) / cols as f32;
        for row in sh.items.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for it in row {
                    widgets::mood(ui, v, it, w, acts);
                }
            });
            ui.add_space(4.0);
        }
    } else if sh.list {
        let songs: Vec<_> = sh.items.iter().filter_map(|i| i.song.clone()).collect();
        let cur = v.music.now().song.map(|s| s.id).unwrap_or_default();
        let two_cols = !in_page && ui.available_width() > 900.0 && sh.items.len() > 4 && sh.items.iter().all(|i| i.song.is_some());
        let mut draw = |ui: &mut Ui, idx: usize| {
            let it = &sh.items[idx];
            match &it.song {
                Some(s) => {
                    let r = widgets::song_row(ui, v, s, &it.subtitle, RowOpts { index: None, current: s.id == cur, show_thumb: true }, acts);
                    if r.clicked() {
                        if in_page {
                            let i = songs.iter().position(|x| x.id == s.id).unwrap_or(0);
                            acts.push(Action::PlaySongs(songs.clone(), i));
                        } else {
                            acts.push(Action::PlaySong(s.clone()));
                        }
                    }
                }
                None => {
                    // album / artist / playlist row (search, charts)
                    let w = ui.available_width();
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 54.0), egui::Sense::click());
                    if r.hovered() {
                        ui.painter().rect_filled(rect, 8, p.card);
                    }
                    let tr = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.center().y - 21.0), egui::vec2(42.0, 42.0));
                    widgets::paint_thumb(ui, v, &it.thumb, tr, if it.kind == Kind::Artist { 21 } else { 6 });
                    ui.painter().text(egui::pos2(rect.left() + 62.0, rect.top() + 9.0), egui::Align2::LEFT_TOP, &it.title, theme::semi(14.5), p.text);
                    ui.painter().text(egui::pos2(rect.left() + 62.0, rect.top() + 31.0), egui::Align2::LEFT_TOP, &it.subtitle, egui::FontId::proportional(12.5), p.sub);
                    if r.clicked() {
                        acts.push(Action::Item(it.clone()));
                    }
                }
            }
        };
        if two_cols {
            let half = sh.items.len().div_ceil(2);
            ui.columns(2, |c| {
                for i in 0..half {
                    draw(&mut c[0], i);
                }
                for i in half..sh.items.len() {
                    draw(&mut c[1], i);
                }
            });
        } else {
            for i in 0..sh.items.len() {
                draw(ui, i);
            }
        }
    } else {
        // horizontal row of cards
        egui::ScrollArea::horizontal().id_salt(("shelf", si, &sh.title)).auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for it in &sh.items {
                    let w = if it.kind == Kind::Video && it.song.is_some() { 260.0 } else { 170.0 };
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        widgets::card(ui, v, it, w, acts);
                    });
                }
            });
        });
    }
    ui.add_space(14.0);
}
