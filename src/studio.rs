use super::*;
use crate::layers::MODES;

struct Draft {
    key: (u64, usize, [i16; 2], bool, [i32; 2]),
    pixels: Arc<RgbaImage>,
}
pub struct Studio {
    pub edit_type: bool,
    pub effects_tab: Option<usize>,
    draft: Option<Draft>,
    pub name: String,
    pub new_size: [u32; 2],
    pub transparent: bool,
    pub mask: bool,
    pub outline: Option<selection::Outline>,
    pub mode: selection::Mode,
    pub mark_mode: selection::Mode,
    pub contiguous: bool,
    pub wand_tolerance: i16,
    pub sample: Option<[f32; 2]>,
    pub pressure: Vec<f32>,
    pub use_force: bool,
    pub transform: [i16; 2],
    pub secondary: Rgba8,
    pub opacity: i16,
    pub hardness: i16,
    pub tolerance: i16,
    pub feather: i16,
    pub ellipse: bool,
    pub force: f32,
    pub clipboard: Option<Arc<RgbaImage>>,
    thumbs: Vec<(std::sync::Weak<RgbaImage>, TextureHandle)>,
    cached: u64,
}
impl Default for Studio {
    fn default() -> Self {
        Self {
            name: String::new(),
            edit_type: false,
            effects_tab: None,
            draft: None,
            new_size: [1920, 1080],
            transparent: true,
            mask: false,
            outline: None,
            mode: Default::default(),
            mark_mode: Default::default(),
            contiguous: true,
            wand_tolerance: 8,
            sample: None,
            pressure: Vec::new(),
            use_force: true,
            transform: [100, 0],
            secondary: [23, 27, 39, 255],
            opacity: 100,
            hardness: 85,
            tolerance: 28,
            feather: 0,
            ellipse: false,
            force: 1.,
            clipboard: None,
            thumbs: vec![],
            cached: u64::MAX,
        }
    }
}

const SERIES: &str = "F I E L D   N O T E S      /      0 1";
const MINT: [u8; 3] = [124, 246, 201];

fn sample_text(
    name: &str,
    text: &str,
    size: i16,
    color: [u8; 3],
    at: [u32; 2],
    dims: (u32, u32),
) -> Layer {
    let (w, h) = dims;
    let [x, y] = at;
    let mut data = RgbaImage::new(w, h);
    let glyphs = engine::caption(text, size as f32, color).expect("bundled sample type");
    imageops::overlay(&mut data, &glyphs, i64::from(x), i64::from(y));
    let mut layer = Layer::new(name, Arc::new(data));
    layer.props.lettering = Some(layers::TypeInfo {
        text: text.into(),
        font: fonts::default_name(),
        size,
        color,
        alpha: 255,
        center: [
            (x as f32 + glyphs.width() as f32 * 0.5) / w as f32,
            (y as f32 + glyphs.height() as f32 * 0.5) / h as f32,
        ],
    });
    layer
}

fn series_label(dims: (u32, u32)) -> Layer {
    // The rule is made of editable em dashes so it travels with the text.
    sample_text(
        "Series label",
        &format!("———   {SERIES}"),
        30,
        MINT,
        [85, 756],
        dims,
    )
}

fn legacy_series_pixels() -> RgbaImage {
    let mut tag = RgbaImage::new(1536, 1024);
    for y in 765..769 {
        for x in 85..153 {
            tag[(x, y)] = Rgba([124, 246, 201, 255]);
        }
    }
    let text = engine::caption(SERIES, 30., MINT).expect("bundled sample type");
    imageops::overlay(&mut tag, &text, 172, 756);
    tag
}

/// Restore missing type metadata only for the exact old bundled plane.
/// Preserve all original pixels, masks, offsets and effects on load.
pub fn restore_sample_type(layer: &mut Layer) {
    if layer.props.lettering.is_none()
        && layer.props.name == "Series label"
        && layer.data.dimensions() == (1536, 1024)
        && *layer.data == legacy_series_pixels()
    {
        layer.props.lettering = series_label(layer.data.dimensions()).props.lettering;
    }
}

pub fn demo() -> Document {
    let img = image::load_from_memory(SAMPLE)
        .expect("bundled photo")
        .into_rgba8();
    let (w, h) = img.dimensions();
    let mut stack = Stack::single(Arc::new(img));
    stack.selected_mut().props.name = "Alpine meadow".into();
    let tint = RgbaImage::from_fn(w, h, |_, y| {
        let a = (((y as f32 / h as f32 - 0.53) * 2.45).clamp(0., 1.) * 200.) as u8;
        Rgba([8, 21, 33, a])
    });
    stack.insert(Layer::new("Foreground shade", Arc::new(tint)));
    stack.insert(series_label((w, h)));
    stack.insert(sample_text(
        "Alpenglow",
        "ALPENGLOW",
        157,
        [255; 3],
        [80, 813],
        (w, h),
    ));
    let mut doc = Document::from_stack(stack, Grade::default(), Some("Alpenglow (sample)".into()));
    doc.original = doc.stack().layers[0].data.clone();
    doc
}

#[derive(Clone, Copy)]
pub enum Command {
    Blank,
    Duplicate,
    Up,
    Down,
    Merge,
    Delete,
    Mask,
    Toggle(usize),
    Lock(usize),
    Rename,
    Select(usize),
}

impl Editor {
    pub fn refresh_photo(&mut self, ctx: &Context) {
        let edit = self.doc.current();
        let transform = self.studio.transform;
        let hide = self.studio.edit_type;
        let delta = self
            .arrange
            .free
            .map_or_else(|| self.arrange.delta(), |free| free.shift);
        if hide || transform != [100, 0] || delta != [0; 2] {
            let key = (edit.id, edit.stack.active, transform, hide, delta);
            if self.studio.draft.as_ref().is_none_or(|d| d.key != key) {
                let mut stack = edit.stack.clone();
                if let Some(free) = self.arrange.free {
                    free.apply(&mut stack, transform);
                } else if hide {
                    stack.selected_mut().props.visible = false;
                } else {
                    stack.translate(delta);
                }
                self.studio.draft = Some(Draft {
                    key,
                    pixels: stack.composite(),
                });
            }
            self.preview
                .refresh(ctx, &self.studio.draft.as_ref().unwrap().pixels, edit.grade);
        } else {
            self.studio.draft = None;
            self.preview.refresh(ctx, &edit.pixels, edit.grade);
        }
    }
    pub fn toast(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Instant::now()));
    }
    pub fn geometry_changed(&mut self) {
        self.view = Default::default();
        self.doc.consume_selection();
        self.studio.sample = None;
        self.studio.mask = false;
        self.crop = Default::default();
    }
    pub fn replace_document(&mut self, doc: Document) {
        self.doc = doc;
        self.text_size = (self.doc.stack().dims().1 / 16).clamp(12, 100) as i16;
        self.original_texture = None;
        self.studio.cached = u64::MAX;
        self.geometry_changed();
        self.choose_tool(Tool::Move);
        self.text.clear();
        self.notice = None;
    }
    pub fn save_project(&mut self, ctx: &Context, as_copy: bool) {
        self.commit_text();
        if self.arrange.free.is_some() {
            self.toast("Apply the transform first, or press Esc to discard the preview.");
            return;
        }
        if !as_copy && let Some(file) = self.doc.project.clone() {
            self.write_project(ctx, file);
        } else {
            self.pick(ctx, Pick::Project);
        }
    }
    pub fn write_project(&mut self, ctx: &Context, mut path: PathBuf) {
        if path.extension().is_none() {
            path.set_extension("twake");
            if path.exists() {
                self.dialog=Some(Dialog::Error("A project with this name exists. Choose it with the .twake extension to confirm replacement.".into()));
                return;
            }
        }
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("twake"))
        {
            self.dialog = Some(Dialog::Error(
                "Use the .twake extension for editable projects.".into(),
            ));
            return;
        }
        {
            let rev = self.doc.current().clone();
            self.run(ctx, "Saving layers", move || {
                project::save(&rev, &path)
                    .map(|()| Output::Project(path))
                    .map_err(|e| format!("Project save failed. {e}"))
            });
        }
    }
    pub fn room(&mut self) -> bool {
        let valid = Stack::fits(self.doc.stack().layers.len() + 1, self.doc.stack().dims());
        if !valid {
            self.toast("Layer limit reached. Merge layers or reduce the canvas size.");
        }
        valid
    }
    pub fn place(&mut self, img: RgbaImage, name: &str) {
        if !self.room() {
            return;
        }
        let (w, h) = self.doc.stack().dims();
        let f = (w as f32 / img.width() as f32)
            .min(h as f32 / img.height() as f32)
            .min(1.);
        let mut layer = RgbaImage::new(w, h);
        let img = if f < 1. {
            engine::resize(
                &img,
                ((img.width() as f32 * f) as u32).clamp(1, w),
                ((img.height() as f32 * f) as u32).clamp(1, h),
            )
        } else {
            img
        };
        imageops::overlay(
            &mut layer,
            &img,
            ((w - img.width()) / 2) as i64,
            ((h - img.height()) / 2) as i64,
        );
        let mut stack = self.doc.stack().clone();
        stack.insert(Layer::new(name, Arc::new(layer)));
        self.doc.commit(stack, "Place image", false);
        self.choose_tool(Tool::Move);
    }
    pub fn import_layer(&mut self, ctx: &Context) {
        self.commit_text();
        if !self.room() {
            return;
        }
        self.pick(ctx, Pick::Import);
    }
    pub fn load_layer(&mut self, ctx: &Context, path: PathBuf) {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(80)
            .collect::<String>();
        self.run(ctx, "Placing image", move || {
            document::load(&path)
                .map(|img| Output::Imported(img, name))
                .map_err(|e| e.to_string())
        });
    }
    pub fn writable(&mut self) -> bool {
        let props = &self.doc.stack().selected().props;
        if props.locked {
            self.toast("Unlock the selected layer first.");
            false
        } else if !props.visible {
            self.toast("Show the selected layer first.");
            false
        } else {
            true
        }
    }
    pub fn layer_action(&mut self, cmd: Command) {
        self.commit_text();
        self.arrange.cancel();
        self.studio.transform = [100, 0];
        use Command::*;
        let mut stack = self.doc.stack().clone();
        let n = stack.layers.len();
        let i = stack.active;
        let mut editing_mask = false;
        let label = match cmd {
            Blank | Duplicate => {
                if !self.room() {
                    return;
                }
                let layer = if matches!(cmd, Duplicate) {
                    let mut layer = stack.selected().clone();
                    layer.props.name = format!(
                        "{} copy",
                        layer.props.name.chars().take(75).collect::<String>()
                    );
                    layer.props.locked = false;
                    layer.props.group = None;
                    layer
                } else {
                    Layer::blank(format!("Layer {}", n + 1), stack.dims())
                };
                stack.insert(layer);
                if matches!(cmd, Duplicate) {
                    "Duplicate layer"
                } else {
                    "New layer"
                }
            }
            Select(idx) => {
                self.doc.select(idx);
                self.studio.mask = false;
                return;
            }
            Toggle(idx) => {
                stack.layers[idx].props.visible ^= true;
                "Visibility"
            }
            Lock(idx) => {
                stack.layers[idx].props.locked ^= true;
                "Layer lock"
            }
            Rename => {
                if self.studio.name.trim().is_empty() {
                    return;
                }
                stack.selected_mut().props.name = self.studio.name.trim().to_string();
                "Rename layer"
            }
            Up | Down => {
                let dest = if matches!(cmd, Up) {
                    (i + 1).min(n - 1)
                } else {
                    i.saturating_sub(1)
                };
                if i == dest {
                    return;
                }
                stack.layers.swap(i, dest);
                stack.select_one(dest);
                "Reorder layer"
            }
            Delete => {
                if n < 2 || stack.selected().props.locked {
                    self.toast("Keep one layer and unlock layers before deleting.");
                    return;
                }
                stack.layers.remove(i);
                stack.select_one(i.min(n - 2));
                "Delete layer"
            }
            Merge => {
                if i == 0
                    || stack.layers[i - 1..=i]
                        .iter()
                        .any(|l| l.props.locked || !l.props.visible)
                {
                    self.toast("Merge needs two visible, unlocked layers.");
                    return;
                }
                stack.merge_down();
                "Merge down"
            }
            Mask => {
                if !self.writable() {
                    return;
                }
                let layer = stack.selected_mut();
                if layer.mask.is_some() {
                    layer.mask = None;
                    "Remove mask"
                } else {
                    layer.add_mask(self.doc.current().selection.as_deref());
                    self.choose_tool(Tool::Draw);
                    editing_mask = true;
                    "Add mask"
                }
            }
        };
        stack.clean_groups();
        self.studio.mask = editing_mask;
        self.doc.commit(stack, label, false);
        if editing_mask {
            self.doc.consume_selection()
        }
    }
    pub fn layer_panel(&mut self, ui: &mut Ui, r: Rect) {
        use Command::*;
        let p = ui.painter();
        p.rect_filled(r, 0, PANEL);
        line(p, r.left_top(), r.right_top());
        line(p, r.left_top(), r.left_bottom());
        let x = r.left() + 15.;
        let y = r.top();
        label(p, pos2(x + 3., y + 23.), "Layers", bold(17.), TEXT);
        let n = self.doc.stack().layers.len();
        label(
            p,
            pos2(x + 64., y + 23.),
            &n.to_string(),
            regular(13.),
            MUTED,
        );
        let mut cmd = None;
        let mut mask_target = None;
        let mut layer_pick = None;
        if action(
            ui,
            rect(r.right() - 88., y + 7., 33., 32.),
            ic::FILE_IMAGE,
            "",
            Kind::Ghost,
        )
        .on_hover_text("Place image as layer")
        .clicked()
        {
            self.import_layer(ui.ctx());
        }
        if action(
            ui,
            rect(r.right() - 48., y + 7., 33., 32.),
            ic::PLUS,
            "",
            Kind::Selected,
        )
        .on_hover_text("New transparent layer")
        .clicked()
        {
            cmd = Some(Blank);
        }
        let mut settings = ui.new_child(UiBuilder::new().id_salt("layer_options").max_rect(rect(
            x,
            y + 48.,
            r.width() - 30.,
            38.,
        )));
        let mut props = self.doc.stack().selected().props.clone();
        let old = props.clone();
        if let Some(Change::Opacity(v)) = self.live_change() {
            props.opacity = v;
        }
        let prior_opacity = props.opacity;
        settings.horizontal(|ui| {
            ComboBox::from_id_salt("blend")
                .width(108.)
                .selected_text(MODES[props.mode])
                .show_ui(ui, |ui| {
                    for (i, name) in MODES.iter().enumerate() {
                        ui.selectable_value(&mut props.mode, i, *name);
                    }
                });
            ui.vertical(|ui| {
                ui.set_width((r.width() - 156.).max(94.));
                slider(ui, "Opacity", &mut props.opacity, 0, 100, 100);
            });
        });
        if props.mode != old.mode {
            let mut stack = self.doc.stack().clone();
            stack.selected_mut().props = props;
            self.doc.commit(stack, "Blending", false);
        } else if props.opacity != prior_opacity {
            self.set_change(ui.ctx(), Change::Opacity(props.opacity));
        }
        let stack = self.doc.stack();
        if self.studio.cached != self.doc.current().id {
            let old = std::mem::take(&mut self.studio.thumbs);
            self.studio.thumbs = stack
                .layers
                .iter()
                .map(|layer| {
                    let ptr = Arc::downgrade(&layer.data);
                    let tex = old
                        .iter()
                        .find(|(p, _)| p.ptr_eq(&ptr))
                        .map(|(_, t)| t.clone())
                        .unwrap_or_else(|| texture(ui.ctx(), &scaled(&layer.data, 68), "layer"));
                    (ptr, tex)
                })
                .collect();
            self.studio.cached = self.doc.current().id;
        }
        let list = Rect::from_min_max(pos2(x - 4., y + 98.), r.right_bottom() - vec2(11., 49.));
        let mut sub = ui.new_child(UiBuilder::new().id_salt("stack").max_rect(list));
        sub.spacing_mut().item_spacing.y = 3.;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut sub, |ui| {
                for (idx, l) in stack.layers.iter().enumerate().rev() {
                    let (id, row) = ui.allocate_space(vec2(ui.available_width(), 43.));
                    let active = stack.contains(idx);
                    let eye = ui
                        .interact(
                            rect(row.left(), row.top(), 35., 43.),
                            id.with("eye"),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if eye.clicked() {
                        cmd = Some(Toggle(idx));
                    }
                    let lock = ui
                        .interact(
                            rect(row.right() - 33., row.top(), 33., 43.),
                            id.with("lock"),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if lock.clicked() {
                        cmd = Some(Lock(idx));
                    }
                    let has_mask = l.mask.is_some();
                    let zone = rect(
                        row.left() + 35.,
                        row.top(),
                        row.width() - 68. - if has_mask { 30. } else { 0. },
                        43.,
                    );
                    let entry = ui
                        .interact(zone, id.with("layer"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Ctrl-click to toggle   ·   Shift-click for range   ·   Double-click to rename");
                    if entry.double_clicked() {
                        cmd = Some(Select(idx));
                        self.studio.name = l.props.name.clone();
                        self.dialog = Some(Dialog::Rename);
                    } else if entry.clicked() {
                        let m=arrange::pointer_modifiers(ui);
                        let how=if m.command{arrange::PickLayer::Toggle}
                        else if m.shift{arrange::PickLayer::Range}
                        else{arrange::PickLayer::One};
                        layer_pick=Some((idx,how));
                    }
                    let p = ui.painter();
                    if active || entry.hovered() {
                        p.rect_filled(row, 6, if active { ACTIVE } else { BUTTON });
                    }
                    icon(
                        p,
                        eye.rect.center(),
                        if l.props.visible {
                            ic::EYE
                        } else {
                            ic::EYE_SLASH
                        },
                        17.,
                        if eye.hovered() { GREEN } else { SOFT },
                    );
                    icon(
                        p,
                        lock.rect.center(),
                        if l.props.locked {
                            ic::LOCK_SIMPLE
                        } else {
                            ic::LOCK_SIMPLE_OPEN
                        },
                        16.,
                        if l.props.locked || lock.hovered() {
                            GREEN
                        } else {
                            MUTED
                        },
                    );
                    if stack.active == idx {
                        p.rect_filled(rect(row.left()+1.,row.top()+8.,3.,27.),2,GREEN);
                    }
                    let tex = &self.studio.thumbs[idx].1;
                    let thumb =
                        Rect::from_center_size(zone.left_center() + vec2(21., 0.), vec2(41., 29.));
                    p.rect_filled(thumb, 3, rgb(50, 56, 65));
                    let size = tex.size_vec2() * (thumb.size() / tex.size_vec2()).min_elem();
                    p.image(
                        tex.id(),
                        Rect::from_center_size(thumb.center(), size),
                        UV,
                        Color32::WHITE,
                    );
                    let mut title=zone;
                    if l.props.group.is_some(){title.max.x-=35.;}
                    if l.props.effects.enabled(){
                        title.max.x-=21.;
                        icon(p,title.right_center()+vec2(10.,0.),ic::SPARKLE,16.,GREEN);
                    }
                    label(
                        &p.with_clip_rect(title),
                        zone.left_center() + vec2(52., 0.),
                        &l.props.name,
                        bold(13.),
                        if active { GREEN } else { SOFT },
                    );
                    if let Some(group)=l.props.group{
                        let badge=Rect::from_center_size(zone.right_center()-vec2(16.,0.),vec2(32.,24.));
                        p.rect_filled(badge,4,if active{INK}else{BUTTON});
                        center(p,badge.center(),&format!("G{group}"),bold(12.),GREEN);
                        if ui.interact(badge,id.with("group"),Sense::click()).on_hover_text("Select group").clicked(){
                            layer_pick=Some((idx,arrange::PickLayer::Group));
                        }
                    }
                    if has_mask {
                        let mask = ui
                            .interact(
                                rect(row.right() - 63., row.top(), 30., 43.),
                                id.with("mask"),
                                Sense::click(),
                            )
                            .on_hover_text("Edit mask   ·   Brush hides, eraser restores");
                        icon(
                            p,
                            mask.rect.center(),
                            ic::CIRCLE_HALF,
                            19.,
                            if active && self.studio.mask {
                                GREEN
                            } else {
                                MUTED
                            },
                        );
                        if mask.clicked() {
                            mask_target = Some(idx);
                        }
                    }
                }
            });
        if let Some((idx, how)) = layer_pick {
            self.commit_text();
            self.select_layer(idx, how);
        }
        if let Some(idx) = mask_target {
            self.commit_text();
            self.doc.select(idx);
            self.choose_tool(Tool::Draw);
            self.studio.mask = true;
        }
        let rm = self.doc.stack().selected().mask.is_some();
        let ops = [
            (ic::ARROW_UP, "Move up", Up),
            (ic::ARROW_DOWN, "Move down", Down),
            (ic::COPY, "Duplicate   ·   Ctrl+J", Duplicate),
            (
                ic::CIRCLE_HALF,
                if rm {
                    "Remove layer mask"
                } else {
                    "Add mask from selection"
                },
                Mask,
            ),
            (ic::STACK_SIMPLE, "Merge down", Merge),
            (ic::TRASH, "Delete layer", Delete),
        ];
        for (i, (glyph, title, act)) in ops.into_iter().enumerate() {
            let cx = x + (r.width() - 30.) * (i as f32 + 0.5) / 6.;
            if action(
                ui,
                rect(cx - 17., r.bottom() - 41., 34., 33.),
                glyph,
                "",
                Kind::Ghost,
            )
            .on_hover_text(title)
            .clicked()
            {
                cmd = Some(act);
            }
        }
        if let Some(c) = cmd {
            self.layer_action(c);
        }
    }
}

impl Editor {
    pub fn invert_selection(&mut self) {
        if let Some(mask) = &self.doc.current().selection {
            let mut mask = (**mask).clone();
            imageops::invert(&mut mask);
            self.doc.select_pixels(Some(mask), "Invert selection");
        }
    }
    pub fn clear_selection(&mut self) {
        if !self.writable() {
            return;
        }
        let Some(mask) = &self.doc.current().selection else {
            self.toast("Select an area first.");
            return;
        };
        let mut stack = self.doc.stack().clone();
        let layer = stack.selected_mut();
        layer.align();
        layer.props.lettering = None;
        for (px, m) in Arc::make_mut(&mut layer.data)
            .pixels_mut()
            .zip(mask.pixels())
        {
            px[3] = (px[3] as u16 * (255 - m[0] as u16) / 255) as u8;
        }
        self.doc.commit(stack, "Clear selection", false);
    }
    pub fn copy_selection(&mut self, cut: bool) {
        let mut l = self.doc.stack().selected().clone();
        l.align();
        if let Some(mask) = &self.doc.current().selection {
            for (px, m) in Arc::make_mut(&mut l.data).pixels_mut().zip(mask.pixels()) {
                px[3] = (px[3] as u16 * m[0] as u16 / 255) as u8;
            }
        } else if cut {
            self.toast("Select the area to cut.");
            return;
        }
        self.studio.clipboard = Some(l.data);
        if cut {
            self.clear_selection();
        } else {
            self.toast("Copied to Tintwake clipboard");
        }
    }
    pub fn paste_selection(&mut self) {
        if let Some(data) = &self.studio.clipboard {
            let id = self.doc.current().id;
            self.place((**data).clone(), "Pasted selection");
            if id != self.doc.current().id {
                self.doc.consume_selection()
            }
        } else {
            self.toast("Use Ctrl+C to copy an area in Tintwake.");
        }
    }
    pub fn finish_mark(&mut self, ctx: &Context) {
        let path = std::mem::take(&mut self.stroke);
        let pressure = std::mem::take(&mut self.studio.pressure);
        let Some(&start) = path.first() else {
            return;
        };
        // Invisible ink must not rasterize a type layer or create a history entry.
        if !self.studio.mask
            && self.color[3] == 0
            && (matches!(self.tool, Tool::Draw | Tool::Shape | Tool::Fill)
                || self.tool == Tool::Gradient && self.studio.secondary[3] == 0)
        {
            return;
        }
        let end = *path.last().unwrap();
        let dims = self.doc.stack().dims();
        let (w, h) = dims;

        let x = (start[0] as u32).min(w - 1);
        let y = (start[1] as u32).min(h - 1);
        let mut active = self.doc.stack().selected().clone();
        let coverage = match self.tool {
            Tool::Select | Tool::Shape => paint::shape(dims, start, end, self.studio.ellipse),
            Tool::Lasso => paint::polygon(dims, &path),
            Tool::Fill => {
                active.align();
                paint::flood(&active.data, x, y, self.studio.tolerance)
            }
            Tool::Wand => {
                self.wand(
                    selection::Seed {
                        x,
                        y,
                        mode: self.studio.mark_mode,
                    },
                    false,
                );
                ctx.request_repaint();
                return;
            }
            Tool::Gradient => GrayImage::from_pixel(w, h, Luma([255])),
            Tool::Draw | Tool::Erase | Tool::Clone | Tool::Heal => paint::ribbon(
                dims,
                &path,
                &pressure,
                self.brush_size,
                self.studio.hardness,
            ),
            _ => return,
        };
        if matches!(self.tool, Tool::Select | Tool::Lasso) {
            let mask = if self.studio.feather > 0 {
                imageops::blur(&coverage, self.studio.feather as f32)
            } else {
                coverage
            };
            let result = self
                .studio
                .mark_mode
                .combine(self.doc.current().selection.as_deref(), mask);
            self.doc.select_pixels(
                Some(result),
                if self.tool == Tool::Select {
                    "Marquee"
                } else {
                    "Lasso"
                },
            );
            ctx.request_repaint();
            return;
        }
        if !self.writable() {
            return;
        }
        let mut stack = self.doc.stack().clone();
        let op = paint::Paint {
            tool: self.tool,
            ink: self.color,
            end_color: self.studio.secondary,
            opacity: self.studio.opacity,
            diameter: self.brush_size,
            start,
            end,
            source: &self.doc.current().pixels,
            sample: self.studio.sample,
            selection: self.doc.current().selection.as_deref(),
            mask_mode: self.studio.mask,
        };
        if !self.studio.mask {
            stack.selected_mut().props.lettering = None;
        }
        op.apply(stack.selected_mut(), &coverage);
        let name = match self.tool {
            _ if self.studio.mask => "Paint mask",
            Tool::Erase => "Erase",
            Tool::Clone => "Clone stamp",
            Tool::Heal => "Healing brush",
            Tool::Fill => "Flood fill",
            Tool::Shape => "Shape",
            Tool::Gradient => "Gradient",
            _ => "Brush",
        };
        self.doc.commit(stack, name, false);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_untouched_legacy_sample_gets_type_metadata() {
        let mut original = Layer::new("Series label", Arc::new(legacy_series_pixels()));
        original.props.offset = [9, 16];
        let mut painted = original.clone();
        Arc::make_mut(&mut painted.data)[(12, 15)] = Rgba([255; 4]);
        let stored = original.data.clone();
        restore_sample_type(&mut original);
        restore_sample_type(&mut painted);
        assert!(original.props.lettering.is_some());
        assert!(Arc::ptr_eq(&stored, &original.data));
        assert_eq!(original.props.offset, [9, 16]);
        assert!(painted.props.lettering.is_none());
    }
    #[test]
    fn sample_label_and_title_have_editable_text_bounds() {
        let doc = demo();
        let mut arrange = arrange::Arrange::default();
        let mut stack = doc.stack().clone();
        for index in [2, 3] {
            stack.select_one(index);
            let info = stack.selected().props.lettering.as_ref().unwrap();
            let bounds = arrange.bounds(&stack).unwrap();
            let (w, h) = stack.dims();
            assert!((info.center[0] * w as f32 - bounds.center().x).abs() < 1.);
            assert!((info.center[1] * h as f32 - bounds.center().y).abs() < 1.);
        }
    }
}
