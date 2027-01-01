//! Independent foreground and background colors, shared by the rail and inspector.
use super::*;
use std::f32::consts::TAU;

type Rgb = [u8; 3];
pub const PRESETS: [Rgb; 8] = [
    [255, 255, 255],
    [12, 15, 22],
    [255, 101, 98],
    [255, 181, 73],
    [255, 235, 99],
    [119, 231, 196],
    [101, 168, 255],
    [203, 144, 255],
];

#[derive(Clone, Copy, PartialEq)]
pub enum Slot {
    Foreground,
    Background,
}

impl Slot {
    fn title(self) -> &'static str {
        match self {
            Self::Foreground => "Foreground color",
            Self::Background => "Background color",
        }
    }
}

fn opaque([r, g, b]: Rgb) -> Rgba8 {
    [r, g, b, 255]
}
pub fn color([r, g, b, a]: Rgba8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn hex([r, g, b, a]: Rgba8) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}
fn parse_hex(input: &str) -> Option<Rgba8> {
    let input = input.trim();
    let digits = input.strip_prefix('#').unwrap_or(input);
    if !digits.bytes().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let width = match digits.len() {
        3 | 4 => 1,
        6 | 8 => 2,
        _ => return None,
    };
    let mut rgba = [255; 4];
    for (i, channel) in rgba.iter_mut().take(digits.len() / width).enumerate() {
        let value = u8::from_str_radix(&digits[i * width..(i + 1) * width], 16).ok()?;
        *channel = if width == 1 { value * 17 } else { value };
    }
    Some(rgba)
}

fn transparency_grid(p: &Painter, area: Rect) {
    checks(
        p,
        area,
        6.,
        Color32::from_gray(104),
        Color32::from_gray(177),
    );
}

fn preview(p: &Painter, area: Rect, value: Rgba8, border: Color32) {
    let radius = if value[3] < 255 {
        transparency_grid(p, area.shrink(0.5));
        2
    } else {
        4
    };
    p.rect_filled(area, radius, color(value));
    p.rect_stroke(area, radius, Stroke::new(1_f32, border), StrokeKind::Inside);
}

#[derive(Clone, Copy)]
struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}
impl Hsv {
    fn from_rgb(c: Rgb) -> Self {
        let (h, s, v) = ecolor::hsv_from_rgb(c.map(|n| n as f32 / 255.));
        Self { h, s, v }
    }
    fn rgb(self) -> Rgb {
        ecolor::rgb_from_hsv((self.h, self.s, self.v)).map(|n| (n * 255.).round() as u8)
    }
    fn point(self) -> Vec2 {
        Vec2::angled(self.h * TAU) * self.s
    }
    fn pick(&mut self, delta: Vec2) {
        self.s = delta.length().min(1.);
        if self.s > 0. {
            self.h = (delta.angle() / TAU).rem_euclid(1.);
        }
        // Starting from pure black, a hue pick should immediately show a color.
        if self.v == 0. {
            self.v = 1.;
        }
    }
}

fn wheel_image(side: usize) -> ColorImage {
    let mut image = ColorImage::filled([side, side], Color32::TRANSPARENT);
    let radius = side as f32 * 0.5;
    for y in 0..side {
        for x in 0..side {
            let d = (vec2(x as f32 + 0.5, y as f32 + 0.5) - Vec2::splat(radius)) / radius;
            let alpha = ((1. - d.length()) * radius + 0.5).clamp(0., 1.);
            if alpha > 0. {
                let mut hsv = Hsv {
                    h: 0.,
                    s: 0.,
                    v: 1.,
                };
                hsv.pick(d);
                let [r, g, b] = hsv.rgb();
                image[(x, y)] =
                    Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.).round() as u8);
            }
        }
    }
    image
}

struct Picker {
    slot: Slot,
    original: Rgba8,
    hsv: Hsv,
    alpha: u8,
    text: String,
    anchor: Pos2,
    drag_offset: Vec2,
}
impl Picker {
    fn new(slot: Slot, value: Rgba8, anchor: Pos2) -> Self {
        let [r, g, b, alpha] = value;
        Self {
            slot,
            original: value,
            hsv: Hsv::from_rgb([r, g, b]),
            alpha,
            text: hex(value),
            anchor,
            drag_offset: Vec2::ZERO,
        }
    }
    fn value(&self) -> Rgba8 {
        let [r, g, b] = self.hsv.rgb();
        [r, g, b, self.alpha]
    }
    fn set_channels(&mut self, [r, g, b, alpha]: Rgba8) {
        if [r, g, b] != self.hsv.rgb() {
            self.hsv = Hsv::from_rgb([r, g, b]);
        }
        self.alpha = alpha;
    }
    fn set_value(&mut self, value: Rgba8) {
        self.set_channels(value);
        self.text = hex(value);
    }
    fn disc(&mut self, ui: &Ui, bounds: Rect, texture: TextureId) {
        let c = bounds.center();
        let radius = bounds.width() * 0.5;
        let disc = ui
            .interact(
                bounds,
                ui.id().with("hue and saturation"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Crosshair);
        if let Some(pos) = drag_point(&disc)
            && ui
                .input(|i| i.pointer.press_origin())
                .unwrap_or(pos)
                .distance(c)
                <= radius + 1.
        {
            self.hsv.pick((pos - c) / radius);
            self.text = hex(self.value());
        }
        let p = ui.painter();
        // The disc always shows full brightness. The strip selects the value.
        p.image(texture, bounds, UV, Color32::WHITE);
        let cursor = c + self.hsv.point() * radius;
        p.circle_stroke(
            cursor,
            7.,
            Stroke::new(4_f32, Color32::from_black_alpha(190)),
        );
        p.circle_stroke(cursor, 7., Stroke::new(2_f32, Color32::WHITE));

        let strip = rect(
            bounds.right() + 19.,
            bounds.top() + 3.,
            17.,
            bounds.height() - 6.,
        );
        let bar = ui
            .interact(
                strip.expand(6.),
                ui.id().with("brightness"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeVertical)
            .on_hover_text("Brightness");
        if let Some(pos) = drag_point(&bar) {
            self.hsv.v = ((strip.bottom() - pos.y) / strip.height()).clamp(0., 1.);
            self.text = hex(self.value());
        }
        let top = color(opaque(Hsv { v: 1., ..self.hsv }.rgb()));
        let mut mesh = Mesh::default();
        mesh.colored_vertex(strip.left_top(), top);
        mesh.colored_vertex(strip.right_top(), top);
        mesh.colored_vertex(strip.left_bottom(), Color32::BLACK);
        mesh.colored_vertex(strip.right_bottom(), Color32::BLACK);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        let y = strip.bottom() - self.hsv.v * strip.height();
        let handle = Rect::from_center_size(pos2(strip.center().x, y), vec2(25., 7.));
        p.rect_filled(handle.expand(1.), 3, CANVAS);
        p.rect_filled(handle, 2, Color32::WHITE);
    }

    fn fields(&mut self, ui: &mut Ui, area: Rect) {
        let x = area.left();
        let y = area.top();
        let w = area.width();
        let p = ui.painter().clone();
        let mut picked = self.value();
        let sw = (w - 6.) / 2.;
        for (i, (name, value)) in [("Original", self.original), ("New", picked)]
            .into_iter()
            .enumerate()
        {
            let left = x + i as f32 * (sw + 6.);
            label(&p, pos2(left, y + 8.), name, regular(13.), SOFT);
            let r = rect(left, y + 22., sw, 41.);
            preview(&p, r, value, LINE);
            if i == 0
                && ui
                    .interact(r, ui.id().with("restore color"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Restore original")
                    .clicked()
            {
                self.set_value(value);
                picked = value;
            }
        }
        label(&p, pos2(x, y + 87.), "Hex", bold(14.), TEXT);
        let input = rect(x, y + 101., w - 39., 33.);
        let response = ui
            .put(
                input,
                TextEdit::singleline(&mut self.text)
                    .id_salt("color hex")
                    .font(FontId::monospace(15.))
                    .margin(Margin::symmetric(8, 6))
                    .char_limit(9)
                    .hint_text("#RRGGBBAA"),
            )
            .on_hover_text("Hex color · #RGB, #RGBA, #RRGGBB or #RRGGBBAA");
        if response.changed()
            && let Some(c) = parse_hex(&self.text)
        {
            self.set_channels(c);
            picked = c;
        }
        if parse_hex(&self.text).is_none() {
            p.rect_stroke(
                input.expand(1.),
                4,
                Stroke::new(1.5_f32, rgb(253, 109, 115)),
                StrokeKind::Outside,
            );
        }
        if action(
            ui,
            rect(area.right() - 32., y + 101., 32., 33.),
            ic::COPY,
            "",
            Kind::Solid,
        )
        .on_hover_text("Copy hex color")
        .clicked()
        {
            ui.ctx().copy_text(hex(picked));
        }
        let cell = (w - 18.) / 4.;
        let mut channels = picked;
        ui.scope(|ui| {
            ui.spacing_mut().button_padding.x = 3.;
            ui.spacing_mut().interact_size.x = cell;
            for (i, name) in ["R", "G", "B", "A"].into_iter().enumerate() {
                let left = x + i as f32 * (cell + 6.);
                center(&p, pos2(left + cell * 0.5, y + 161.), name, bold(13.), SOFT);
                let response = ui.put(
                    rect(left, y + 175., cell, 32.),
                    DragValue::new(&mut channels[i]).range(0..=255).speed(1.),
                );
                if i == 3 {
                    response.on_hover_text("Alpha · 0 is transparent, 255 is opaque");
                }
            }
        });
        if channels != picked {
            self.set_value(channels);
        }
    }

    fn alpha_slider(&mut self, ui: &Ui, area: Rect) {
        let track = area.shrink2(vec2(58., 0.));
        let bar = ui
            .interact(
                track.expand(6.),
                ui.id().with("alpha"),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text("Alpha · Double-click for full opacity");
        if bar.double_clicked() {
            self.alpha = 255;
            self.text = hex(self.value());
        } else if let Some(pos) = drag_point(&bar) {
            let fraction = remap_clamp(pos.x, track.x_range(), 0.0..=1.0);
            self.alpha = (fraction * 255.).round() as u8;
            self.text = hex(self.value());
        }
        let p = ui.painter();
        let fraction = self.alpha as f32 / 255.;
        label(p, area.left_center(), "Alpha", bold(14.), TEXT);
        p.text(
            area.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.0}%", fraction * 100.),
            bold(14.),
            TEXT,
        );
        transparency_grid(p, track);
        let mut mesh = Mesh::default();
        let solid = color(opaque(self.hsv.rgb()));
        mesh.colored_vertex(track.left_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(track.left_bottom(), Color32::TRANSPARENT);
        mesh.colored_vertex(track.right_top(), solid);
        mesh.colored_vertex(track.right_bottom(), solid);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        p.add(Shape::mesh(mesh));
        let x = track.left() + fraction * track.width();
        let handle = Rect::from_center_size(pos2(x, track.center().y), vec2(7., 26.));
        p.rect_filled(handle.expand(1.), 3, CANVAS);
        p.rect_filled(handle, 2, Color32::WHITE);
    }
}

fn drag_point(response: &Response) -> Option<Pos2> {
    if response.clicked_by(PointerButton::Primary)
        || response.drag_stopped_by(PointerButton::Primary)
        || (response.is_pointer_button_down_on()
            && response.ctx.input(|i| i.pointer.primary_down()))
    {
        response.interact_pointer_pos()
    } else {
        None
    }
}

pub struct Palette {
    open: Option<Picker>,
    wheel: Option<TextureHandle>,
    recent: [Rgba8; 8],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            open: None,
            wheel: None,
            recent: PRESETS.map(opaque),
        }
    }
}
impl Palette {
    pub fn active(&self) -> bool {
        self.open.is_some()
    }
    fn start(&mut self, slot: Slot, value: Rgba8, anchor: Pos2) {
        self.open = Some(Picker::new(slot, value, anchor));
    }
    pub fn button(&mut self, ui: &mut Ui, slot: Slot, value: Rgba8) {
        let (_, area) = ui.allocate_space(vec2(40., 28.));
        if swatch(ui, area, slot, value) {
            self.start(slot, value, area.left_center() - vec2(493., 288.));
        }
    }
    fn remember(&mut self, c: Rgba8) {
        let end = self
            .recent
            .iter()
            .position(|&x| x == c)
            .unwrap_or(self.recent.len() - 1);
        self.recent[..=end].rotate_right(1);
        self.recent[0] = c;
    }
}

fn swatch(ui: &Ui, area: Rect, slot: Slot, value: Rgba8) -> bool {
    let response = ui
        .interact(area, ui.id().with(slot.title()), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{}   ·   {}", slot.title(), hex(value)));
    let p = ui.painter();
    preview(p, area, value, MUTED);
    if response.hovered() {
        p.rect_stroke(
            area.expand(1.),
            5,
            Stroke::new(2_f32, GREEN),
            StrokeKind::Inside,
        );
    }
    response.clicked_by(PointerButton::Primary)
}

impl Editor {
    pub fn swap_colors(&mut self) {
        std::mem::swap(&mut self.color, &mut self.studio.secondary);
    }
    pub fn reset_colors(&mut self) {
        self.color = opaque([0; 3]);
        self.studio.secondary = [255; 4];
    }
    pub fn color_controls(&mut self, ui: &Ui, rail: Rect, y: f32) {
        let x = rail.left();
        let p = ui.painter();
        line(p, pos2(x + 14., y - 7.), pos2(x + 76., y - 7.));
        let anchor = pos2(rail.right() + 9., y - 165.);
        let back = rect(x + 36., y + 23., 32., 32.);
        let front = rect(x + 17., y + 4., 32., 32.);
        // The last widget wins on the overlap, just as the front square does visually.
        if swatch(ui, back, Slot::Background, self.studio.secondary) {
            self.palette
                .start(Slot::Background, self.studio.secondary, anchor);
        }
        p.rect_filled(front.expand(2.), 5, RAIL);
        if swatch(ui, front, Slot::Foreground, self.color) {
            self.palette.start(Slot::Foreground, self.color, anchor);
        }
        let swap = rect(x + 52., y, 23., 21.);
        let res = ui
            .interact(swap, ui.id().with("swap colors"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Swap colors   ·   X");
        icon(
            p,
            swap.center(),
            ic::ARROWS_LEFT_RIGHT,
            16.,
            if res.hovered() { GREEN } else { SOFT },
        );
        if res.clicked() {
            self.swap_colors();
        }
        let defaults = rect(x + 13., y + 38., 21., 20.);
        let res = ui
            .interact(defaults, ui.id().with("default colors"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Black and white   ·   D");
        for (i, c) in [Color32::WHITE, Color32::BLACK].into_iter().enumerate() {
            let a = Rect::from_center_size(
                defaults.center() + Vec2::splat(if i == 0 { 2.5 } else { -2.5 }),
                Vec2::splat(10.),
            );
            p.rect_filled(a, 1, c);
            p.rect_stroke(
                a,
                1,
                Stroke::new(1_f32, if res.hovered() { GREEN } else { MUTED }),
                StrokeKind::Inside,
            );
        }
        if res.clicked() {
            self.reset_colors();
        }
    }
    pub fn cancel_palette(&mut self) {
        if let Some(picker) = self.palette.open.take() {
            match picker.slot {
                Slot::Foreground => self.color = picker.original,
                Slot::Background => self.studio.secondary = picker.original,
            }
        }
    }
    pub fn show_palette(&mut self, ctx: &Context) {
        let Some(mut picker) = self.palette.open.take() else {
            return;
        };
        let tex = self
            .palette
            .wheel
            .get_or_insert_with(|| {
                ctx.load_texture("hue wheel", wheel_image(464), TextureOptions::LINEAR)
            })
            .id();
        let id = Id::new("color wheel");
        let screen = ctx.content_rect().shrink(10.);
        let pos = picker
            .anchor
            .min(screen.max - vec2(486., 422.))
            .max(screen.min);
        let area = Area::new(id)
            .kind(UiKind::Modal)
            .sense(Sense::hover())
            .fixed_pos(pos)
            .order(Order::Foreground);
        let frame = Frame::popup(&ctx.style())
            .fill(PANEL)
            .inner_margin(19)
            .corner_radius(12)
            .stroke(Stroke::new(1_f32, LINE));
        let mut accept = false;
        let mut cancel = false;
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(Color32::TRANSPARENT)
            .frame(frame)
            .show(ctx, |ui| {
                let (_, r) = ui.allocate_space(vec2(440., 380.));
                let p = ui.painter().clone();
                let x = r.left();
                let y = r.top();
                let header = ui
                    .interact(
                        rect(x, y - 5., r.width() - 38., 32.),
                        id.with("move picker"),
                        Sense::drag(),
                    )
                    .on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text("Drag to move the color picker");
                if let Some(pointer) = drag_point(&header) {
                    if header.drag_started() {
                        picker.drag_offset =
                            ctx.input(|i| i.pointer.press_origin()).unwrap_or(pointer) - pos;
                    }
                    picker.anchor = pointer - picker.drag_offset;
                    ctx.set_cursor_icon(CursorIcon::Grabbing);
                    ctx.request_repaint();
                }
                icon(&p, pos2(x + 10., y + 11.), ic::PALETTE, 21., GREEN);
                label(
                    &p,
                    pos2(x + 29., y + 11.),
                    picker.slot.title(),
                    bold(19.),
                    TEXT,
                );
                cancel = action(
                    ui,
                    rect(r.right() - 26., y - 3., 28., 28.),
                    ic::X,
                    "",
                    Kind::Ghost,
                )
                .clicked();
                picker.disc(ui, rect(x + 4., y + 44., 212., 212.), tex);
                picker.fields(ui, rect(x + 278., y + 44., 162., 212.));
                picker.alpha_slider(ui, rect(x, y + 279., r.width(), 18.));
                line(&p, pos2(x, y + 323.), pos2(r.right(), y + 323.));
                for (i, &c) in self.palette.recent.iter().enumerate() {
                    let pt = pos2(x + 11. + i as f32 * 28., y + 360.);
                    let response = ui
                        .interact(
                            Rect::from_center_size(pt, Vec2::splat(25.)),
                            id.with(i),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(hex(c));
                    if c[3] < 255 {
                        // Show translucent recents against both tones of the grid.
                        for (offset, gray) in [(-5., 104), (5., 177)] {
                            let half =
                                Rect::from_center_size(pt + vec2(offset, 0.), vec2(10., 20.));
                            p.with_clip_rect(half)
                                .circle_filled(pt, 10., Color32::from_gray(gray));
                        }
                    }
                    p.circle_filled(pt, 10., color(c));
                    p.circle_stroke(pt, 10., Stroke::new(1_f32, LINE));
                    if response.hovered() {
                        p.circle_stroke(pt, 12., Stroke::new(1.5_f32, GREEN));
                    }
                    if response.clicked() {
                        picker.set_value(c);
                    }
                }
                cancel |= action(
                    ui,
                    rect(r.right() - 192., y + 342., 87., 36.),
                    "",
                    "Cancel",
                    Kind::Solid,
                )
                .clicked();
                let valid = parse_hex(&picker.text).is_some();
                accept = (action(
                    ui,
                    rect(r.right() - 96., y + 342., 96., 36.),
                    ic::CHECK,
                    "Apply",
                    if valid { Kind::Accent } else { Kind::Disabled },
                )
                .clicked()
                    || ui.input(|i| i.key_pressed(Key::Enter)))
                    && valid;
            });
        cancel |= modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape));
        let target = match picker.slot {
            Slot::Foreground => &mut self.color,
            Slot::Background => &mut self.studio.secondary,
        };
        let selected = if cancel {
            picker.original
        } else {
            picker.value()
        };
        if *target != selected {
            *target = selected;
            ctx.request_repaint();
        }
        if accept && !cancel {
            self.palette.remember(selected);
        }
        if !accept && !cancel {
            self.palette.open = Some(picker);
        } else {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_round_trips_without_losing_transparent_rgb_or_hue() {
        assert_eq!(parse_hex("#0aF8"), Some([0, 170, 255, 136]));
        assert_eq!(parse_hex("34bb7D00"), Some([52, 187, 125, 0]));
        let mut picker = Picker::new(Slot::Background, [52, 187, 125, 0], Pos2::ZERO);
        assert_eq!(picker.text, "#34BB7D00");
        for alpha in 0..=255 {
            let expected = [52, 187, 125, alpha];
            picker.set_value(expected);
            assert_eq!(parse_hex(&picker.text), Some(expected));
            assert_eq!(picker.value(), expected);
        }
        picker.hsv.v = 0.;
        let hue = picker.hsv.h;
        picker.set_value([0, 0, 0, 72]);
        assert_eq!(picker.hsv.h, hue);
        picker.hsv.pick(vec2(1., 0.));
        assert_eq!(picker.value(), [255, 0, 0, 72]);
    }

    #[test]
    fn swapping_canceling_and_recalling_include_alpha() {
        let ctx = Context::default();
        setup(&ctx);
        let mut editor = Editor::new(&ctx, None);
        let front = [231, 89, 156, 0];
        let back = [231, 89, 156, 141];
        editor.color = front;
        editor.studio.secondary = back;
        editor.swap_colors();
        assert_eq!((editor.color, editor.studio.secondary), (back, front));
        editor.palette.start(Slot::Foreground, back, Pos2::ZERO);
        editor.color[3] = 222;
        editor.cancel_palette();
        assert_eq!(editor.color, back);
        editor.palette.remember(front);
        editor.palette.remember(back);
        assert_eq!(&editor.palette.recent[..2], &[back, front]);
        editor.reset_colors();
        assert_eq!(editor.color, [0, 0, 0, 255]);
        assert_eq!(editor.studio.secondary, [255; 4]);
    }

    #[test]
    fn hex_and_wheel_keep_exact_rgb_channels() {
        assert_eq!(parse_hex(" #0aF "), Some([0, 170, 255, 255]));
        assert_eq!(parse_hex("34bb7D"), Some([52, 187, 125, 255]));
        for invalid in ["", "#FF", "GG55BB", "##abc", "1234567", "🌕"] {
            assert_eq!(parse_hex(invalid), None);
        }
        for c in PRESETS.into_iter().chain([
            [0, 0, 0],
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [8, 8, 8],
            [23, 27, 39],
        ]) {
            assert_eq!(parse_hex(&hex(opaque(c))), Some(opaque(c)));
            let hsv = Hsv::from_rgb(c);
            assert_eq!(hsv.rgb(), c);
            if hsv.v > 0. {
                let mut picked = hsv;
                picked.pick(hsv.point());
                assert_eq!(picked.rgb(), c);
            }
        }
    }

    #[test]
    fn wheel_clamps_drag_and_uses_brightness_after_a_pick() {
        let mut hsv = Hsv::from_rgb([0; 3]);
        hsv.pick(vec2(2., 0.));
        assert_eq!(hsv.rgb(), [255, 0, 0]);
        hsv.v = 0.5;
        hsv.pick(vec2(-1., 0.));
        assert_eq!(hsv.rgb(), [0, 128, 128]);
        hsv.pick(Vec2::ZERO);
        assert_eq!(hsv.rgb(), [128; 3]);
    }

    #[test]
    fn overlapping_squares_open_separate_pickers_without_swapping() {
        let ctx = Context::default();
        setup(&ctx);
        let mut editor = Editor::new(&ctx, None);
        let original = (editor.color, editor.studio.secondary);
        let render = |editor: &mut Editor, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(rect(0., 0., 880., 600.)),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        editor.color_controls(ui, rect(0., 0., 92., 600.), 100.);
                    });
                },
            );
        };
        render(&mut editor, vec![]);
        for (pos, slot) in [
            (pos2(27., 112.), Slot::Foreground),
            (pos2(43., 130.), Slot::Foreground),
            (pos2(60., 144.), Slot::Background),
        ] {
            let event = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            render(&mut editor, vec![Event::PointerMoved(pos), event(true)]);
            render(&mut editor, vec![event(false)]);
            assert!(editor.palette.open.as_ref().is_some_and(|p| p.slot == slot));
            assert_eq!((editor.color, editor.studio.secondary), original);
            editor.cancel_palette();
        }
    }
}
