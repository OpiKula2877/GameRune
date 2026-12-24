//! Colours, type and shapes. Night-blue stone, with one warm light that means
//! "speaking" or "you are here".

use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak,
    Margin, Shadow, Stroke, Style, TextStyle, Theme, vec2,
};

pub const BASALT: Color32 = Color32::from_rgb(0x17, 0x1B, 0x24);
pub const SLATE: Color32 = Color32::from_rgb(0x26, 0x2C, 0x39);
/// Behind the chat and the start screen.
pub const FLOOR: Color32 = Color32::from_rgb(0x1E, 0x23, 0x2E);
pub const RAISED: Color32 = Color32::from_rgb(0x32, 0x3A, 0x4A);
pub const RAISED_MORE: Color32 = Color32::from_rgb(0x41, 0x4B, 0x5E);
/// Fields you write into on [`FLOOR`].
pub const WELL: Color32 = Color32::from_rgb(0x15, 0x19, 0x21);
pub const EDGE: Color32 = Color32::from_rgb(0x5D, 0x6A, 0x82);
pub const CHALK: Color32 = Color32::from_rgb(0xEF, 0xEA, 0xDD);
/// Message text, a little calmer than names.
pub const PAPER: Color32 = Color32::from_rgb(0xD8, 0xD6, 0xCD);
pub const LICHEN: Color32 = Color32::from_rgb(0xA3, 0xB2, 0xB0);
pub const AMBER: Color32 = Color32::from_rgb(0xF2, 0xB5, 0x44);
pub const ON_AMBER: Color32 = Color32::from_rgb(0x2A, 0x1C, 0x04);
pub const CINNABAR: Color32 = Color32::from_rgb(0xE0, 0x60, 0x4C);
/// Cinnabar as text needs more light to be readable.
pub const CINNABAR_TEXT: Color32 = Color32::from_rgb(0xF0, 0x86, 0x74);
pub const ON_CINNABAR: Color32 = Color32::from_rgb(0x1E, 0x0C, 0x09);

/// How much is struck off the corners of buttons.
pub const CUT: f32 = 5.0;

pub const TEXT: f32 = 15.5;
pub const SMALL: f32 = 13.5;

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Only for codes, commands and keys.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let files: [(&str, &'static [u8]); 3] = [
        (
            "next",
            include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
        ),
        (
            "next-bold",
            include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
        ),
        (
            "mono",
            include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Medium.ttf"),
        ),
    ];
    for (name, bytes) in files {
        let data = Arc::new(FontData::from_static(bytes));
        f.font_data.insert(name.into(), data);
    }
    for (name, bytes, scale) in [
        ("emoji", epaint_default_fonts::NOTO_EMOJI_REGULAR, 0.81),
        ("emoji-more", epaint_default_fonts::EMOJI_ICON, 0.9),
    ] {
        let data = FontData::from_static(bytes).tweak(FontTweak {
            scale,
            ..FontTweak::default()
        });
        f.font_data.insert(name.into(), Arc::new(data));
    }
    // The fonts that come with egui stay behind ours, for rare characters.
    let mut with = |family: FontFamily, name: &str| {
        let mut list = f.families[&FontFamily::Proportional].clone();
        list.retain(|n| !n.starts_with("next") && n != "mono");
        list.retain(|n| !n.starts_with("emoji"));
        list.insert(0, name.into());
        list.extend(["emoji".into(), "emoji-more".into()]);
        f.families.insert(family, list);
    };
    with(FontFamily::Name("bold".into()), "next-bold");
    with(FontFamily::Monospace, "mono");
    with(FontFamily::Proportional, "next");
    f
}

pub fn install(ctx: &Context, still: bool) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Dark);
    ctx.set_style_of(Theme::Dark, style(still));
}

/// `still` turns animations off.
fn style(still: bool) -> Style {
    let mut s = Style {
        text_styles: [
            (TextStyle::Heading, bold(28.0)),
            (TextStyle::Body, body(TEXT)),
            (TextStyle::Button, bold(15.0)),
            (TextStyle::Small, body(SMALL)),
            (TextStyle::Monospace, mono(14.5)),
        ]
        .into(),
        animation_time: if still { 0.0 } else { 0.12 },
        ..Style::default()
    };
    s.spacing.item_spacing = vec2(8.0, 8.0);
    s.spacing.button_padding = vec2(14.0, 8.0);
    s.spacing.interact_size.y = 36.0;
    s.spacing.menu_margin = Margin::same(12);
    s.spacing.combo_width = 320.0;
    s.spacing.slider_width = 180.0;
    s.spacing.icon_width = 20.0;
    s.spacing.icon_width_inner = 11.0;
    s.spacing.icon_spacing = 10.0;

    let v = &mut s.visuals;
    v.dark_mode = true;
    v.panel_fill = FLOOR;
    v.window_fill = SLATE;
    v.window_stroke = Stroke::new(1.0, RAISED_MORE);
    v.window_corner_radius = CornerRadius::same(3);
    v.menu_corner_radius = CornerRadius::same(3);
    let shadow = Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    (v.window_shadow, v.popup_shadow) = (shadow, shadow);
    v.extreme_bg_color = WELL;
    v.weak_text_color = Some(LICHEN);
    v.selection.bg_fill = Color32::from_rgb(0x5E, 0x4E, 0x2C);
    v.selection.stroke = Stroke::new(1.0, CHALK);
    v.text_cursor.stroke = Stroke::new(2.0, AMBER);
    v.slider_trailing_fill = true;
    // Our buttons have their own look for this.
    v.disabled_alpha = 1.0;

    let w = &mut v.widgets;
    for (state, fill, edge) in [
        (&mut w.noninteractive, SLATE, Stroke::new(1.0, RAISED)),
        (&mut w.inactive, RAISED, Stroke::NONE),
        (&mut w.hovered, RAISED_MORE, Stroke::NONE),
        // Also the look of whatever the keyboard is on.
        (&mut w.active, RAISED_MORE, Stroke::new(2.0, AMBER)),
        (&mut w.open, RAISED_MORE, Stroke::NONE),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = edge;
        state.fg_stroke = Stroke::new(1.5, CHALK);
        state.corner_radius = CornerRadius::same(3);
        state.expansion = 0.0;
    }
    // Empty radio buttons and check boxes have to stand out on every surface.
    w.inactive.bg_fill = EDGE;
    w.hovered.bg_fill = LICHEN;
    w.active.bg_fill = LICHEN;
    s
}
