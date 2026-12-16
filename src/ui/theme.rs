//! Colours (Nothing style: black, white, one red), fonts (Segoe UI + Segoe icons on Windows), icons.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub bg: Color32,
    pub side: Color32,
    pub card: Color32,
    pub card2: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub line: Color32,
}

pub const ACCENT: Color32 = Color32::from_rgb(0xD7, 0x19, 0x21);

pub fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            dark,
            bg: Color32::from_rgb(0, 0, 0),
            side: Color32::from_rgb(0x0B, 0x0B, 0x0B),
            card: Color32::from_rgb(0x14, 0x14, 0x14),
            card2: Color32::from_rgb(0x22, 0x22, 0x22),
            text: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            sub: Color32::from_rgb(0x8C, 0x8C, 0x8C),
            accent: ACCENT,
            ok: Color32::from_rgb(0x3D, 0xDC, 0x84),
            line: Color32::from_rgb(0x26, 0x26, 0x26),
        }
    } else {
        Pal {
            dark,
            bg: Color32::from_rgb(0xF1, 0xF1, 0xF1),
            side: Color32::from_rgb(0xE8, 0xE8, 0xE8),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card2: Color32::from_rgb(0xE2, 0xE2, 0xE2),
            text: Color32::from_rgb(0x10, 0x10, 0x10),
            sub: Color32::from_rgb(0x6E, 0x6E, 0x6E),
            accent: ACCENT,
            ok: Color32::from_rgb(0x1E, 0x9E, 0x58),
            line: Color32::from_rgb(0xD6, 0xD6, 0xD6),
        }
    }
}

pub fn apply(ctx: &egui::Context, p: &Pal) {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.card2;
    v.faint_bg_color = p.card;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.accent;
    v.selection.stroke.color = Color32::WHITE;
    v.hyperlink_color = p.accent;
    v.widgets.noninteractive.bg_stroke.color = p.line;
    v.widgets.inactive.weak_bg_fill = p.card2;
    v.widgets.inactive.bg_fill = p.card2;
    v.widgets.hovered.weak_bg_fill = p.line;
    v.widgets.active.weak_bg_fill = p.accent;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
        w.corner_radius = egui::CornerRadius::same(10);
    }
    v.window_corner_radius = egui::CornerRadius::same(14);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.scroll.bar_width = 6.0;
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(24.0));
    });
}

/// Icon font family name. On Windows: Segoe Fluent Icons (11) or Segoe MDL2 Assets (10).
pub const ICONS: &str = "icons";
pub const SEMI: &str = "semi";

pub fn fonts(ctx: &egui::Context) -> bool {
    let mut f = FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| format!("{w}\\Fonts")).unwrap_or_else(|_| "C:\\Windows\\Fonts".into());
    let read = |n: &str| {
        std::fs::read(format!("{dir}\\{n}")).ok().or_else(|| {
            // other systems (development, tests): a font with Vietnamese letters
            let alt = match n {
                "segoeui.ttf" => "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "seguisb.ttf" => "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                _ => return None,
            };
            if cfg!(windows) { None } else { std::fs::read(alt).ok() }
        })
    };
    let mut have_icons = false;
    if let Some(b) = read("segoeui.ttf") {
        f.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(b)));
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".into());
    }
    let semi = read("seguisb.ttf").or_else(|| read("segoeuib.ttf"));
    let mut semi_fam = vec![];
    if let Some(b) = semi {
        f.font_data.insert("segoe-semi".into(), Arc::new(FontData::from_owned(b)));
        semi_fam.push("segoe-semi".to_string());
    }
    semi_fam.extend(f.families[&FontFamily::Proportional].clone());
    f.families.insert(FontFamily::Name(SEMI.into()), semi_fam);
    let mut icon_fam = vec![];
    if let Some(b) = read("SegoeIcons.ttf").or_else(|| read("segmdl2.ttf")) {
        f.font_data.insert("segoe-icons".into(), Arc::new(FontData::from_owned(b)));
        icon_fam.push("segoe-icons".to_string());
        have_icons = true;
    }
    icon_fam.extend(f.families[&FontFamily::Proportional].clone());
    f.families.insert(FontFamily::Name(ICONS.into()), icon_fam);
    // emoji / symbol fallback for song titles
    if let Some(b) = read("seguisym.ttf") {
        f.font_data.insert("segoe-sym".into(), Arc::new(FontData::from_owned(b)));
        f.families.get_mut(&FontFamily::Proportional).unwrap().push("segoe-sym".into());
    }
    ctx.set_fonts(f);
    have_icons
}

pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMI.into()))
}

/// Segoe icon code points, with a plain fallback when the icon font is missing.
pub struct Ic(pub char, pub &'static str);
pub const PLAY: Ic = Ic('\u{E768}', "▶");
pub const PAUSE: Ic = Ic('\u{E769}', "⏸");
pub const NEXT: Ic = Ic('\u{E893}', "⏭");
pub const PREV: Ic = Ic('\u{E892}', "⏮");
pub const SHUFFLE: Ic = Ic('\u{E8B1}', "🔀");
pub const REPEAT: Ic = Ic('\u{E8EE}', "🔁");
pub const REPEAT1: Ic = Ic('\u{E8ED}', "🔂");
pub const VOLUME: Ic = Ic('\u{E767}', "🔊");
pub const MUTE: Ic = Ic('\u{E74F}', "🔇");
pub const SEARCH: Ic = Ic('\u{E721}', "🔍");
pub const HOME: Ic = Ic('\u{E80F}', "⌂");
pub const EXPLORE: Ic = Ic('\u{E909}', "◎");
pub const CHART: Ic = Ic('\u{E9D2}', "≡");
pub const MOOD: Ic = Ic('\u{E899}', "☺");
pub const NEW: Ic = Ic('\u{E789}', "✦");
pub const NOW: Ic = Ic('\u{E8D6}', "♪");
pub const DEVICE: Ic = Ic('\u{E7F4}', "▣");
pub const SETTINGS: Ic = Ic('\u{E713}', "⚙");
pub const LOG: Ic = Ic('\u{E7C3}', "☰");
pub const ADD: Ic = Ic('\u{E710}', "+");
pub const CLOSE: Ic = Ic('\u{E711}', "✕");
pub const LIST: Ic = Ic('\u{E8FD}', "☰");
pub const LYRICS: Ic = Ic('\u{E8D2}', "¶");
pub const BACK: Ic = Ic('\u{E72B}', "←");
pub const FORWARD: Ic = Ic('\u{E72A}', "→");
pub const RADIO: Ic = Ic('\u{E93E}', "◉");
pub const MORE: Ic = Ic('\u{E712}', "⋯");
pub const UP: Ic = Ic('\u{E70E}', "▲");
pub const DOWN: Ic = Ic('\u{E70D}', "▼");
pub const REFRESH: Ic = Ic('\u{E72C}', "⟳");
pub const BT: Ic = Ic('\u{E702}', "ᛒ");
pub const SUN: Ic = Ic('\u{E706}', "☀");
pub const MOON: Ic = Ic('\u{E708}', "☾");
