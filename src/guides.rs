//! Document-space guides and zoom-aware rulers.
use super::*;
use arrange::Guide;

impl Stack {
    pub fn transform_guides(&mut self, op: Transform) {
        let (w, h) = self.dims();
        let size = [w as i32, h as i32];
        self.guides.retain_mut(|g| {
            let a = g.axis;
            match op {
                Transform::Crop(x, y, w, h) => {
                    g.position -= [x, y][a] as i32;
                    return (0..=[w, h][a] as i32).contains(&g.position);
                }
                Transform::Resize(w, h) => {
                    g.position =
                        (g.position as f64 * [w, h][a] as f64 / size[a] as f64).round() as i32
                }
                Transform::Left | Transform::Right => {
                    if matches!(op, Transform::Left) == (a == 0) {
                        g.position = size[a] - g.position;
                    }
                    g.axis = 1 - a;
                }
                Transform::Mirror if a == 0 => g.position = size[a] - g.position,
                Transform::Flip if a == 1 => g.position = size[a] - g.position,
                _ => {}
            }
            true
        })
    }
}

pub const WIDTH: f32 = 23.;
const CYAN: Color32 = rgb(74, 207, 246);
fn rule(ui: &Ui, strip: Rect, axis: usize, img: Rect, scale: f32) {
    let p = ui.painter_at(strip);
    p.rect_filled(strip, 0, RAIL);
    let power = 10f32.powf((55. / scale).log10().floor());
    let major = [1., 2., 5., 10.]
        .into_iter()
        .map(|n| n * power)
        .find(|n| n * scale >= 54.)
        .unwrap_or(10. * power)
        .max(1.);
    let step = major / 5.;
    let start = ((strip.min[axis] - img.min[axis]) / scale / step)
        .floor()
        .max(0.) as i32;
    let end = ((strip.max[axis].min(img.max[axis]) - img.min[axis]) / scale / step).ceil() as i32;
    for n in start..=end {
        let unit = n as f32 * step;
        let mut point = strip.max;
        point[axis] = img.min[axis] + unit * scale;
        if point[axis] > img.max[axis] + 0.5 {
            break;
        }
        let mut tick = point;
        tick[1 - axis] -= if n % 5 == 0 { 9. } else { 4. };
        p.line_segment([point, tick], Stroke::new(1_f32, MUTED));
        if n % 5 == 0 {
            if axis == 0 {
                p.text(
                    point + vec2(3., -13.),
                    Align2::LEFT_CENTER,
                    format!("{unit:.0}"),
                    regular(11.),
                    SOFT,
                );
            } else {
                let galley = p.layout_no_wrap(format!("{unit:.0}"), regular(11.), SOFT);
                p.add(
                    eframe::egui::epaint::TextShape::new(point - vec2(20., 3.), galley, SOFT)
                        .with_angle(-std::f32::consts::FRAC_PI_2),
                );
            }
        }
    }
}
fn segment(img: Rect, guide: Guide, scale: f32) -> [Pos2; 2] {
    let mut a = img.min;
    let mut b = img.max;
    a[guide.axis] += guide.position as f32 * scale;
    b[guide.axis] = a[guide.axis];
    [a, b]
}
impl Editor {
    pub fn save_options(&mut self) {
        if self.arrange.options.save().is_err() {
            self.toast("Could not save Move tool preferences.");
        }
    }
    pub fn rulers(&mut self, ui: &Ui, img: Rect, viewport: Rect, scale: f32) {
        let pos = ui.input(|i| i.pointer.interact_pos());
        let p = ui.painter_at(viewport);
        let mut delete = None;
        for axis in 0..2 {
            let mut strip = viewport;
            strip.max[1 - axis] = viewport.min[1 - axis];
            strip.min[1 - axis] -= WIDTH;
            rule(ui, strip, axis, img, scale);
            let res = ui
                .interact(strip, ui.id().with(("ruler", axis)), Sense::drag())
                .on_hover_cursor(CursorIcon::Crosshair)
                .on_hover_text("Drag onto the image to place a guide");
            if res.drag_started_by(PointerButton::Primary) {
                self.arrange.guide_drag = Some((
                    None,
                    Guide {
                        axis: 1 - axis,
                        position: 0,
                    },
                ));
            }
        }
        for (i, &g) in self.doc.stack().guides.iter().enumerate() {
            let [a, b] = segment(img, g, scale);
            let hit = Rect::from_two_pos(a, b).expand(4.).intersect(viewport);
            if !hit.is_positive() {
                continue;
            }
            let mut hover = false;
            if self.tool == Tool::Move {
                let response = ui
                    .interact(hit, ui.id().with(("guide", i)), Sense::click_and_drag())
                    .on_hover_cursor(if g.axis == 0 {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    })
                    .on_hover_text("Drag to move   ·   Double-click to remove");
                hover = response.hovered();
                if response.double_clicked() {
                    delete = Some(i);
                }
                if response.drag_started_by(PointerButton::Primary) {
                    self.arrange.guide_drag = Some((Some(i), g));
                }
            }
            if self
                .arrange
                .guide_drag
                .is_none_or(|(index, _)| index != Some(i))
            {
                p.line_segment([a, b], Stroke::new(if hover { 2_f32 } else { 1_f32 }, CYAN));
            }
        }
        if let Some(i) = delete {
            let mut stack = self.doc.stack().clone();
            stack.guides.remove(i);
            self.doc.commit(stack, "Remove guide", false);
        } else if let Some((index, mut guide)) = self.arrange.guide_drag
            && let Some(pos) = pos
        {
            let axis = guide.axis;
            guide.position = ((pos[axis] - img.min[axis]) / scale).round() as i32;
            let valid = img.contains(pos) && viewport.contains(pos);
            p.line_segment(segment(img, guide, scale), Stroke::new(2_f32, CYAN));
            let c = pos + vec2(57., -18.);
            p.rect_filled(Rect::from_center_size(c, vec2(93., 25.)), 5, INK);
            center(
                &p,
                c,
                &format!("{}  {} px", ["X", "Y"][axis], guide.position),
                bold(12.),
                CYAN,
            );
            if !ui.input(|i| i.pointer.primary_down()) {
                self.arrange.guide_drag = None;
                let mut stack = self.doc.stack().clone();
                if let Some(i) = index {
                    stack.guides.remove(i);
                }
                if valid && !stack.guides.contains(&guide) {
                    if stack.guides.len() >= 256 {
                        self.toast("Project limit of 256 guides reached.");
                        return;
                    }
                    stack.guides.push(guide);
                }
                if stack.guides != self.doc.stack().guides {
                    self.doc.commit(stack, "Edit guides", false);
                }
                ui.ctx().request_repaint();
            }
        }
    }
}
