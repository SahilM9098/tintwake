use super::*;

#[derive(Default)]
pub struct View {
    pub zoom: Option<f32>,
    pub pan: Vec2,
}
impl View {
    fn change(&mut self, old: f32, new: f32, anchor: Vec2) {
        let z = new.clamp(0.001, 50.);
        self.pan = anchor - (anchor - self.pan) * (z / old);
        self.zoom = Some(z);
    }
}

pub struct Detail {
    key: ([u32; 4], Grade, bool),
    tex: TextureHandle,
}

pub struct Caption {
    pub img: RgbaImage,
    tex: TextureHandle,
    text: String,
    size: i16,
    color: [u8; 3],
}
impl Caption {
    pub fn origin(&self, pt: [f32; 2], (w, h): (u32, u32)) -> (i64, i64) {
        (
            (pt[0] * w as f32 - self.img.width() as f32 / 2.).round() as i64,
            (pt[1] * h as f32 - self.img.height() as f32 / 2.).round() as i64,
        )
    }
}

fn corners(r: Rect) -> [Pos2; 4] {
    [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}
fn to_image(r: Rect, pos: Pos2) -> Pos2 {
    ((pos - r.min) / r.size()).to_pos2()
}
fn from_image(r: Rect, pos: Pos2) -> Pos2 {
    r.min + pos.to_vec2() * r.size()
}

enum Drag {
    Move(Pos2),
    Corner(Pos2),
}
pub struct Crop {
    area: Rect,
    ratio: f32,
    pub preset: &'static str,
    drag: Option<Drag>,
}
impl Default for Crop {
    fn default() -> Self {
        Self {
            area: UV.shrink(0.08),
            ratio: 0.,
            preset: "Free",
            drag: None,
        }
    }
}
impl Crop {
    pub fn set(&mut self, name: &'static str, ratio: f32, (w, h): (u32, u32)) {
        self.ratio = ratio * h as f32 / w as f32;
        self.preset = name;
        let size = if ratio > 0. {
            vec2(self.ratio.min(1.), (1. / self.ratio).min(1.))
        } else {
            Vec2::splat(0.84)
        };
        self.area = Rect::from_center_size(UV.center(), size);
    }
    pub fn selection(&self, (w, h): (u32, u32)) -> (u32, u32, u32, u32) {
        let low = |m: f32, n: u32| ((m * n as f32).round() as u32).min(n - 1);
        let high = |m: f32, n: u32, start: u32| ((m * n as f32).round() as u32).clamp(start + 1, n);
        let x = low(self.area.left(), w);
        let y = low(self.area.top(), h);
        (
            x,
            y,
            high(self.area.right(), w, x) - x,
            high(self.area.bottom(), h, y) - y,
        )
    }
    fn begin(&mut self, img: Rect, pt: Pos2) {
        let p = to_image(img, pt);
        let points = corners(self.area);
        if let Some(i) = points
            .iter()
            .position(|&q| from_image(img, q).distance(pt) < 18.)
        {
            self.drag = Some(Drag::Corner(points[(i + 2) % 4]));
        } else if self.area.contains(p) {
            self.drag = Some(Drag::Move((p - self.area.min).to_pos2()));
        } else {
            self.drag = Some(Drag::Corner(UV.clamp(p)));
        }
    }
    fn update(&mut self, pos: Pos2) {
        match self.drag {
            Some(Drag::Move(offset)) => {
                let top = (pos - offset.to_vec2()).clamp(Pos2::ZERO, UV.max - self.area.size());
                self.area = Rect::from_min_size(top, self.area.size());
            }
            Some(Drag::Corner(anchor)) => {
                let mut v = UV.clamp(pos) - anchor;
                if self.ratio > 0. {
                    let len = v.x.abs().min(v.y.abs() * self.ratio);
                    v = vec2(v.x.signum() * len, v.y.signum() * len / self.ratio);
                }
                if v.x.abs() > 0.00001 && v.y.abs() > 0.00001 {
                    self.area = Rect::from_two_pos(anchor, anchor + v);
                }
            }
            None => {}
        }
    }
    fn paint(&self, p: &Painter, img: Rect) {
        let crop = Rect::from_min_max(
            from_image(img, self.area.min),
            from_image(img, self.area.max),
        );
        let fill = Color32::from_black_alpha(155);
        for r in [
            Rect::from_min_max(img.min, pos2(img.right(), crop.top())),
            Rect::from_min_max(pos2(img.left(), crop.bottom()), img.max),
            Rect::from_min_max(pos2(img.left(), crop.top()), crop.left_bottom()),
            Rect::from_min_max(crop.right_top(), pos2(img.right(), crop.bottom())),
        ] {
            p.rect_filled(r, 0, fill);
        }
        p.rect_stroke(crop, 0, Stroke::new(1.5_f32, TEXT), StrokeKind::Middle);
        for i in 1..3 {
            let d = crop.size() * i as f32 / 3.;
            let stroke = Stroke::new(1_f32, Color32::from_white_alpha(150));
            let start = crop.min + vec2(d.x, 0.);
            p.line_segment([start, start + vec2(0., crop.height())], stroke);
            let start = crop.min + vec2(0., d.y);
            p.line_segment([start, start + vec2(crop.width(), 0.)], stroke);
        }
        for v in corners(crop) {
            p.circle_filled(v, 6., TEXT);
            p.circle_stroke(v, 6., Stroke::new(1_f32, Color32::from_black_alpha(120)));
        }
    }
}

fn checkerboard(p: &Painter, r: Rect) {
    let r = r.intersect(p.clip_rect());
    let mut mesh = Mesh::default();
    p.rect_filled(r, 0, rgb(64, 68, 73));
    let cell = 13.;
    for y in 0..(r.height() / cell).ceil() as i32 {
        for x in (y % 2..(r.width() / cell).ceil() as i32).step_by(2) {
            let square = rect(
                r.left() + x as f32 * cell,
                r.top() + y as f32 * cell,
                cell,
                cell,
            );
            mesh.add_colored_rect(square.intersect(r), rgb(87, 91, 96));
        }
    }
    p.add(Shape::mesh(mesh));
}

impl Editor {
    pub fn sync_caption(&mut self, ctx: &Context) {
        if self.overlay.as_ref().is_some_and(|o| {
            o.text == self.text && o.color == self.color && o.size == self.text_size
        }) {
            return;
        }
        self.overlay = engine::caption(&self.text, self.text_size as f32, self.color).map(|img| {
            let tex = texture(ctx, &img, "caption");
            Caption {
                img,
                tex,
                text: self.text.clone(),
                color: self.color,
                size: self.text_size,
            }
        });
    }

    fn status(&mut self, ui: &Ui, r: Rect, scale: f32, dims: (u32, u32)) {
        let p = ui.painter();
        let y = r.center().y;
        icon(p, pos2(r.left() + 24., y), ic::IMAGE, 17., MUTED);
        label(
            p,
            pos2(r.left() + 40., y),
            &format!("{} × {} px", dims.0, dims.1),
            regular(13.),
            SOFT,
        );
        let cx = r.center().x + if r.width() < 540. { 35. } else { 0. };
        let ppp = ui.ctx().pixels_per_point();
        let zoom = format!("{:.0}%", scale * ppp * 100.);
        for (s, glyph) in [(-1., ic::MINUS), (1., ic::PLUS)] {
            if action(
                ui,
                rect(cx + s * 55. - 14., y - 14., 28., 28.),
                glyph,
                "",
                Kind::Ghost,
            )
            .clicked()
            {
                self.view.change(scale, scale * 1.25f32.powf(s), Vec2::ZERO);
            }
        }
        if action(
            ui,
            rect(cx - 27., y - 14., 54., 28.),
            "",
            &zoom,
            Kind::Ghost,
        )
        .on_hover_text("Actual pixels  ·  1")
        .clicked()
        {
            self.view.zoom = Some(1. / ppp);
            self.view.pan = Vec2::ZERO;
        }
        if action(
            ui,
            rect(r.right() - 85., y - 14., 70., 28.),
            ic::CORNERS_OUT,
            "Fit",
            Kind::Ghost,
        )
        .on_hover_text("Fit image  ·  0")
        .clicked()
        {
            self.view = View::default();
        }
    }

    pub fn workspace(&mut self, ui: &mut Ui, work: Rect) {
        let status = rect(work.left(), work.bottom() - 43., work.width(), 43.);
        let viewport = Rect::from_min_max(work.min, status.right_top());
        let (w, h) = self.doc.current().pixels.dimensions();
        let size = vec2(w as f32, h as f32);
        let fit = ((viewport.size() - vec2(48., 40.)) / size).min_elem();
        let scale = self.view.zoom.unwrap_or(fit);
        self.status(ui, status, scale, (w, h));
        let scale = self.view.zoom.unwrap_or(fit);
        let bound = ((size * scale - viewport.size()) / 2.).max(Vec2::ZERO);
        self.view.pan = self.view.pan.clamp(-bound, bound);
        let mut img = Rect::from_center_size(viewport.center() + self.view.pan, size * scale);
        let p = ui.painter().with_clip_rect(viewport);
        let target = ui.interact(viewport, ui.id().with("canvas"), Sense::click_and_drag());
        if self.compare {
            let src = &self.doc.original;
            let original_size = vec2(src.width() as f32, src.height() as f32);
            if src.dimensions() != (w, h) {
                img = Rect::from_center_size(
                    viewport.center(),
                    original_size * ((viewport.size() - vec2(48., 40.)) / original_size).min_elem(),
                );
            }
            checkerboard(&p, img);
            self.paint_photo(&p, img);
            let badge =
                Rect::from_center_size(viewport.center_top() + vec2(0., 42.), vec2(92., 29.));
            p.rect_filled(badge, 6, Color32::from_black_alpha(196));
            center(&p, badge.center(), "Original", bold(14.), TEXT);
            return;
        }
        checkerboard(&p, img);
        self.paint_photo(&p, img);
        self.studio.force = if self.studio.use_force {
            ui.input(|i| {
                i.events
                    .iter()
                    .rev()
                    .find_map(|e| match e {
                        Event::Touch { force: Some(v), .. } => Some(v.clamp(0.05, 1.)),
                        _ => None,
                    })
                    .unwrap_or(if i.pointer.primary_down() {
                        self.studio.force
                    } else {
                        1.
                    })
            })
        } else {
            1.
        };
        let pos = ui.input(|i| i.pointer.interact_pos());
        if target.hovered()
            && let Some(pt) = pos
        {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0. {
                let factor = (wheel * 0.0035).exp();
                self.view.change(
                    scale,
                    (scale * factor).max(fit.min(1.) * 0.5),
                    pt - viewport.center(),
                );
            }
            let cursor = match self.tool {
                Tool::Draw | Tool::Erase | Tool::Crop => CursorIcon::Crosshair,
                Tool::Move => CursorIcon::Move,
                Tool::Hand => CursorIcon::Grab,
                Tool::Select
                | Tool::Fill
                | Tool::Pick
                | Tool::Gradient
                | Tool::Shape
                | Tool::Wand
                | Tool::Lasso
                | Tool::Clone
                | Tool::Heal => CursorIcon::Crosshair,
                Tool::Text => CursorIcon::Text,
                _ if bound != Vec2::ZERO => CursorIcon::Grab,
                _ => CursorIcon::Default,
            };
            ui.ctx().set_cursor_icon(cursor);
        }
        let pan = target.dragged_by(PointerButton::Middle)
            || target.dragged_by(PointerButton::Secondary)
            || (target.dragged()
                && matches!(
                    self.tool,
                    Tool::Adjust | Tool::Resize | Tool::History | Tool::Hand
                ));
        if pan {
            self.view.pan += target.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        let start = target.drag_started_by(PointerButton::Primary);
        let dragging = target.dragged_by(PointerButton::Primary);
        let clicked = target.clicked_by(PointerButton::Primary);
        let origin = ui.input(|i| i.pointer.press_origin()).or(pos);
        if let Some(pt) = pos {
            let normalized = to_image(img, img.clamp(pt));
            let initial = origin.unwrap_or(pt);
            match self.tool {
                Tool::Crop => {
                    if start && img.expand(14.).contains(initial) {
                        self.crop.begin(img, initial);
                    }
                    if dragging {
                        self.crop.update(normalized);
                    }
                    if !dragging {
                        self.crop.drag = None;
                    }
                }
                Tool::Text => {
                    if (clicked || dragging) && img.contains(initial) {
                        self.text_pos = [normalized.x, normalized.y];
                    }
                }
                Tool::Move => {
                    if start && img.contains(initial) && self.writable() {
                        self.studio.start_offset = Some(self.doc.stack().selected().props.offset);
                    }
                    if dragging && let Some(offset) = self.studio.start_offset {
                        let delta = (pt - initial) / scale;
                        let mut stack = self.doc.stack().clone();
                        let next = [
                            (offset[0] + delta.x.round() as i32).clamp(-(w as i32), w as i32),
                            (offset[1] + delta.y.round() as i32).clamp(-(h as i32), h as i32),
                        ];
                        if next != stack.selected().props.offset {
                            stack.selected_mut().props.offset = next;
                            self.doc.commit(stack, "Move layer", !start);
                            ui.ctx().request_repaint();
                        }
                    }
                    if !dragging {
                        self.studio.start_offset = None;
                    }
                }
                Tool::Hand | Tool::Adjust | Tool::Resize | Tool::History => {}
                _ => {
                    let to_px =
                        |pt: Pos2| <[f32; 2]>::from(to_image(img, img.clamp(pt)).to_vec2() * size);
                    let sample_tool = matches!(self.tool, Tool::Clone | Tool::Heal);
                    let brush = matches!(
                        self.tool,
                        Tool::Draw | Tool::Erase | Tool::Clone | Tool::Heal
                    );
                    let alt = ui.input(|i| i.modifiers.alt);
                    if (start || clicked) && img.contains(initial) {
                        let pt = to_px(initial);
                        if sample_tool && (alt || self.studio.sample.is_none()) {
                            self.studio.sample = Some(pt);
                            self.toast("Source sampled. Paint on the target area.");
                        } else if self.tool == Tool::Pick || (alt && self.tool == Tool::Draw) {
                            let px = self.doc.current().pixels
                                [((pt[0] as u32).min(w - 1), (pt[1] as u32).min(h - 1))];
                            self.color = [px[0], px[1], px[2]];
                            if self.tool == Tool::Pick {
                                self.choose_tool(Tool::Draw);
                            }
                        } else {
                            self.stroke = vec![pt];
                            self.studio.pressure = vec![self.studio.force];
                        }
                    }
                    if (dragging || target.drag_stopped_by(PointerButton::Primary))
                        && !self.stroke.is_empty()
                        && self.stroke.last() != Some(&to_px(pt))
                    {
                        self.stroke.push(to_px(pt));
                        self.studio.pressure.push(self.studio.force);
                    }
                    if target.hovered() && img.contains(pt) && brush {
                        let rad = self.brush_size as f32 * scale / 2.;
                        p.circle_stroke(pt, rad, Stroke::new(3_f32, Color32::BLACK));
                        p.circle_stroke(pt, rad, Stroke::new(1_f32, Color32::WHITE));
                    }
                    if sample_tool && let Some([x, y]) = self.studio.sample {
                        let origin = img.min + vec2(x, y) * scale;
                        let shift = self
                            .stroke
                            .first()
                            .map_or(Vec2::ZERO, |a| pt - img.min - vec2(a[0], a[1]) * scale);
                        p.circle_stroke(origin + shift, 9., Stroke::new(2_f32, GREEN));
                        p.circle_filled(origin + shift, 2., GREEN);
                    }
                }
            }
        }
        if let Some((_, tex)) = &self.studio.selection {
            p.image(tex.id(), img, UV, Color32::WHITE);
        }
        if self.tool == Tool::Crop {
            self.crop.paint(&p, img);
        }
        let inside = p.with_clip_rect(img.intersect(viewport));
        if self.tool == Tool::Text
            && let Some(mark) = &self.overlay
        {
            let (x, y) = mark.origin(self.text_pos, (w, h));
            let at = img.min + vec2(x as f32, y as f32) * scale;
            inside.image(
                mark.tex.id(),
                Rect::from_min_size(
                    at,
                    vec2(mark.img.width() as f32, mark.img.height() as f32) * scale,
                ),
                UV,
                Color32::WHITE,
            );
        }
        if !self.stroke.is_empty() {
            let pts: Vec<_> = self
                .stroke
                .iter()
                .map(|a| img.min + vec2(a[0], a[1]) * scale)
                .collect();
            let a = pts[0];
            let b = *pts.last().unwrap();
            let outline = Stroke::new(1.7_f32, GREEN);
            match self.tool {
                Tool::Shape | Tool::Select => {
                    let r = Rect::from_two_pos(a, b);
                    if self.studio.ellipse {
                        inside.add(Shape::ellipse_stroke(r.center(), r.size() * 0.5, outline));
                    } else {
                        inside.rect_stroke(r, 0, outline, StrokeKind::Inside);
                    }
                }
                Tool::Lasso => {
                    inside.add(Shape::line(pts, outline));
                }
                Tool::Gradient => {
                    inside.line_segment([a, b], outline);
                    inside.circle_filled(a, 4., TEXT);
                    inside.circle_filled(b, 4., GREEN);
                }
                Tool::Draw | Tool::Erase | Tool::Clone | Tool::Heal => {
                    let color = if self.tool == Tool::Erase || self.studio.mask {
                        Color32::GRAY
                    } else if self.tool == Tool::Draw {
                        rgb(self.color[0], self.color[1], self.color[2])
                    } else {
                        GREEN.gamma_multiply(0.45)
                    };
                    let color = color.gamma_multiply(self.studio.opacity as f32 * 0.01);
                    let width = self.brush_size as f32 * scale;
                    for (i, pt) in pts.iter().enumerate() {
                        let d = self.studio.pressure.get(i).copied().unwrap_or(1.) * width;
                        if i > 0 {
                            inside.line_segment([pts[i - 1], *pt], Stroke::new(d, color));
                        }
                        inside.circle_filled(*pt, d * 0.5, color);
                    }
                }
                _ => {}
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.finish_mark(ui.ctx());
            }
        }
    }
    fn paint_photo(&mut self, p: &Painter, img: Rect) {
        let ctx = p.ctx();
        let (source, grade) = if self.compare {
            (&self.doc.original, Grade::default())
        } else {
            (&self.preview.source, self.preview.grade)
        };
        let (w, h) = source.dimensions();
        let scale = img.width() / w as f32;
        let pixel_scale = scale * ctx.pixels_per_point();
        // Cache just the visible source pixels for close inspection on large photos.
        if w.max(h) > 2200 && pixel_scale >= 0.75 {
            let visible = img.intersect(p.clip_rect());
            let lo = (visible.min - img.min) / scale;
            let hi = (visible.max - img.min) / scale;
            let x = (lo.x as u32).min(w - 1);
            let y = (lo.y as u32).min(h - 1);
            let width = (hi.x.ceil() as u32).clamp(x + 1, w) - x;
            let height = (hi.y.ceil() as u32).clamp(y + 1, h) - y;
            let key = ([x, y, width, height], grade, self.compare);
            if self.preview.detail.as_ref().is_none_or(|t| t.key != key) {
                let tile = imageops::crop_imm(&**source, x, y, width, height).to_image();
                let rendered = grade.render_region(tile, (x, y), (w, h));
                self.preview.detail = Some(Detail {
                    key,
                    tex: texture(ctx, &rendered, "detail"),
                });
            }
            let at = img.min + vec2(x as f32, y as f32) * scale;
            let r = Rect::from_min_size(at, vec2(width as f32, height as f32) * scale);
            p.image(
                self.preview.detail.as_ref().unwrap().tex.id(),
                r,
                UV,
                Color32::WHITE,
            );
        } else {
            let tex = if self.compare {
                self.view_original(ctx)
            } else {
                self.preview.texture.id()
            };
            p.image(tex, img, UV, Color32::WHITE);
        }
    }

    fn view_original(&mut self, ctx: &Context) -> TextureId {
        if Arc::ptr_eq(&self.preview.source, &self.doc.original)
            && self.preview.grade == Grade::default()
        {
            return self.preview.texture.id();
        }
        self.original_texture
            .get_or_insert_with(|| {
                let img = &self.doc.original;
                if img.width().max(img.height()) > 2200 {
                    texture(ctx, &scaled(img, 2200), "original")
                } else {
                    texture(ctx, img, "original")
                }
            })
            .id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_and_coordinate_mapping() {
        let mut c = Crop::default();
        c.set("Square", 1., (1500, 1000));
        assert_eq!(c.selection((1500, 1000)), (250, 0, 1000, 1000));
        let screen = rect(-400., 120., 750., 500.);
        c.begin(screen, screen.center());
        c.update(pos2(0.9, 0.5));
        assert_eq!(c.selection((1500, 1000)), (500, 0, 1000, 1000));
        let corner = from_image(screen, c.area.left_top());
        c.begin(screen, corner);
        c.update(pos2(0.8, 0.3));
        assert_eq!(c.selection((1500, 1000)), (1200, 700, 300, 300));
        assert_eq!(c.selection((1, 1)), (0, 0, 1, 1));
    }
}
