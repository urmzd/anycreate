//! Colours, type and spacing. One accent marks what is selected, playing or in focus.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, vec2};
use native_editor_core::Kind;
use std::sync::Arc;

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const PAGE: Color32 = hex(0x1e1f20);
pub const CARD: Color32 = hex(0x27282a);
pub const WELL: Color32 = hex(0x161718);
pub const LINE: Color32 = hex(0x3a3b3e);
pub const TEXT: Color32 = hex(0xf5eee2);
pub const MUTED: Color32 = hex(0xc1bbb1);
pub const QUIET: Color32 = hex(0x9a948b);
pub const ACCENT: Color32 = hex(0x98c5db);
pub const DANGER: Color32 = hex(0xf0a08c);

pub const COMMENT: Color32 = QUIET;
pub const STRING: Color32 = hex(0xd8bf7a);
pub const NUMBER: Color32 = hex(0x9fd0c0);
pub const WORD: Color32 = hex(0xc9a9d6);
pub const CALL: Color32 = hex(0xe9b48c);
pub const OPTION: Color32 = MUTED;

pub const SOUND: Color32 = hex(0x2d4a4a);
pub const SOUND_LINE: Color32 = hex(0x8fc0b8);

pub const RADIUS: u8 = 6;
/// The left and right edge that every panel shares.
pub const EDGE: i8 = 14;

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// The fill of a layer in the timeline tells what kind of layer it is.
pub fn fill(kind: &Kind) -> Color32 {
    match kind {
        Kind::Video { .. } | Kind::Image { .. } => hex(0x35576b),
        Kind::Text(_) => hex(0x634d70),
        Kind::Adjustment {} => hex(0x3e6250),
        Kind::Group { .. } => hex(0x55565b),
        _ => hex(0x6e5a3a),
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes, family) in [
        ("Instrument Sans", &include_bytes!("../../../assets/fonts/InstrumentSans.ttf")[..], FontFamily::Proportional),
        ("IBM Plex Mono", &include_bytes!("../../../assets/fonts/IBMPlexMono-Regular.ttf")[..], FontFamily::Monospace),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        fonts.families.entry(family).or_default().insert(0, name.into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Body, sans(14.0)),
            (TextStyle::Button, sans(14.0)),
            (TextStyle::Small, sans(12.5)),
            (TextStyle::Heading, sans(15.0)),
            (TextStyle::Monospace, mono(13.5)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size = vec2(30.0, 30.0);
        s.spacing.menu_margin = Margin::same(8);
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = PAGE;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = WELL;
        v.override_text_color = None;
        v.weak_text_color = Some(QUIET);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.28);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        v.error_fg_color = DANGER;
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(10);
        let w = &mut v.widgets;
        for (state, fill, line, ink) in [
            (&mut w.noninteractive, PAGE, LINE, TEXT),
            (&mut w.inactive, CARD, LINE, TEXT),
            (&mut w.hovered, hex(0x323336), hex(0x55565b), TEXT),
            (&mut w.active, hex(0x3a3b3e), ACCENT, TEXT),
            (&mut w.open, hex(0x323336), hex(0x55565b), TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, line);
            state.fg_stroke = Stroke::new(1.0, ink);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
    });
}
