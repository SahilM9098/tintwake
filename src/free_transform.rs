//! Preview a transform from the unchanged source on every frame. A single
//! commit resamples all selected layers and their masks about a common pivot.
use super::*;

#[derive(Clone, Copy)]
pub struct Free {
    bounds: Rect,
    pub shift: [i32; 2],
    drag: Option<Drag>,
}
#[derive(Clone, Copy)]
struct Drag {
    handle: usize,
    start: Pos2,
    shift: [i32; 2],
    original: [i16; 2],
}
fn rotate(d: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    vec2(c * d.x - s * d.y, s * d.x + c * d.y)
}
fn offset(v: [i32; 2]) -> Vec2 {
    vec2(v[0] as f32, v[1] as f32)
}

impl Free {
    pub fn rescaled(mut self, scale: f32) -> Self {
        self.bounds = Rect::from_min_max(
            (self.bounds.min.to_vec2() * scale).to_pos2(),
            (self.bounds.max.to_vec2() * scale).to_pos2(),
        );
        self.shift = self.shift.map(|v| (v as f32 * scale).round() as i32);
        self
    }
    pub fn apply(self, stack: &mut Stack, values: [i16; 2]) {
        if values == [100, 0] {
            stack.translate(self.shift);
        } else {
            stack.transform(
                Transform::Affine {
                    scale: values[0] as f32 / 100.,
                    degrees: values[1] as f32,
                    center: self.bounds.center().into(),
                    shift: self.shift,
                },
                false,
            )
        }
    }
}
impl Editor {
    pub fn begin_free(&mut self) {
        self.choose_tool(Tool::Move);
        if !self.can_move() {
            return;
        }
        let Some(bounds) = self.arrange.bounds(self.doc.stack()) else {
            self.toast("Select a layer with visible pixels first.");
            return;
        };
        self.arrange.free = Some(Free {
            bounds,
            shift: [0; 2],
            drag: None,
        });
    }
    pub fn commit_free(&mut self) {
        let Some(free) = self.arrange.free else {
            return;
        };
        if (self.studio.transform != [100, 0] || free.shift != [0; 2]) && self.can_move() {
            let mut stack = self.doc.stack().clone();
            free.apply(&mut stack, self.studio.transform);
            self.doc.commit(stack, "Free transform", false);
        }
        self.choose_tool(Tool::Move);
    }
    pub fn free_options(&mut self, ui: &mut Ui) {
        hint(
            ui,
            "Drag inside to move, use a handle to scale, or drag the circle to rotate. Shift snaps to 15°.",
        );
        let original = self.studio.transform;
        slider(ui, "Scale (%)", &mut self.studio.transform[0], 1, 300, 100);
        slider(
            ui,
            "Rotation (°)",
            &mut self.studio.transform[1],
            -180,
            180,
            0,
        );
        if original != self.studio.transform {
            self.set_change(ui.ctx(), Change::Transform(self.studio.transform));
        }
        if let Some(free) = &mut self.arrange.free {
            ui.horizontal(|ui| {
                for (axis, label) in ["ΔX", "ΔY"].iter().enumerate() {
                    ui.label(*label);
                    ui.add_sized(
                        [75., 28.],
                        DragValue::new(&mut free.shift[axis])
                            .range(-32768..=32768)
                            .suffix(" px"),
                    );
                }
            });
        }
        divider(ui);
        ui.columns(2, |c| {
            if wide(&mut c[0], ic::CHECK, "Apply", Kind::Accent) {
                self.commit_free()
            }
            if wide(&mut c[1], ic::X, "Cancel", Kind::Solid) {
                self.choose_tool(Tool::Move)
            }
        });
        hint(
            ui,
            "Enter applies. Esc cancels. Scaling or rotating rasterizes type and clips pixels at the canvas edges.",
        );
    }
    pub fn free_canvas(&mut self, ui: &Ui, target: &Response, img: Rect, viewport: Rect) {
        let Some(free) = &mut self.arrange.free else {
            return;
        };
        let zoom = img.width() / self.doc.stack().dims().0 as f32;
        let pivot = img.min + free.bounds.center().to_vec2() * zoom;
        let origin = pivot + offset(free.shift) * zoom;
        let [scale, angle] = self.studio.transform;
        let radians = (angle as f32).to_radians();
        let size = free.bounds.size() * zoom * (scale as f32 / 100.);
        let r = Rect::from_center_size(origin, size);
        let handles = type_tool::grips(r).map(|pt| origin + rotate(pt - origin, radians));
        let normal = rotate(vec2(0., -28.), radians);
        let circle = if viewport.shrink(8.).contains(handles[1] + normal) {
            handles[1] + normal
        } else {
            handles[1] - normal
        };
        let p = ui.painter_at(viewport);
        let outline = vec![handles[0], handles[2], handles[4], handles[6], handles[0]];
        for (w, color) in [(3_f32, Color32::from_black_alpha(170)), (1_f32, GREEN)] {
            p.add(Shape::line(outline.clone(), Stroke::new(w, color)));
            p.line_segment([handles[1], circle], Stroke::new(w, color));
        }
        let hit = |pt: Pos2| {
            if pt.distance(circle) < 11. {
                return Some(8);
            }
            if let Some(i) = handles.iter().position(|at| pt.distance(*at) < 10.) {
                return Some(i);
            }
            r.contains(origin + rotate(pt - origin, -radians))
                .then_some(9)
        };
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let hover = pointer.filter(|_| target.hovered()).and_then(hit);
        for (i, pt) in handles.into_iter().enumerate() {
            let rect = Rect::from_center_size(pt, Vec2::splat(9.));
            p.rect_filled(rect.expand(1.5), 1, INK);
            p.rect_filled(
                rect,
                1,
                if hover == Some(i) {
                    GREEN
                } else {
                    Color32::WHITE
                },
            );
        }
        p.circle_filled(circle, 7., INK);
        p.circle_filled(circle, 5.5, GREEN);
        p.circle_stroke(origin, 4., Stroke::new(1_f32, Color32::WHITE));
        if let Some(i) = free.drag.map(|d| d.handle).or(hover) {
            let cursor = match i {
                8 => CursorIcon::Grab,
                9 => CursorIcon::Move,
                _ => type_tool::cursor(
                    (i + ((angle as f32 / 45.).round() as i32).rem_euclid(8) as usize) % 8,
                ),
            };
            ui.ctx().set_cursor_icon(cursor);
        }
        let Some(pt) = pointer else { return };
        if target.drag_started_by(PointerButton::Primary) {
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(pt);
            if let Some(handle) = hit(start) {
                free.drag = Some(Drag {
                    start,
                    handle,
                    shift: free.shift,
                    original: self.studio.transform,
                });
            }
        }
        if let Some(drag) = free.drag {
            let center = pivot + offset(drag.shift) * zoom;
            let initial = drag.start - center;
            let current = pt - center;
            match drag.handle {
                9 => {
                    free.shift = <[f32; 2]>::from(offset(drag.shift) + (pt - drag.start) / zoom)
                        .map(|v| v.round().clamp(-32768., 32768.) as i32)
                }
                8 => {
                    let mut degrees =
                        drag.original[1] as f32 + (current.angle() - initial.angle()).to_degrees();
                    if ui.input(|i| i.modifiers.shift) {
                        degrees = (degrees / 15.).round() * 15.;
                    }
                    self.studio.transform[1] =
                        ((degrees + 180.).rem_euclid(360.) - 180.).round() as i16;
                }
                _ => {
                    let factor = current.dot(initial) / initial.length_sq().max(1.);
                    self.studio.transform[0] =
                        (drag.original[0] as f32 * factor).round().clamp(1., 300.) as i16;
                }
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                free.drag = None
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_pivot_rotates_both_selected_layers_and_masks() {
        let mut s = Stack::single(Arc::new(RgbaImage::new(14, 14)));
        for x in [1, 5] {
            let mut l = Layer::blank("dot", (14, 14));
            Arc::make_mut(&mut l.data)[(x, 3)] = Rgba([255; 4]);
            l.add_mask(None);
            s.insert(l);
        }
        s.select_range(1);
        let free = Free {
            bounds: rect(1., 3., 5., 1.),
            shift: [2, 1],
            drag: None,
        };
        free.apply(&mut s, [100, 90]);
        for (index, y) in [(1, 2), (2, 6)] {
            assert_eq!(s.layers[index].data[(5, y)][3], 255);
            assert_eq!(s.layers[index].mask.as_ref().unwrap()[(5, y)][0], 255);
        }
    }
}
