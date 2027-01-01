//! Shared styling and compact editor controls.
use crate::engine::{BOLD, Histogram};
use eframe::egui::*;

pub const CANVAS: Color32 = rgb(15, 17, 21);
pub const PANEL: Color32 = rgb(28, 31, 37);
pub const RAIL: Color32 = rgb(24, 27, 32);
pub const LINE: Color32 = rgb(48, 52, 60);
pub const ACTIVE: Color32 = rgb(36, 64, 61);
pub const BUTTON: Color32 = rgb(43, 47, 55);
pub const TEXT: Color32 = rgb(237, 240, 245);
pub const SOFT: Color32 = rgb(182, 189, 201);
pub const MUTED: Color32 = rgb(145, 155, 171);
pub const GREEN: Color32 = rgb(119, 231, 196);
pub const INK: Color32 = rgb(14, 40, 34);
pub const UV: Rect = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install_fonts(ctx: &Context, name: &str) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "lato",
            include_bytes!("../assets/Lato-Regular.ttf").as_slice(),
        ),
        ("heavy", BOLD),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(bytes).into());
    }
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "lato".into());
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), vec!["heavy".into()]);
    fonts.font_data.insert(
        "icons".into(),
        egui_phosphor::Variant::Regular.font_data().into(),
    );
    fonts
        .families
        .insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
    fonts
        .font_data
        .insert("typeface".into(), crate::fonts::editor_data(name).into());
    fonts
        .families
        .insert(FontFamily::Name("type".into()), vec!["typeface".into()]);
    ctx.set_fonts(fonts);
}
pub fn setup(ctx: &Context) {
    install_fonts(ctx, crate::fonts::DEFAULT);
    let mut style = Style {
        visuals: Visuals::dark(),
        ..Default::default()
    };
    style.visuals.disabled_alpha = 1.;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.panel_fill = PANEL;
    style.visuals.window_fill = PANEL;
    style.visuals.window_stroke = Stroke::new(1_f32, LINE);
    style.visuals.window_corner_radius = CornerRadius::same(13);
    style.visuals.selection.bg_fill = ACTIVE;
    style.visuals.selection.stroke = Stroke::new(1_f32, GREEN);
    style.visuals.widgets.inactive.bg_fill = BUTTON;
    style.visuals.widgets.inactive.weak_bg_fill = BUTTON;
    style.visuals.widgets.active.bg_fill = ACTIVE;
    style.visuals.widgets.hovered.bg_fill = rgb(55, 60, 67);
    style.visuals.widgets.hovered.weak_bg_fill = rgb(55, 60, 67);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, GREEN);
    style.visuals.extreme_bg_color = CANVAS;
    style.spacing.item_spacing = vec2(8., 8.);
    style.spacing.interact_size.y = 29.;
    style.spacing.button_padding = vec2(10., 6.);
    style.text_styles.insert(TextStyle::Body, regular(14.));
    style.text_styles.insert(TextStyle::Button, bold(14.));
    style.text_styles.insert(TextStyle::Heading, bold(20.));
    ctx.set_style(style);
}

pub fn icon(p: &Painter, center: Pos2, text: &str, size: f32, color: Color32) {
    p.text(
        center,
        Align2::CENTER_CENTER,
        text,
        FontId::new(size, FontFamily::Name("icons".into())),
        color,
    );
}
pub fn label(p: &Painter, at: Pos2, text: &str, font: FontId, color: Color32) {
    p.text(at, Align2::LEFT_CENTER, text, font, color);
}
pub fn center(p: &Painter, at: Pos2, text: &str, font: FontId, color: Color32) {
    p.text(at, Align2::CENTER_CENTER, text, font, color);
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn line(p: &Painter, a: Pos2, b: Pos2) {
    p.line_segment([a, b], Stroke::new(1_f32, LINE));
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Ghost,
    Solid,
    Accent,
    Selected,
    Disabled,
}

pub fn action(ui: &Ui, r: Rect, glyph: &str, title: &str, kind: Kind) -> Response {
    let id = ui.id().with((glyph, title, r.left().round() as i32));
    let on = kind != Kind::Disabled;
    let mut res = ui.interact(r, id, if on { Sense::click() } else { Sense::hover() });
    if on {
        res = res.on_hover_cursor(CursorIcon::PointingHand);
    }
    let hover = on && (res.hovered() || res.has_focus());
    let (bg, fg) = match kind {
        Kind::Disabled => (Color32::TRANSPARENT, rgb(87, 94, 106)),
        Kind::Selected => (ACTIVE, GREEN),
        Kind::Accent => (if hover { rgb(153, 246, 216) } else { GREEN }, INK),
        Kind::Solid => (if hover { rgb(56, 62, 70) } else { BUTTON }, TEXT),
        Kind::Ghost => (
            if hover { BUTTON } else { Color32::TRANSPARENT },
            if hover { TEXT } else { SOFT },
        ),
    };
    let p = ui.painter();
    p.rect_filled(r, 7, bg);
    if title.is_empty() {
        icon(p, r.center(), glyph, 20., fg);
    } else if glyph.is_empty() {
        center(p, r.center(), title, bold(14.), fg);
    } else {
        let w = p.layout_no_wrap(title.into(), bold(14.), fg).size().x;
        let x = r.center().x - (w + 25.) / 2.;
        icon(p, pos2(x + 9., r.center().y), glyph, 19., fg);
        label(p, pos2(x + 25., r.center().y), title, bold(14.), fg);
    }
    res
}

pub fn wide(ui: &mut Ui, glyph: &str, title: &str, kind: Kind) -> bool {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 36.));
    action(ui, r, glyph, title, kind).clicked()
}

pub fn heading(ui: &mut Ui, glyph: &str, title: &str) {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 24.));
    icon(
        ui.painter(),
        r.left_center() + vec2(10., 0.),
        glyph,
        19.,
        GREEN,
    );
    label(
        ui.painter(),
        r.left_center() + vec2(29., 0.),
        title,
        bold(16.),
        TEXT,
    );
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).color(SOFT).size(14.)).wrap());
}

pub fn divider(ui: &mut Ui) {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), 9.));
    line(ui.painter(), r.left_center(), r.right_center());
}

pub fn slider(ui: &mut Ui, title: &str, v: &mut i16, min: i16, max: i16, default: i16) -> Response {
    let (id, r) = ui.allocate_space(vec2(ui.available_width(), 39.));
    let track = rect(r.left() + 6., r.bottom() - 10., r.width() - 12., 4.);
    let res = ui
        .interact(r, id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let range = min..=max;
    if res.double_clicked() {
        *v = default;
    } else if (res.is_pointer_button_down_on() || res.clicked())
        && let Some(pos) = res.interact_pointer_pos()
    {
        *v = remap_clamp(pos.x, track.x_range(), min as f32..=max as f32).round() as i16;
    }
    if res.has_focus() {
        ui.input(|i| {
            if i.key_pressed(Key::ArrowRight) {
                *v = (*v + 1).min(*range.end());
            }
            if i.key_pressed(Key::ArrowLeft) {
                *v = (*v - 1).max(min);
            }
        });
    }
    let p = ui.painter();
    let active = *v != default || res.hovered() || res.dragged();
    label(
        p,
        r.left_top() + vec2(0., 9.),
        title,
        regular(14.),
        if active { TEXT } else { SOFT },
    );
    let number = if min < 0 && *v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    };
    p.text(
        r.right_top() + vec2(0., 9.),
        Align2::RIGHT_CENTER,
        number,
        bold(13.),
        if active { GREEN } else { MUTED },
    );
    let x = remap_clamp(*v as f32, min as f32..=max as f32, track.x_range());
    let y = track.center().y;
    let colors = match title {
        "Warmth" => Some([rgb(105, 162, 243), rgb(255, 188, 107)]),
        "Tint" => Some([rgb(86, 206, 150), rgb(236, 128, 221)]),
        _ => None,
    };
    if let Some(colors) = colors {
        let mut mesh = Mesh::default();
        for (pt, col) in [
            (track.left_top(), colors[0]),
            (track.right_top(), colors[1]),
            (track.left_bottom(), colors[0]),
            (track.right_bottom(), colors[1]),
        ] {
            mesh.colored_vertex(pt, col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
    } else {
        p.rect_filled(track, 2, rgb(66, 72, 83));
        let start = if min < 0 {
            track.center().x
        } else {
            track.left()
        };
        p.line_segment([pos2(start, y), pos2(x, y)], Stroke::new(4_f32, GREEN));
    }
    p.circle_filled(pos2(x, y), 7., PANEL);
    p.circle_filled(
        pos2(x, y),
        if res.hovered() { 6. } else { 5.5 },
        if active { GREEN } else { TEXT },
    );
    res.on_hover_text("Double-click to reset")
}

pub fn plot(ui: &mut Ui, bins: &Histogram, height: f32) {
    let (_, r) = ui.allocate_space(vec2(ui.available_width(), height));
    let p = ui.painter();
    p.rect_filled(r, 7, rgb(18, 21, 26));
    let r = r.shrink(6.);
    for idx in 1..4 {
        let x = r.left() + r.width() * idx as f32 / 4.;
        line(p, pos2(x, r.top()), pos2(x, r.bottom()));
    }
    let peak = (*bins.iter().flatten().max().unwrap()).max(1) as f32;
    for (channel, c) in bins
        .iter()
        .zip([rgb(248, 100, 126), rgb(95, 220, 159), rgb(99, 157, 253)])
    {
        let mut mesh = Mesh::default();
        let mut edge = Vec::new();
        for (i, &n) in channel.iter().enumerate() {
            let x = r.left() + r.width() * i as f32 / 127.;
            let top = pos2(x, r.bottom() - r.height() * (n as f32 / peak).sqrt());
            edge.push(top);
            mesh.colored_vertex(top, c.gamma_multiply(0.48));
            mesh.colored_vertex(pos2(x, r.bottom()), c.gamma_multiply(0.23));
            if i > 0 {
                let k = (i * 2) as u32;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(Shape::mesh(mesh));
        p.add(Shape::line(edge, Stroke::new(1_f32, c.gamma_multiply(0.9))));
    }
}
