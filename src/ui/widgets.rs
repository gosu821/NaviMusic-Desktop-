//! Small drawing helpers: icon buttons, dot matrix text, song rows, cards.

use super::theme::{self, Ic, Pal};
use super::{Action, Route, View};
use crate::ytm::model::{Endpoint, Item, Kind, Song};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(theme::ICONS.into()))
}

pub fn ic(v: &View, i: &Ic) -> String {
    if v.icons { i.0.to_string() } else { i.1.to_string() }
}

/// Round icon button. `on` draws it in the accent colour.
pub fn icon_btn(ui: &mut Ui, v: &View, i: &Ic, size: f32, on: bool, tip: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = &v.pal;
    if r.hovered() {
        ui.painter().circle_filled(rect.center(), size / 2.0, p.card2);
    }
    let col = if on { p.accent } else if r.hovered() { p.text } else { p.text.gamma_multiply(0.85) };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, ic(v, i), icon_font(size * 0.45), col);
    if tip.is_empty() { r } else { r.on_hover_text(tip) }
}

/// Filled round button (play / pause).
pub fn big_btn(ui: &mut Ui, v: &View, i: &Ic, size: f32, tip: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let p = &v.pal;
    let fill = if r.hovered() { p.accent } else { p.text };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    let fg = if r.hovered() { Color32::WHITE } else { p.ink };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, ic(v, i), icon_font(size * 0.42), fg);
    r.on_hover_text(tip)
}

/// Pill button with text (and optional icon).
pub fn pill(ui: &mut Ui, v: &View, icon: Option<&Ic>, text: &str, filled: bool) -> Response {
    let p = &v.pal;
    let font = theme::semi(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), p.text);
    let iw = if icon.is_some() { 22.0 } else { 0.0 };
    let size = vec2(galley.size().x + iw + 28.0, 34.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let (bg, fg) = if filled {
        (if r.hovered() { p.accent } else { p.text }, if r.hovered() { Color32::WHITE } else { p.ink })
    } else {
        (if r.hovered() { p.line } else { p.card2 }, p.text)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(17), bg);
    let mut x = rect.left() + 14.0;
    if let Some(i) = icon {
        ui.painter().text(pos2(x + 8.0, rect.center().y), Align2::CENTER_CENTER, ic(v, i), icon_font(14.0), fg);
        x += iw;
    }
    ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, text, font, fg);
    r
}

/// 5x7 dot matrix text (Nothing style), with faint unlit dots.
pub fn dots(ui: &mut Ui, text: &str, dot: f32, col: Color32, ghost: bool) -> Response {
    // the 5x7 font has no accents: "TRANG CHỦ" is drawn as "TRANG CHU"
    let t: Vec<char> = crate::core::proto::ascii(text, 64, false).to_uppercase().chars().collect();
    let pitch = dot * 1.5;
    let w = if t.is_empty() { 0.0 } else { t.len() as f32 * 6.0 * pitch - pitch + dot * 0.5 };
    let (rect, r) = ui.allocate_exact_size(vec2(w, 7.0 * pitch), Sense::hover());
    let ghost_col = col.gamma_multiply(0.11);
    let painter = ui.painter();
    for (i, ch) in t.iter().enumerate() {
        let g = super::dots::glyph(*ch).or_else(|| super::dots::glyph(' '));
        let Some(g) = g else { continue };
        let ox = rect.left() + i as f32 * 6.0 * pitch;
        for (y, row) in g.iter().enumerate() {
            for (x, b) in row.bytes().enumerate() {
                let on = b == b'1';
                if !on && !ghost {
                    continue;
                }
                let c = pos2(ox + x as f32 * pitch + dot / 2.0, rect.top() + y as f32 * pitch + dot / 2.0);
                painter.circle_filled(c, dot / 2.0, if on { col } else { ghost_col });
            }
        }
    }
    r
}

pub fn mmss(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Picture with rounded corners, a grey box until it has loaded.
pub fn thumb(ui: &mut Ui, v: &View, url: &str, size: Vec2, radius: u8) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    paint_thumb(ui, v, url, rect, radius);
    r
}

pub fn paint_thumb(ui: &mut Ui, v: &View, url: &str, rect: Rect, radius: u8) {
    ui.painter().rect_filled(rect, CornerRadius::same(radius), v.pal.card2);
    if let Some(img) = v.img.get(url) {
        let uv = img.load_for_size(ui.ctx(), rect.size()).ok().and_then(|t| t.size()).map(|s| cover_uv(s, rect.size(), url.contains("ytimg.com/vi"))).unwrap_or(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
        img.uv(uv).corner_radius(CornerRadius::same(radius)).paint_at(ui, rect);
    }
}

/// Part of a picture of `src` size that fills `dst` without stretching (centre crop). YouTube video
/// thumbnails are 4:3 with black bars around 16:9 content: the bars are cut first.
pub fn cover_uv(src: Vec2, dst: Vec2, video: bool) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
    if src.x <= 0.0 || src.y <= 0.0 || dst.x <= 0.0 || dst.y <= 0.0 {
        return Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    }
    if video && (src.x / src.y - 4.0 / 3.0).abs() < 0.02 {
        (y0, y1) = (0.125, 0.875);
    }
    let ar_src = src.x * (x1 - x0) / (src.y * (y1 - y0));
    let ar_dst = dst.x / dst.y;
    if ar_src > ar_dst {
        let w = (x1 - x0) * ar_dst / ar_src;
        let c = (x0 + x1) / 2.0;
        (x0, x1) = (c - w / 2.0, c + w / 2.0);
    } else {
        let h = (y1 - y0) * ar_src / ar_dst;
        let c = (y0 + y1) / 2.0;
        (y0, y1) = (c - h / 2.0, c + h / 2.0);
    }
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// "?" button: hover shows `text`, click keeps it open below (see `help_text`).
pub fn help(ui: &mut Ui, v: &View, open: &mut Option<&'static str>, key: &'static str, text: &str) {
    let on = *open == Some(key);
    let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let col = if on || r.hovered() { v.pal.accent } else { v.pal.sub };
    ui.painter().circle_stroke(rect.center(), 8.0, egui::Stroke::new(1.2, col));
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "?", theme::semi(11.0), col);
    if r.on_hover_text(text).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *open = if on { None } else { Some(key) };
    }
}

pub fn help_text(ui: &mut Ui, v: &View, open: &Option<&'static str>, key: &'static str, text: &str) {
    if *open == Some(key) {
        ui.label(egui::RichText::new(text).size(12.0).color(v.pal.sub));
    }
}

fn song_menu(ui: &mut Ui, v: &View, song: &Song, acts: &mut Vec<Action>) {
    if ui.button("Phát tiếp theo").clicked() {
        acts.push(Action::AddNext(vec![song.clone()]));
        ui.close();
    }
    if ui.button("Thêm vào hàng chờ").clicked() {
        acts.push(Action::AddEnd(vec![song.clone()]));
        ui.close();
    }
    if ui.button("Phát radio của bài này").clicked() {
        acts.push(Action::PlayEndpoint(Endpoint::Watch { video_id: song.id.clone(), playlist_id: Some(format!("RDAMVM{}", song.id)), params: None }, Some(song.clone())));
        ui.close();
    }
    ui.separator();
    for a in &song.artists {
        if let Some(id) = &a.id
            && ui.button(format!("Nghệ sĩ: {}", a.name)).clicked()
        {
            acts.push(Action::Go(Route::Browse { id: id.clone(), params: None }));
            ui.close();
        }
    }
    if let Some(al) = &song.album
        && let Some(id) = &al.id
        && ui.button(format!("Đĩa nhạc: {}", al.name)).clicked()
    {
        acts.push(Action::Go(Route::Browse { id: id.clone(), params: None }));
        ui.close();
    }
    if ui.button("Sao chép liên kết").clicked() {
        ui.ctx().copy_text(format!("https://music.youtube.com/watch?v={}", song.id));
        ui.close();
    }
    let _ = v;
}

pub struct RowOpts {
    pub index: Option<usize>,
    pub current: bool,
    pub show_thumb: bool,
}

/// A song row. Returns the row response (click = play).
pub fn song_row(ui: &mut Ui, v: &View, song: &Song, subtitle: &str, o: RowOpts, acts: &mut Vec<Action>) -> Response {
    let p = v.pal;
    let w = ui.available_width();
    let h = 54.0;
    let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let hovered = r.hovered() || r.context_menu_opened();
    if hovered || o.current {
        ui.painter().rect_filled(rect, CornerRadius::same(8), if o.current { p.card2 } else { p.card });
    }
    let mut x = rect.left() + 8.0;
    if let Some(i) = o.index {
        ui.painter().text(pos2(x + 12.0, rect.center().y), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::proportional(13.0), p.sub);
        x += 30.0;
    }
    if o.show_thumb {
        let tr = Rect::from_min_size(pos2(x, rect.center().y - 21.0), vec2(42.0, 42.0));
        paint_thumb(ui, v, &song.thumb, tr, 6);
        if hovered {
            ui.painter().rect_filled(tr, CornerRadius::same(6), Color32::from_black_alpha(120));
            ui.painter().text(tr.center(), Align2::CENTER_CENTER, ic(v, &theme::PLAY), icon_font(15.0), Color32::WHITE);
        }
        x += 54.0;
    }
    let right = if hovered { 120.0 } else if song.duration_s > 0 { 56.0 } else { 12.0 };
    let tw = (rect.right() - right - x).max(40.0);
    let tcol = if o.current { p.accent } else { p.text };
    let title = ui.painter().layout(song.title.clone(), theme::semi(14.5), tcol, tw);
    let title = clip_galley(ui, title, tw, &song.title, theme::semi(14.5), tcol);
    ui.painter().galley(pos2(x, rect.top() + 8.0), title, tcol);
    let sub = clip(ui, subtitle, tw, FontId::proportional(12.5));
    ui.painter().text(pos2(x, rect.top() + 31.0), Align2::LEFT_TOP, sub, FontId::proportional(12.5), p.sub);
    if song.duration_s > 0 {
        ui.painter().text(pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, mmss(song.duration_s as u64 * 1000), FontId::proportional(12.5), p.sub);
    }
    // hover buttons: play next, add to queue
    if hovered {
        let mut bx = rect.right() - 60.0;
        for (icon, tip, a) in [
            (&theme::ADD, "Thêm vào hàng chờ", Action::AddEnd(vec![song.clone()])),
            (&theme::NEXT, "Phát tiếp theo", Action::AddNext(vec![song.clone()])),
        ] {
            let br = Rect::from_center_size(pos2(bx, rect.center().y), vec2(30.0, 30.0));
            let resp = ui.interact(br, r.id.with(tip), Sense::click());
            if resp.hovered() {
                ui.painter().circle_filled(br.center(), 15.0, p.line);
            }
            ui.painter().text(br.center(), Align2::CENTER_CENTER, ic(v, icon), icon_font(13.0), p.text);
            if resp.on_hover_text(tip).clicked() {
                acts.push(a);
            }
            bx -= 34.0;
        }
    }
    r.context_menu(|ui| song_menu(ui, v, song, acts));
    r
}

fn clip(ui: &Ui, s: &str, w: f32, font: FontId) -> String {
    let g = ui.painter().layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE);
    if g.size().x <= w {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t: String = chars[..mid].iter().collect::<String>() + "…";
        if ui.painter().layout_no_wrap(t, font.clone(), Color32::WHITE).size().x <= w { lo = mid } else { hi = mid - 1 }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

fn clip_galley(ui: &Ui, g: std::sync::Arc<egui::Galley>, w: f32, s: &str, font: FontId, col: Color32) -> std::sync::Arc<egui::Galley> {
    if g.rows.len() <= 1 {
        return g;
    }
    ui.painter().layout_no_wrap(clip(ui, s, w, font.clone()), font, col)
}

pub fn item_subtitle(i: &Item) -> String {
    i.subtitle.clone()
}

/// Card (album, playlist, artist, video) of `w` width.
pub fn card(ui: &mut Ui, v: &View, it: &Item, w: f32, acts: &mut Vec<Action>) {
    let p = v.pal;
    let round = it.kind == Kind::Artist;
    let wide = matches!(it.kind, Kind::Video) && it.song.is_some();
    let ih = if wide { w * 9.0 / 16.0 } else { w };
    let (rect, r) = ui.allocate_exact_size(vec2(w, ih + 52.0), Sense::click());
    let ir = Rect::from_min_size(rect.min, vec2(w, ih));
    let rad = if round { (w / 2.0) as u8 } else { 8 };
    paint_thumb(ui, v, &it.thumb, ir, rad);
    let playable = it.song.is_some() || matches!(it.kind, Kind::Album | Kind::Playlist);
    if r.hovered() && playable {
        let c = ir.right_bottom() - vec2(26.0, 26.0);
        ui.painter().circle_filled(c, 18.0, Color32::from_black_alpha(170));
        ui.painter().text(c, Align2::CENTER_CENTER, ic(v, &theme::PLAY), icon_font(15.0), Color32::WHITE);
        let pr = Rect::from_center_size(c, vec2(36.0, 36.0));
        if ui.interact(pr, r.id.with("play"), Sense::click()).clicked() {
            match (&it.song, &it.endpoint) {
                (Some(s), _) => acts.push(Action::PlaySong(s.clone())),
                (None, Some(e)) => acts.push(Action::PlayPage(e.clone())),
                _ => {}
            }
            return;
        }
    }
    let tg = ui.painter().layout(it.title.clone(), theme::semi(13.5), p.text, w);
    let tg = clip_galley(ui, tg, w, &it.title, theme::semi(13.5), p.text);
    ui.painter().galley(pos2(rect.left(), ir.bottom() + 6.0), tg, p.text);
    let sub = clip(ui, &it.subtitle, w, FontId::proportional(12.0));
    ui.painter().text(pos2(rect.left(), ir.bottom() + 28.0), Align2::LEFT_TOP, sub, FontId::proportional(12.0), p.sub);
    let r = r.on_hover_text(&it.title);
    if r.clicked() {
        acts.push(Action::Item(it.clone()));
    }
    if let Some(s) = &it.song {
        r.context_menu(|ui| song_menu(ui, v, s, acts));
    }
}

/// Mood / genre button with its colour stripe.
pub fn mood(ui: &mut Ui, v: &View, it: &Item, w: f32, acts: &mut Vec<Action>) {
    let p = v.pal;
    let (rect, r) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(8), if r.hovered() { p.card2 } else { p.card });
    let c = it.color;
    let stripe = if c == 0 { p.accent } else { Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) };
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(6.0, rect.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, stripe);
    let t = clip(ui, &it.title, w - 26.0, theme::semi(13.5));
    ui.painter().text(pos2(rect.left() + 18.0, rect.center().y), Align2::LEFT_CENTER, t, theme::semi(13.5), p.text);
    if r.clicked() {
        acts.push(Action::Item(it.clone()));
    }
}

/// Plain page heading (one size, no dot-matrix lettering).
pub fn page_title(ui: &mut Ui, v: &View, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text).font(theme::semi(26.0)).color(v.pal.text));
    ui.add_space(12.0);
}

pub fn section_title(ui: &mut Ui, v: &View, _strap: &str, title: &str) -> Response {
    let _ = v;
    ui.label(egui::RichText::new(title).font(theme::semi(20.0)))
}

pub fn pal_text(p: &Pal) -> Color32 {
    p.text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crop() {
        let full = cover_uv(vec2(100.0, 100.0), vec2(50.0, 50.0), false);
        assert_eq!((full.min, full.max), (pos2(0.0, 0.0), pos2(1.0, 1.0)));
        // 16:9 into a square: keep the middle 9/16 of the width
        let r = cover_uv(vec2(1600.0, 900.0), vec2(64.0, 64.0), false);
        assert!((r.width() - 0.5625).abs() < 1e-4 && (r.center().x - 0.5).abs() < 1e-4 && r.height() == 1.0);
        // 4:3 video thumb: bars cut, then square from the 16:9 part
        let r = cover_uv(vec2(480.0, 360.0), vec2(64.0, 64.0), true);
        assert!((r.min.y - 0.125).abs() < 1e-4 && (r.max.y - 0.875).abs() < 1e-4);
        assert!((r.width() * 480.0 - r.height() * 360.0).abs() < 0.5);
        // tall picture into a wide box
        let r = cover_uv(vec2(100.0, 200.0), vec2(200.0, 100.0), false);
        assert!(r.width() == 1.0 && (r.height() - 0.25).abs() < 1e-4);
    }
}
