//! Move tool, layer targeting, alignment, and drag snapping.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::Weak;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub axis: usize,
    pub position: i32,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Options {
    pub auto: bool,
    pub snap: bool,
    pub rulers: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            auto: true,
            snap: true,
            rulers: false,
        }
    }
}
impl Options {
    fn picking(self, m: Modifiers) -> bool {
        self.auto || m.command
    }
    fn path() -> Option<PathBuf> {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config.join("tintwake/move.json"))
    }
    fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }
    pub fn save(self) -> std::io::Result<()> {
        use std::io::Write;
        if let Some(path) = Self::path() {
            let dir = path.parent().unwrap();
            std::fs::create_dir_all(dir)?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            tmp.write_all(&serde_json::to_vec(&self)?)?;
            tmp.persist(path)?;
        }
        Ok(())
    }
}

struct Extent {
    pixels: Weak<RgbaImage>,
    mask: Option<Weak<GrayImage>>,
    bounds: Option<Rect>,
}
impl Extent {
    fn matches(&self, layer: &Layer) -> bool {
        self.pixels.as_ptr() == Arc::as_ptr(&layer.data)
            && self.mask.as_ref().map(Weak::as_ptr) == layer.mask.as_ref().map(Arc::as_ptr)
    }
}

#[derive(Default)]
struct Bounds(Vec<Extent>);
impl Bounds {
    fn get(&mut self, layer: &Layer) -> Option<Rect> {
        let local = if let Some(entry) = self.0.iter().find(|e| e.matches(layer)) {
            entry.bounds
        } else {
            self.0.retain(|e| e.pixels.strong_count() > 0);
            if self.0.len() >= layers::MAX_LAYERS * 2 {
                self.0.drain(..layers::MAX_LAYERS);
            }
            let mut bounds = Rect::NOTHING;
            let w = layer.data.width() as usize;
            for (y, row) in layer.data.chunks_exact(4 * w).enumerate() {
                let covered = |x: usize| {
                    row[4 * x + 3] > 0
                        && layer
                            .mask
                            .as_ref()
                            .is_none_or(|m| m.as_raw()[y * w + x] > 0)
                };
                if let Some(a) = (0..w).find(|&x| covered(x)) {
                    let b = (a..w).rfind(|&x| covered(x)).unwrap();
                    bounds.extend_with(pos2(a as f32, y as f32));
                    bounds.extend_with(pos2((b + 1) as f32, (y + 1) as f32));
                }
            }
            let bounds = bounds.is_positive().then_some(bounds);
            self.0.push(Extent {
                pixels: Arc::downgrade(&layer.data),
                mask: layer.mask.as_ref().map(Arc::downgrade),
                bounds,
            });
            bounds
        };
        let [x, y] = layer.props.offset;
        local.map(|r| r.translate(vec2(x as f32, y as f32)))
    }
    fn selection(&mut self, stack: &Stack) -> Option<Rect> {
        stack
            .indices()
            .into_iter()
            .filter_map(|i| self.get(&stack.layers[i]))
            .reduce(Rect::union)
    }
    fn pick(&mut self, stack: &Stack, point: Pos2) -> Option<usize> {
        stack.layers.iter().enumerate().rev().find_map(|(idx, l)| {
            let p = &l.props;
            if !p.visible || p.locked || p.opacity == 0 {
                return None;
            }
            let x = point.x.floor() as i32 - p.offset[0];
            let y = point.y.floor() as i32 - p.offset[1];
            let px = l.data.get_pixel_checked(x as u32, y as u32)?;
            let mask = l.mask.as_ref().map_or(255, |m| m[(x as u32, y as u32)][0]);
            if mask == 0 {
                return None;
            }
            // Keep a word easy to grab between its glyphs.
            let letters = p.lettering.is_some() && self.get(l).is_some_and(|r| r.contains(point));
            (letters || px[3] > 0).then_some(idx)
        })
    }
}

// Use the modifiers associated with a click even if Ctrl has already
// been released by the time the next frame is drawn.
pub fn pointer_modifiers(ui: &Ui) -> Modifiers {
    ui.input(|input| {
        input
            .events
            .iter()
            .rev()
            .find_map(|e| {
                if let Event::PointerButton {
                    button: PointerButton::Primary,
                    modifiers,
                    ..
                } = e
                {
                    Some(*modifiers)
                } else {
                    None
                }
            })
            .unwrap_or(input.modifiers)
    })
}

impl Stack {
    pub fn contains(&self, i: usize) -> bool {
        self.active == i || self.extra.contains(&i)
    }
    pub fn indices(&self) -> Vec<usize> {
        (0..self.layers.len())
            .filter(|&i| self.contains(i))
            .collect()
    }
    pub fn select_one(&mut self, i: usize) {
        self.active = i;
        self.extra.clear()
    }
    pub fn select_group(&mut self, i: usize) {
        self.select_one(i);
        if let Some(id) = self.layers[i].props.group {
            self.extra = (0..self.layers.len())
                .filter(|&j| j != i && self.layers[j].props.group == Some(id))
                .collect();
        }
    }
    pub fn toggle_selected(&mut self, i: usize) {
        if self.active == i {
            if let Some(j) = self.extra.pop() {
                self.active = j
            }
        } else if let Some(k) = self.extra.iter().position(|&j| j == i) {
            self.extra.remove(k);
        } else {
            self.extra.push(self.active);
            self.active = i;
        }
    }
    pub fn select_range(&mut self, i: usize) {
        let a = self.active;
        self.extra = (i.min(a)..=i.max(a)).filter(|&j| j != a).collect();
    }
    pub fn clean_groups(&mut self) {
        for i in 0..self.layers.len() {
            if let Some(id) = self.layers[i].props.group
                && !self
                    .layers
                    .iter()
                    .enumerate()
                    .any(|(j, l)| i != j && l.props.group == Some(id))
            {
                self.layers[i].props.group = None;
            }
        }
    }
    fn change_group(&mut self, remove: bool) {
        let next = (1..=layers::MAX_LAYERS as u32 + 1)
            .find(|&id| self.layers.iter().all(|l| l.props.group != Some(id)))
            .unwrap();
        let selected = self.indices();
        let old: Vec<_> = selected
            .iter()
            .filter_map(|&i| self.layers[i].props.group)
            .collect();
        for (i, l) in self.layers.iter_mut().enumerate() {
            if remove && l.props.group.is_some_and(|id| old.contains(&id)) {
                l.props.group = None
            } else if !remove && selected.contains(&i) {
                l.props.group = Some(next)
            }
        }
        self.clean_groups();
    }
    pub fn translate(&mut self, delta: [i32; 2]) {
        for i in self.indices() {
            let off = &mut self.layers[i].props.offset;
            for a in 0..2 {
                off[a] = (off[a] + delta[a]).clamp(-65536, 65536)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum PickLayer {
    One,
    Group,
    Toggle,
    Range,
}

struct Drag {
    start: Pos2,
    bounds: Rect,
    targets: [Vec<f32>; 2],
    delta: [i32; 2],
}

pub struct Arrange {
    pub options: Options,
    pub free: Option<free_transform::Free>,
    bounds: Bounds,
    drag: Option<Drag>,
    pub guide_drag: Option<(Option<usize>, Guide)>,
}
impl Default for Arrange {
    fn default() -> Self {
        Self {
            options: Options::load(),
            free: None,
            bounds: Bounds::default(),
            drag: None,
            guide_drag: None,
        }
    }
}

fn anchors(r: Rect, axis: usize) -> [f32; 3] {
    [r.min[axis], r.center()[axis], r.max[axis]]
}
fn snapped(
    bounds: Rect,
    axis: usize,
    delta: f32,
    targets: &[f32],
    threshold: f32,
) -> (i32, Option<f32>) {
    let mut nearest = threshold;
    let mut out = (delta.round() as i32, None);
    for &goal in targets {
        for anchor in anchors(bounds, axis) {
            let d = goal - anchor;
            let distance = (d - delta).abs();
            if distance < nearest {
                nearest = distance;
                out = (d.round() as i32, Some(goal))
            }
        }
    }
    out
}

impl Arrange {
    pub fn cancel(&mut self) {
        self.drag = None;
        self.free = None;
        self.guide_drag = None;
    }
    pub fn delta(&self) -> [i32; 2] {
        self.drag.as_ref().map_or([0, 0], |d| d.delta)
    }
    pub fn bounds(&mut self, stack: &Stack) -> Option<Rect> {
        self.bounds.selection(stack)
    }
    fn begin(&mut self, stack: &Stack, at: Pos2) {
        let Some(bounds) = self.bounds(stack) else {
            return;
        };
        let mut targets = [vec![], vec![]];
        for guide in stack.guides.iter().filter(|_| self.options.rulers) {
            targets[guide.axis].push(guide.position as f32);
        }
        let (w, h) = stack.dims();
        let canvas = rect(0., 0., w as f32, h as f32);
        for (axis, points) in targets.iter_mut().enumerate() {
            points.extend(anchors(canvas, axis));
        }
        for (i, l) in stack.layers.iter().enumerate() {
            if !stack.contains(i)
                && l.props.visible
                && l.props.opacity > 0
                && let Some(other) = self.bounds.get(l)
            {
                for (axis, points) in targets.iter_mut().enumerate() {
                    points.extend(anchors(other, axis));
                }
            }
        }
        self.drag = Some(Drag {
            start: at,
            bounds,
            targets,
            delta: [0; 2],
        });
    }
}

impl Editor {
    pub fn select_layer(&mut self, index: usize, how: PickLayer) {
        self.arrange.cancel();
        self.studio.mask = false;
        self.studio.effects_tab = None;
        self.studio.transform = [100, 0];
        let stack = &mut self.doc.history[self.doc.cursor].stack;
        match how {
            PickLayer::One => stack.select_one(index),
            PickLayer::Group => stack.select_group(index),
            PickLayer::Toggle => stack.toggle_selected(index),
            PickLayer::Range => stack.select_range(index),
        }
    }
    pub fn group_layers(&mut self, remove: bool) {
        let mut stack = self.doc.stack().clone();
        if remove {
            if stack
                .indices()
                .iter()
                .all(|&i| stack.layers[i].props.group.is_none())
            {
                return;
            }
        } else if stack.extra.is_empty() {
            self.toast("Ctrl-click or Shift-click more layers in the Layers panel first.");
            return;
        }
        stack.change_group(remove);
        self.doc.commit(
            stack,
            if remove {
                "Ungroup layers"
            } else {
                "Group layers"
            },
            false,
        );
    }
    pub fn can_move(&mut self) -> bool {
        let s = self.doc.stack();
        if s.indices().iter().any(|&i| s.layers[i].props.locked) {
            self.toast("Unlock the selected layers before moving them.");
            return false;
        }
        self.writable()
    }
    pub fn nudge(&mut self, delta: [i32; 2]) {
        if delta == [0; 2] || !self.can_move() {
            return;
        }
        let mut stack = self.doc.stack().clone();
        stack.translate(delta);
        self.doc.commit(stack, "Move layers", false);
    }
    pub fn align_layers(&mut self, axis: usize, side: usize) {
        if !self.can_move() {
            return;
        }
        let mut stack = self.doc.stack().clone();
        let (w, h) = stack.dims();
        let target = if stack.extra.is_empty() {
            rect(0., 0., w as f32, h as f32)
        } else if let Some(bounds) = self.arrange.bounds(&stack) {
            bounds
        } else {
            return;
        };
        let mut changed = false;
        for i in stack.indices() {
            let layer = &mut stack.layers[i];
            if let Some(r) = self.arrange.bounds.get(layer) {
                let delta = (anchors(target, axis)[side] - anchors(r, axis)[side]).round() as i32;
                let off = &mut layer.props.offset[axis];
                *off = (*off + delta).clamp(-65536, 65536);
                changed |= delta != 0;
            }
        }
        if changed {
            self.doc.commit(stack, "Align layers", false)
        }
    }
    pub fn move_canvas(&mut self, ui: &Ui, target: &Response, img: Rect, at: Pos2, pt: Pos2) {
        let scale = img.width() / self.doc.stack().dims().0 as f32;
        let to_doc = |point: Pos2| ((point - img.min) / scale).to_pos2();
        let start = target.drag_started_by(PointerButton::Primary);
        let click = target.clicked_by(PointerButton::Primary);
        let modifiers = pointer_modifiers(ui);
        if (start || click) && img.contains(at) {
            if self.arrange.options.picking(modifiers) {
                let Some(idx) = self.arrange.bounds.pick(self.doc.stack(), to_doc(at)) else {
                    return;
                };
                if modifiers.command
                    || !self.doc.stack().contains(idx)
                    || self.doc.stack().extra.is_empty()
                    || click
                {
                    self.select_layer(
                        idx,
                        if modifiers.command {
                            PickLayer::One
                        } else {
                            PickLayer::Group
                        },
                    );
                }
            }
            if start && self.can_move() {
                self.arrange.begin(self.doc.stack(), to_doc(at))
            }
            ui.ctx().request_repaint();
        }
        if let Some(drag) = &mut self.arrange.drag {
            let mut delta = to_doc(pt) - drag.start;
            let mut lines = [None; 2];
            let fixed = if modifiers.shift {
                Some(usize::from(delta.x.abs() > delta.y.abs()))
            } else {
                None
            };
            if let Some(axis) = fixed {
                delta[axis] = 0.;
            }
            for (axis, line) in lines.iter_mut().enumerate() {
                (drag.delta[axis], *line) =
                    if self.arrange.options.snap && !modifiers.alt && fixed != Some(axis) {
                        snapped(
                            drag.bounds,
                            axis,
                            delta[axis],
                            &drag.targets[axis],
                            5. / scale,
                        )
                    } else {
                        (delta[axis].round() as i32, None)
                    };
            }
            let p = ui.painter_at(img.intersect(target.rect));
            let r = drag
                .bounds
                .translate(vec2(drag.delta[0] as f32, drag.delta[1] as f32));
            let screen = Rect::from_min_size(img.min + r.min.to_vec2() * scale, r.size() * scale);
            p.rect_stroke(screen, 0, Stroke::new(1_f32, GREEN), StrokeKind::Inside);
            for (axis, line) in lines.into_iter().enumerate() {
                if let Some(u) = line {
                    let mut a = img.min;
                    let mut b = img.max;
                    a[axis] += u * scale;
                    b[axis] = a[axis];
                    p.line_segment([a, b], Stroke::new(1.5_f32, rgb(255, 107, 198)));
                }
            }
            let [x, y] = drag.delta;
            let c = pt + vec2(70., -26.);
            p.rect_filled(Rect::from_center_size(c, vec2(118., 29.)), 5, INK);
            center(&p, c, &format!("{x:+}  /  {y:+} px"), bold(13.), TEXT);
            if !ui.input(|i| i.pointer.primary_down()) {
                self.arrange.drag = None;
                self.nudge([x, y]);
            }
            ui.ctx().request_repaint();
        }
    }
}

impl Editor {
    pub fn move_settings(&mut self, ui: &mut Ui) {
        let old = self.arrange.options;
        let controls = [
            (
                ic::RULER,
                "Rulers and guides   ·   Ctrl+R",
                &mut self.arrange.options.rulers,
            ),
            (
                ic::MAGNET,
                "Snap to edges, centers and guides   ·   Hold Alt to bypass",
                &mut self.arrange.options.snap,
            ),
        ];
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.arrange.options.auto, "Auto-Select Layer")
                .on_hover_text(
                    "Pick the top visible unlocked layer. Ctrl-click overrides this setting.",
                );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (glyph, name, value) in controls {
                    let (_, r) = ui.allocate_space(vec2(33., 31.));
                    let kind = if *value { Kind::Selected } else { Kind::Solid };
                    if action(ui, r, glyph, "", kind).on_hover_text(name).clicked() {
                        *value = !*value;
                    }
                }
            });
        });
        if old != self.arrange.options {
            self.save_options();
        }
        hint(
            ui,
            if self.arrange.options.auto {
                "Ctrl-click picks a single layer inside a group."
            } else {
                "Drag anywhere to move the active layer. Ctrl-click picks a different layer."
            },
        );
        let count = self.doc.stack().extra.len() + 1;
        let grouped = self
            .doc
            .stack()
            .indices()
            .iter()
            .any(|&i| self.doc.stack().layers[i].props.group.is_some());
        if count > 1 || grouped {
            ui.columns(2, |cols| {
                if wide(
                    &mut cols[0],
                    ic::FOLDER_PLUS,
                    "Group",
                    if count > 1 {
                        Kind::Solid
                    } else {
                        Kind::Disabled
                    },
                ) {
                    self.group_layers(false)
                }
                if wide(
                    &mut cols[1],
                    ic::FOLDER_MINUS,
                    "Ungroup",
                    if grouped { Kind::Solid } else { Kind::Disabled },
                ) {
                    self.group_layers(true)
                }
            });
        }
        let caption = if count == 1 {
            "Align to canvas".into()
        } else {
            format!("Align {count} layers")
        };
        ui.label(RichText::new(caption).color(SOFT));
        let (_, bar) = ui.allocate_space(vec2(ui.available_width(), 32.));
        let w = (bar.width() - 28.) / 6.;
        for (i, (glyph, name)) in [
            (ic::ALIGN_LEFT, "Align left"),
            (ic::ALIGN_CENTER_HORIZONTAL, "Center horizontally"),
            (ic::ALIGN_RIGHT, "Align right"),
            (ic::ALIGN_TOP, "Align top"),
            (ic::ALIGN_CENTER_VERTICAL, "Center vertically"),
            (ic::ALIGN_BOTTOM, "Align bottom"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = bar.left() + i as f32 * (w + 4.) + (i / 3) as f32 * 8.;
            if action(ui, rect(x, bar.top(), w, 32.), glyph, "", Kind::Solid)
                .on_hover_text(name)
                .clicked()
            {
                self.align_layers(i / 3, i % 3);
            }
        }
        divider(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_targeting_is_overridden_for_one_click() {
        let mut opts = Options::default();
        assert!(opts.picking(Modifiers::NONE));
        opts.auto = false;
        assert!(!opts.picking(Modifiers::NONE));
        assert!(opts.picking(Modifiers::COMMAND));
        assert!(!opts.picking(Modifiers::NONE));
    }
    #[test]
    fn picking_checks_occlusion_visibility_offset_lock_and_masks() {
        let mut stack = Stack::single(Arc::new(RgbaImage::from_pixel(8, 6, Rgba([255; 4]))));
        let mut top = Layer::blank("Letter", (8, 6));
        Arc::make_mut(&mut top.data)[(1, 1)] = Rgba([255; 4]);
        top.props.offset = [3, 2];
        stack.insert(top);
        let mut bounds = Bounds::default();
        let point = pos2(4.5, 3.5);
        assert_eq!(bounds.pick(&stack, point), Some(1));
        assert_eq!(bounds.pick(&stack, pos2(1.5, 1.5)), Some(0));
        assert_eq!(bounds.selection(&stack), Some(rect(4., 3., 1., 1.)));
        stack.selected_mut().props.locked = true;
        assert_eq!(bounds.pick(&stack, point), Some(0));
        stack.selected_mut().props.locked = false;
        stack.selected_mut().props.visible = false;
        assert_eq!(bounds.pick(&stack, point), Some(0));
        stack.selected_mut().props.visible = true;
        stack.selected_mut().props.opacity = 0;
        assert_eq!(bounds.pick(&stack, point), Some(0));
        stack.selected_mut().props.opacity = 100;
        stack.selected_mut().mask = Some(Arc::new(GrayImage::new(8, 6)));
        assert_eq!(bounds.pick(&stack, point), Some(0));
        assert!(bounds.selection(&stack).is_none());
    }
    #[test]
    fn grouped_range_moves_once_and_undo_preserves_membership() {
        let mut s = Stack::single(Arc::new(RgbaImage::new(8, 8)));
        for _ in 0..3 {
            s.insert(Layer::blank("type", (8, 8)))
        }
        s.select_range(1);
        s.toggle_selected(2);
        assert_eq!(s.indices(), vec![1, 3]);
        s.change_group(false);
        s.select_one(0);
        s.select_group(1);
        assert_eq!(s.indices(), vec![1, 3]);
        let mut doc = Document::from_stack(s.clone(), Grade::default(), None);
        s.translate([3, 2]);
        doc.commit(s, "Move layers", false);
        assert_eq!(doc.stack().layers[1].props.offset, [3, 2]);
        assert_eq!(doc.stack().layers[3].props.offset, [3, 2]);
        assert_eq!(doc.stack().layers[2].props.offset, [0, 0]);
        doc.cursor -= 1;
        assert_eq!(doc.stack().indices(), vec![1, 3]);
        assert_eq!(doc.stack().layers[3].props.offset, [0, 0]);
        let mut s = doc.stack().clone();
        s.change_group(true);
        assert!(s.layers.iter().all(|l| l.props.group.is_none()));
    }
    #[test]
    fn snap_uses_closest_edge_or_center_within_threshold() {
        let bounds = rect(12., 3., 20., 40.);
        assert_eq!(
            snapped(bounds, 0, 29., &[48., 50., 75.], 3.),
            (28, Some(50.))
        );
        assert_eq!(snapped(bounds, 1, 9., &[50.], 1.), (9, None));
    }
    #[test]
    fn guides_follow_canvas_geometry() {
        let mut s = Stack::single(Arc::new(RgbaImage::new(20, 10)));
        s.guides = vec![
            Guide {
                axis: 0,
                position: 12,
            },
            Guide {
                axis: 1,
                position: 2,
            },
        ];
        s.transform(Transform::Right, true);
        assert_eq!(
            s.guides,
            [
                Guide {
                    axis: 1,
                    position: 12
                },
                Guide {
                    axis: 0,
                    position: 8
                }
            ]
        );
        s.transform(Transform::Crop(0, 4, 6, 12), true);
        assert_eq!(
            s.guides,
            [Guide {
                axis: 1,
                position: 8
            }]
        );
        s.transform(Transform::Resize(12, 24), true);
        assert_eq!(s.guides[0].position, 16);
    }
}
