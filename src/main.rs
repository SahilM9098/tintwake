mod arrange;
mod canvas;
mod color_wheel;
mod fonts;
mod free_transform;
mod guides;
mod picker;
use picker::Pick;
mod layers;
mod paint;
mod project;
mod scrub;
mod selection;
use scrub::Change;
mod studio;
mod type_tool;
use image::{GrayImage, Luma, Rgba};
use layers::{Layer, Stack, Transform};
use studio::Studio;
mod document;
mod effects;
mod engine;
mod inspector;
mod widgets;

use document::{Document, Format};
use eframe::egui::*;
use egui_phosphor::regular as ic;
use engine::{Grade, Histogram};
use image::{RgbaImage, imageops};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use widgets::*;

const LOGO: &[u8] = include_bytes!("../assets/tintwake.png");
const SAMPLE: &[u8] = include_bytes!("../assets/Alpenglow.png");

/// Straight (unassociated) RGBA. Transparent colors retain their RGB channels.
type Rgba8 = [u8; 4];

fn main() -> eframe::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(LOGO).expect("bundled icon");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("tintwake")
            .with_icon(icon)
            .with_inner_size([1280., 820.])
            .with_min_inner_size([850., 570.])
            .with_maximized(true),
        ..Default::default()
    };
    let input = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        "Tintwake",
        options,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            Ok(Box::new(Editor::new(&cc.egui_ctx, input)))
        }),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Move,
    Select,
    Lasso,
    Wand,
    Crop,
    Resize,
    Draw,
    Erase,
    Clone,
    Heal,
    Fill,
    Gradient,
    Shape,
    Text,
    Pick,
    Hand,
    Adjust,
    History,
}
const TOOLS: [(Tool, &str, &str); 18] = [
    (Tool::Move, ic::ARROWS_OUT_CARDINAL, "Move & transform · V"),
    (Tool::Select, ic::SELECTION, "Marquee · M"),
    (Tool::Lasso, ic::LASSO, "Lasso · L"),
    (Tool::Wand, ic::MAGIC_WAND, "Magic wand · W"),
    (Tool::Crop, ic::CROP, "Crop · C"),
    (Tool::Resize, ic::RESIZE, "Resize · R"),
    (Tool::Draw, ic::PAINT_BRUSH, "Brush · B"),
    (Tool::Erase, ic::ERASER, "Eraser · E"),
    (Tool::Clone, ic::STAMP, "Clone stamp · S"),
    (Tool::Heal, ic::BANDAIDS, "Healing brush · J"),
    (Tool::Fill, ic::PAINT_BUCKET, "Flood fill · F"),
    (Tool::Gradient, ic::GRADIENT, "Gradient · G"),
    (Tool::Shape, ic::SHAPES, "Shapes · U"),
    (Tool::Text, ic::TEXT_T, "Text · T"),
    (Tool::Pick, ic::EYEDROPPER, "Eyedropper · I"),
    (Tool::Hand, ic::HAND_PALM, "Pan · P"),
    (Tool::Adjust, ic::SLIDERS_HORIZONTAL, "Tone & color · A"),
    (Tool::History, ic::CLOCK_COUNTER_CLOCKWISE, "History · H"),
];
enum Intent {
    New,
    Open(PathBuf),
    Close,
}
enum Dialog {
    New,
    Rename,
    Keys,
    Export,
    Discard(Intent),
    Error(String),
}
enum Output {
    Picked(Pick, Option<PathBuf>),
    Opened(Box<Document>),
    Imported(RgbaImage, String),
    Project(PathBuf),
    Resized(Stack),
    Saved(PathBuf),
}
type TaskResult = Result<Output, String>;

fn texture(ctx: &Context, img: &RgbaImage, name: &str) -> TextureHandle {
    let limit = ctx.input(|i| i.max_texture_side) as u32;
    let reduced;
    let img = if img.width().max(img.height()) > limit {
        reduced = scaled(img, limit);
        &reduced
    } else {
        img
    };
    let color = ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    );
    ctx.load_texture(name, color, TextureOptions::LINEAR)
}

struct Preview {
    source: Arc<RgbaImage>,
    reduced: Option<RgbaImage>,
    texture: TextureHandle,
    grade: Grade,
    bins: Histogram,

    detail: Option<canvas::Detail>,
    brush: Option<canvas::BrushPreview>,
}

impl Preview {
    fn new(ctx: &Context, source: Arc<RgbaImage>) -> Self {
        let reduced = if source.width().max(source.height()) > 2200 {
            Some(scaled(&source, 2200))
        } else {
            None
        };
        let base = reduced.as_ref().unwrap_or(&source);
        let bins = engine::histogram(base);
        let texture = texture(ctx, base, "photo");
        Self {
            source,
            reduced,
            texture,
            grade: Grade::default(),
            bins,

            detail: None,
            brush: None,
        }
    }
    fn refresh(&mut self, ctx: &Context, source: &Arc<RgbaImage>, grade: Grade) {
        if !Arc::ptr_eq(&self.source, source) {
            *self = Self::new(ctx, source.clone());
        }
        if self.grade != grade {
            let next = grade.render(self.reduced.as_ref().unwrap_or(&self.source));
            self.texture = texture(ctx, &next, "photo");
            self.bins = engine::histogram(&next);
            self.grade = grade;
        }
    }
}

struct Editor {
    studio: Studio,
    doc: Document,
    arrange: arrange::Arrange,
    logo: TextureHandle,
    preview: Preview,
    original_texture: Option<TextureHandle>,
    tool: Tool,
    view: canvas::View,
    crop: canvas::Crop,
    stroke: Vec<[f32; 2]>,
    brush_size: i16,
    color: Rgba8,
    palette: color_wheel::Palette,
    text: String,
    text_size: i16,
    font_name: String,
    editor_font: String,
    font_search: String,
    inline: Option<type_tool::Inline>,
    size: [u32; 2],
    linked: bool,
    compare: bool,
    scrub: Option<scrub::Scrub>,
    dialog: Option<Dialog>,
    allow_close: bool,
    job: Option<(&'static str, mpsc::Receiver<TaskResult>)>,
    format: Format,
    quality: i16,
    notice: Option<(String, Instant)>,
}

fn shortcut_event(events: &[Event]) -> Option<(Key, Modifiers)> {
    events.iter().find_map(|event| match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some((*key, *modifiers)),
        Event::Copy => Some((Key::C, Modifiers::COMMAND)),
        Event::Cut => Some((Key::X, Modifiers::COMMAND)),
        Event::Paste(_) => Some((Key::V, Modifiers::COMMAND)),
        _ => None,
    })
}

impl Editor {
    fn new(ctx: &Context, input: Option<PathBuf>) -> Self {
        let mut dialog = None;
        let doc = input
            .and_then(|path| match project::open(&path) {
                Ok(doc) => Some(doc),
                Err(e) => {
                    dialog = Some(Dialog::Error(format!("Could not open the file. {e}")));
                    None
                }
            })
            .unwrap_or_else(studio::demo);
        let preview = Preview::new(ctx, doc.original.clone());
        let logo = texture(
            ctx,
            &image::load_from_memory(LOGO).unwrap().into_rgba8(),
            "icon",
        );
        Self {
            text_size: (doc.stack().dims().1 / 16).clamp(12, 100) as i16,
            doc,
            studio: Studio::default(),
            arrange: Default::default(),
            logo,
            preview,
            original_texture: None,
            tool: Tool::Move,
            view: Default::default(),
            crop: Default::default(),
            stroke: vec![],
            brush_size: 24,
            color: [255; 4],
            palette: Default::default(),
            text: String::new(),
            font_name: fonts::default_name(),
            editor_font: fonts::default_name(),
            font_search: String::new(),
            inline: None,
            size: [1, 1],
            linked: true,
            compare: false,
            scrub: None,
            dialog,
            allow_close: false,
            job: None,
            format: Format::Png,
            quality: 92,
            notice: None,
        }
    }

    fn choose_tool(&mut self, tool: Tool) {
        self.studio.effects_tab = None;
        self.text.clear();
        self.inline = None;
        self.studio.edit_type = false;
        self.tool = tool;
        self.stroke.clear();
        self.preview.brush = None;
        self.studio.pressure.clear();
        self.arrange.cancel();
        self.studio.transform = [100, 0];
        if !matches!(tool, Tool::Draw | Tool::Erase) {
            self.studio.mask = false;
        }
        self.crop = Default::default();

        let (w, h) = self.doc.current().pixels.dimensions();
        self.size = [w, h];
        if tool == Tool::Crop {
            self.view = Default::default();
        }
    }

    fn jump(&mut self, index: usize) {
        if index >= self.doc.history.len() || self.doc.cursor == index {
            return;
        }
        let dims = self.doc.current().pixels.dimensions();
        self.doc.cursor = index;
        if self.doc.current().pixels.dimensions() != dims {
            self.view = Default::default();
            self.studio.sample = None;
        }
        self.studio.mask = false;
        self.choose_tool(self.tool);
    }

    fn run(
        &mut self,
        ctx: &Context,
        title: &'static str,
        task: impl FnOnce() -> TaskResult + Send + 'static,
    ) {
        let (sender, receiver) = mpsc::channel();
        self.job = Some((title, receiver));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(task());
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &Context) {
        let Some((_, receiver)) = &self.job else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("The operation stopped unexpectedly.".into())
            }
        };
        self.job = None;
        match result {
            Ok(Output::Picked(_, None)) => {}
            Ok(Output::Picked(op, Some(path))) => self.picked(ctx, op, path),
            Ok(Output::Opened(doc)) => self.replace_document(*doc),
            Ok(Output::Project(path)) => {
                self.doc.project = Some(path);
                self.doc.mark_saved();
                self.toast("Project saved");
            }
            Ok(Output::Imported(img, name)) => self.place(img, &name),
            Ok(Output::Resized(stack)) => {
                self.doc.commit(stack, "Resize", false);
                self.geometry_changed();
                self.choose_tool(Tool::Move);
            }
            Ok(Output::Saved(file)) => {
                self.notice = Some((
                    format!(
                        "Exported {}",
                        file.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    Instant::now(),
                ));
            }
            Err(message) => self.dialog = Some(Dialog::Error(message)),
        }
    }

    fn request(&mut self, ctx: &Context, intent: Intent) {
        self.commit_text();
        if self.doc.dirty() {
            self.dialog = Some(Dialog::Discard(intent));
        } else {
            self.proceed(ctx, intent);
        }
    }
    fn proceed(&mut self, ctx: &Context, intent: Intent) {
        match intent {
            Intent::Close => {
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Intent::New => {
                let [w, h] = self.studio.new_size;
                let bg = if self.studio.transparent {
                    Rgba([0; 4])
                } else {
                    Rgba([255; 4])
                };
                self.replace_document(Document::new(RgbaImage::from_pixel(w, h, bg), None));
            }
            Intent::Open(path) => self.run(ctx, "Opening file", move || {
                project::open(&path)
                    .map(|doc| Output::Opened(Box::new(doc)))
                    .map_err(|e| format!("Could not open file. {e}"))
            }),
        }
    }
    fn open(&mut self, ctx: &Context) {
        self.pick(ctx, Pick::Open);
    }
    fn export(&mut self, ctx: &Context) {
        self.pick(ctx, Pick::Export(self.format));
    }
    fn export_to(&mut self, ctx: &Context, format: Format, mut path: PathBuf) {
        if path.extension().is_none() {
            path.set_extension(format.ext());
            if path.exists() {
                self.dialog=Some(Dialog::Error("A file with that extension already exists. Include the extension in your filename to confirm replacement.".into()));
                return;
            }
        }
        if !format.accepts(&path) {
            self.dialog = Some(Dialog::Error(format!(
                "Please choose a filename ending in .{} for this format.",
                format.ext()
            )));
            return;
        }
        let edit = self.doc.current().clone();
        let quality = self.quality as u8;
        self.run(ctx, "Exporting image", move || {
            let out = edit.grade.render(&edit.pixels);
            document::save(out, &path, format, quality)
                .map(|()| Output::Saved(path))
                .map_err(|e| format!("Export failed. {e}"))
        });
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if Popup::is_any_open(ctx) {
            return;
        }
        // Ctrl can already be released by the end of a busy frame. Read
        // modifiers from the event that actually caused the shortcut.
        let Some((pressed, modifiers)) = ctx.input(|i| shortcut_event(&i.events)) else {
            return;
        };
        let key = |k| pressed == k;
        if self.inline.is_some() {
            if key(Key::Escape) {
                self.choose_tool(Tool::Move);
            } else if key(Key::Enter) {
                self.commit_text();
            } else if modifiers.command && key(Key::S) {
                self.save_project(ctx, modifiers.shift);
            } else if modifiers.command && key(Key::E) {
                self.commit_text();
                self.dialog = Some(Dialog::Export);
            }
            return;
        }
        if ctx.wants_keyboard_input() && matches!(self.tool, Tool::Resize | Tool::Move) {
            return;
        }
        if self.arrange.free.is_some() {
            if key(Key::Escape) {
                self.choose_tool(Tool::Move);
            } else if key(Key::Enter) {
                self.commit_free();
            } else if modifiers.command && key(Key::S) {
                self.toast("Apply the transform first, or press Esc to cancel it.");
            }
            return;
        }
        if modifiers.command {
            if key(Key::T) {
                self.begin_free();
            } else if key(Key::N) {
                self.dialog = Some(Dialog::New);
            } else if key(Key::S) {
                self.save_project(ctx, modifiers.shift);
            } else if key(Key::D) {
                self.doc.select_pixels(None, "Deselect");
            } else if key(Key::A) {
                let (w, h) = self.doc.stack().dims();
                self.doc
                    .select_pixels(Some(GrayImage::from_pixel(w, h, Luma([255]))), "Select all");
            } else if key(Key::G) {
                self.group_layers(modifiers.shift);
            } else if key(Key::R) {
                self.arrange.options.rulers = !self.arrange.options.rulers;
                self.save_options();
            } else if key(Key::J) {
                self.layer_action(studio::Command::Duplicate);
            } else if key(Key::C) || key(Key::X) {
                self.copy_selection(key(Key::X));
            } else if key(Key::V) {
                self.paste_selection();
            } else if key(Key::I) {
                self.invert_selection();
            } else if key(Key::O) {
                self.open(ctx);
            } else if key(Key::E) {
                self.commit_text();
                self.dialog = Some(Dialog::Export);
            } else if key(Key::Y) || key(Key::Z) && modifiers.shift {
                self.jump(self.doc.cursor + 1);
            } else if key(Key::Z) {
                self.jump(self.doc.cursor.saturating_sub(1));
            }
        } else if key(Key::X) {
            self.swap_colors();
        } else if key(Key::D) {
            self.reset_colors();
        } else if self.tool == Tool::Move
            && matches!(
                pressed,
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
            )
        {
            let step = if modifiers.shift { 10 } else { 1 };
            self.nudge(match pressed {
                Key::ArrowLeft => [-step, 0],
                Key::ArrowRight => [step, 0],
                Key::ArrowUp => [0, -step],
                _ => [0, step],
            });
        } else if key(Key::Delete) {
            self.clear_selection();
        } else if key(Key::OpenBracket) {
            self.brush_size = (self.brush_size - 5).max(1);
        } else if key(Key::CloseBracket) {
            self.brush_size = (self.brush_size + 5).min(512);
        } else if key(Key::F1) {
            self.dialog = Some(Dialog::Keys);
        } else if key(Key::Escape) {
            if self.arrange.delta() != [0; 2] || self.arrange.guide_drag.is_some() {
                self.arrange.cancel();
            } else if !self.stroke.is_empty() {
                self.stroke.clear();
                self.studio.pressure.clear();
            } else if self.doc.current().selection.is_some()
                && self.tool != Tool::Crop
                && self.studio.transform == [100, 0]
            {
                self.doc.select_pixels(None, "Deselect");
            } else {
                self.choose_tool(Tool::Move);
            }
        } else if key(Key::Num0) {
            self.view = Default::default();
        } else if key(Key::Num1) {
            self.view.zoom = Some(1. / ctx.pixels_per_point());
            self.view.pan = Vec2::ZERO;
        } else if key(Key::Enter) && self.tool == Tool::Crop {
            self.apply_crop();
        } else {
            for (k, tool) in [
                (Key::V, Tool::Move),
                (Key::M, Tool::Select),
                (Key::L, Tool::Lasso),
                (Key::W, Tool::Wand),
                (Key::S, Tool::Clone),
                (Key::J, Tool::Heal),
                (Key::G, Tool::Gradient),
                (Key::F, Tool::Fill),
                (Key::U, Tool::Shape),
                (Key::I, Tool::Pick),
                (Key::P, Tool::Hand),
                (Key::A, Tool::Adjust),
                (Key::C, Tool::Crop),
                (Key::R, Tool::Resize),
                (Key::B, Tool::Draw),
                (Key::E, Tool::Erase),
                (Key::T, Tool::Text),
                (Key::H, Tool::History),
            ] {
                if key(k) {
                    self.choose_tool(tool);
                }
            }
        }
    }

    fn top(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0, PANEL);
        line(p, r.left_bottom(), r.right_bottom());
        let y = r.center().y;
        p.image(
            self.logo.id(),
            rect(r.left() + 17., y - 18., 36., 36.),
            UV,
            Color32::WHITE,
        );
        label(p, pos2(r.left() + 62., y), "Tintwake", bold(21.), TEXT);
        let x = r.left() + 169.;
        line(p, pos2(x, y - 13.), pos2(x, y + 13.));
        if action(
            ui,
            rect(x + 16., y - 17., 88., 34.),
            ic::FOLDER_OPEN,
            "Open",
            Kind::Solid,
        )
        .on_hover_text("Open an image  ·  Ctrl+O")
        .clicked()
        {
            self.open(ui.ctx());
        }
        if action(
            ui,
            rect(x + 110., y - 17., 34., 34.),
            ic::FILE_PLUS,
            "",
            Kind::Ghost,
        )
        .on_hover_text("New canvas  ·  Ctrl+N")
        .clicked()
        {
            self.dialog = Some(Dialog::New);
        }
        if action(
            ui,
            rect(x + 150., y - 17., 34., 34.),
            ic::FLOPPY_DISK,
            "",
            Kind::Ghost,
        )
        .on_hover_text("Save project  ·  Ctrl+S")
        .clicked()
        {
            self.save_project(ui.ctx(), false);
        }
        for (i, (glyph, name, idx)) in [
            (
                ic::ARROW_ARC_LEFT,
                "Undo  ·  Ctrl+Z",
                self.doc.cursor.saturating_sub(1),
            ),
            (
                ic::ARROW_ARC_RIGHT,
                "Redo  ·  Ctrl+Shift+Z",
                self.doc.cursor + 1,
            ),
        ]
        .iter()
        .enumerate()
        {
            let enabled = *idx != self.doc.cursor && *idx < self.doc.history.len();
            let kind = if enabled { Kind::Ghost } else { Kind::Disabled };
            if action(
                ui,
                rect(x + 198. + i as f32 * 38., y - 17., 34., 34.),
                glyph,
                "",
                kind,
            )
            .on_hover_text(*name)
            .clicked()
            {
                self.jump(*idx);
            }
        }
        let mut name = self.doc.name();
        let limit = ((r.width() - 740.) / 8.).clamp(9., 48.) as usize;
        if name.chars().count() > limit {
            name = name.chars().take(limit - 1).collect::<String>() + "…";
        }
        if self.doc.dirty() {
            name.push_str("  •");
        }
        center(p, pos2(r.center().x + 66., y), &name, bold(15.), SOFT);
        let btn = action(
            ui,
            rect(r.right() - 250., y - 17., 108., 34.),
            ic::COLUMNS,
            "Compare",
            if self.compare {
                Kind::Selected
            } else {
                Kind::Ghost
            },
        );
        self.compare = btn
            .on_hover_text("Hold to see the original  ·  Space")
            .is_pointer_button_down_on()
            || self.inline.is_none()
                && !ui.ctx().wants_keyboard_input()
                && ui.input(|i| i.key_down(Key::Space));
        if action(
            ui,
            rect(r.right() - 127., y - 18., 109., 36.),
            ic::EXPORT,
            "Export",
            Kind::Accent,
        )
        .on_hover_text("Export a copy  ·  Ctrl+E")
        .clicked()
        {
            self.commit_text();
            self.dialog = Some(Dialog::Export);
        }
    }

    fn rail(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0, RAIL);
        line(p, r.right_top(), r.right_bottom());
        let gap = ((r.height() - 131.) / 9.).clamp(37., 51.);
        for (i, (tool, glyph, name)) in TOOLS.into_iter().enumerate() {
            let area = rect(
                r.left() + 7. + (i % 2) as f32 * 40.,
                r.top() + 12. + (i / 2) as f32 * gap,
                37.,
                gap - 4.,
            );
            let btn = ui
                .interact(area, ui.id().with(("tool", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(name);
            if btn.clicked() {
                self.commit_text();
                self.choose_tool(tool);
            }
            let fg = if self.tool == tool {
                p.rect_filled(area, 7, ACTIVE);
                GREEN
            } else if btn.hovered() {
                p.rect_filled(area, 7, BUTTON);
                TEXT
            } else {
                SOFT
            };
            icon(p, area.center(), glyph, 22., fg);
        }
        let y = r.top() + gap * 9. + 27.;
        self.color_controls(ui, r, y);
        if action(
            ui,
            Rect::from_center_size(r.center_bottom() - vec2(0., 30.), vec2(42., 38.)),
            ic::KEYBOARD,
            "",
            Kind::Ghost,
        )
        .on_hover_text("Keyboard shortcuts  ·  F1")
        .clicked()
        {
            self.dialog = Some(Dialog::Keys);
        }
    }
}

impl Editor {
    fn dialogs(&mut self, ctx: &Context) {
        let frame = Frame::window(&ctx.style()).inner_margin(22);
        if let Some((message, _)) = &self.job {
            let cancel = Modal::new(Id::new("busy"))
                .frame(frame)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(*message);
                    });
                    *message == picker::WAITING && ui.button("Cancel request").clicked()
                })
                .inner;
            // File pickers only send paths. Dropping the receiver cannot race a write.
            if cancel {
                self.job = None;
                ctx.request_repaint();
            }
            return;
        }
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let mut close = false;
        let mut yes = false;
        let modal=Modal::new(Id::new("dialog")).frame(frame).show(ctx,|ui|{
            ui.set_width(340.);
            match &dialog {
                Dialog::New=>{
                    ui.heading("New canvas");
                    divider(ui);
                    for (idx,title) in ["Width","Height"].iter().enumerate(){
                        ui.horizontal(|ui|{ui.add_sized([80.,30.],Label::new(*title));ui.add(DragValue::new(&mut self.studio.new_size[idx]).range(1..=document::MAX_EDGE));ui.label("px");});
                    }
                    ui.horizontal(|ui|{
                        for (label,size) in [("Square",[1080,1080]),("HD",[1920,1080]),("4K",[3840,2160]),("Portrait",[1080,1350])]{
                            if ui.button(label).clicked(){self.studio.new_size=size;}
                        }
                    });
                    ui.checkbox(&mut self.studio.transparent,"Transparent background");
                    let [w,h]=self.studio.new_size;
                    let valid=document::valid_size(w,h);
                    if !valid{hint(ui,"Maximum canvas size is 48 megapixels.");}
                    yes=wide(ui,ic::FILE_PLUS,"Create canvas",if valid{Kind::Accent}else{Kind::Disabled});
                    close=wide(ui,"","Cancel",Kind::Ghost);
                }
                Dialog::Rename=>{
                    ui.heading("Rename layer");
                    let response=ui.add(TextEdit::singleline(&mut self.studio.name).char_limit(80).desired_width(f32::INFINITY));
                    if ui.memory(|m|m.focused().is_none()){response.request_focus();}
                    yes=wide(ui,ic::CHECK,"Rename",Kind::Accent)||ui.input(|i|i.key_pressed(Key::Enter));
                    close=wide(ui,"","Cancel",Kind::Ghost);
                }
                Dialog::Keys=>{
                    ui.heading("Keyboard shortcuts");
                    divider(ui);
                    ScrollArea::vertical().max_height((ctx.content_rect().height()-190.).max(170.)).show(ui,|ui|{
                        Grid::new("keys").spacing([22.,9.]).show(ui,|ui|{
                            for (name,keys) in [
                                ("Open image","Ctrl + O"),
                                ("Save project / Save as","Ctrl + S / Ctrl + Shift + S"),
                                ("New / Export","Ctrl + N / Ctrl + E"),
                                ("Undo / Redo","Ctrl + Z / Ctrl + Shift + Z"),
                                ("Move / Free Transform","V / Ctrl + T"),
                                ("Pick a layer on canvas","Ctrl + click"),
                                ("Toggle / Range in Layers","Ctrl / Shift + click"),
                                ("Group / Ungroup","Ctrl + G / Ctrl + Shift + G"),
                                ("Rulers and guides","Ctrl + R"),
                                ("Nudge 1 px / 10 px","Arrows / Shift + arrows"),
                                ("Constrain / Bypass snap","Shift / Alt while dragging"),
                                ("Duplicate layer","Ctrl + J"),
                                ("Copy / Cut / Paste","Ctrl + C / X / V"),
                                ("Deselect / Invert","Ctrl + D / Ctrl + I"),
                                ("Brush size","[  /  ]"),
                                ("Swap / Reset colors","X / D"),
                                ("Show original","Hold Space"),
                                ("Zoom / Pan","Scroll / Middle drag"),
                                ("Fit / Actual size","0 / 1"),
                                ("Adjust / Crop / Resize","A / C / R"),
                                ("Draw / Erase / Text","B / E / T"),
                                ("History","H"),
                                ("Apply / Cancel","Enter / Esc"),
                            ] {
                                ui.label(name);ui.colored_label(GREEN,keys);ui.end_row();
                            }
                        });
                    });
                    ui.add_space(12.);
                    close=wide(ui,"","Done",Kind::Solid);
                }
                Dialog::Error(msg)=>{
                    ui.heading("Image editor");
                    hint(ui,msg);ui.add_space(12.);
                    close=wide(ui,"","Close",Kind::Solid);
                }
                Dialog::Discard(intent)=>{
                    ui.heading("Discard unsaved changes?");
                    hint(ui,match intent{
                        Intent::Close=>"Closing Tintwake will discard your changes. Return to the editor to save the project first.",
                        Intent::Open(_)|Intent::New=>"Opening another canvas will discard your changes. Return to the editor to save the project first.",
                    });
                    ui.add_space(10.);
                    yes=wide(ui,"","Discard changes",Kind::Solid);
                    close=wide(ui,"","Keep editing",Kind::Accent);
                }
                Dialog::Export=>{
                    ui.heading("Export image");
                    let (w,h)=self.doc.current().pixels.dimensions();
                    hint(ui,&format!("{}   ×   {} pixels",w,h));
                    divider(ui);
                    ui.label("File format");
                    ui.columns(3,|cols|{
                        for (col,fmt) in cols.iter_mut().zip([Format::Png,Format::Jpeg,Format::Webp]){
                            let k=if self.format==fmt{Kind::Selected}else{Kind::Solid};
                            if wide(col,"",&fmt.ext().to_uppercase(),k){self.format=fmt;}
                        }
                    });
                    ui.add_space(4.);
                    if self.format==Format::Jpeg {
                        slider(ui,"Quality",&mut self.quality,1,100,92);
                        hint(ui,"Transparent areas will be filled with white.");
                    } else {hint(ui,"Lossless image with transparency.");}
                    if self.arrange.free.is_some() {
                        hint(ui,"Apply the transform first to include it.");
                    } else if self.tool==Tool::Crop {
                        hint(ui,"Apply the crop first to export only the selection.");
                    }
                    ui.add_space(10.);
                    yes=wide(ui,ic::EXPORT,"Choose destination",Kind::Accent);
                    close=wide(ui,"","Cancel",Kind::Ghost);
                }
            }
        });
        if yes {
            match dialog {
                Dialog::Discard(intent) => self.proceed(ctx, intent),
                Dialog::New => self.request(ctx, Intent::New),
                Dialog::Rename => self.layer_action(studio::Command::Rename),
                Dialog::Export => self.export(ctx),
                _ => {}
            }
        } else if !close && !modal.should_close() {
            self.dialog = Some(dialog);
        }
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let was_busy = self.job.is_some();
        self.poll(ctx);
        if ctx.input(|i| i.viewport().close_requested()) && self.palette.active() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cancel_palette();
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.commit_text();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && (self.doc.dirty() || self.job.is_some())
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.job.is_none() {
                self.dialog = Some(Dialog::Discard(Intent::Close));
            }
        }
        let available = self.job.is_none() && self.dialog.is_none();
        if available && !was_busy && !slider_active(ctx) && !self.palette.active() {
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.request(ctx, Intent::Open(path));
            } else {
                self.shortcuts(ctx);
            }
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(CANVAS))
            .show(ctx, |ui| {
                if !available || self.job.is_some() || self.dialog.is_some() || was_busy {
                    ui.disable();
                }
                let r = ui.max_rect();
                let top = rect(r.left(), r.top(), r.width(), 62.);
                let rail = rect(r.left(), top.bottom(), 92., r.height() - top.height());
                let sidebar = if r.width() < 1060. { 274. } else { 312. };
                let panel = rect(r.right() - sidebar, top.bottom(), sidebar, rail.height());
                let work = Rect::from_min_max(rail.right_top(), panel.left_bottom());
                self.top(ui, top);
                if self.job.is_some() || self.dialog.is_some() {
                    ui.disable();
                }
                self.rail(ui, rail);
                let split = panel.bottom() - (panel.height() * 0.44).clamp(235., 420.);
                self.layer_panel(ui, Rect::from_min_max(pos2(panel.left(), split), panel.max));
                self.inspector(
                    ui,
                    Rect::from_min_max(panel.min, pos2(panel.right(), split)),
                );
                self.update_preview(ctx);
                self.workspace(ui, work);
                if let Some((msg, start)) = &self.notice {
                    if start.elapsed() < Duration::from_secs(4) {
                        let galley =
                            ui.painter()
                                .layout(msg.clone(), bold(14.), INK, work.width() - 60.);
                        let at = work.center_top() + vec2(0., 34.);
                        ui.painter().rect_filled(
                            Rect::from_center_size(at, galley.size() + vec2(32., 18.)),
                            10,
                            GREEN,
                        );
                        ui.painter().galley(at - galley.size() / 2., galley, INK);
                        ctx.request_repaint_after(Duration::from_millis(200));
                    } else {
                        self.notice = None;
                    }
                }
                if available && ctx.input(|i| !i.raw.hovered_files.is_empty()) {
                    ui.painter()
                        .rect_filled(r, 0, Color32::from_black_alpha(190));
                    center(
                        ui.painter(),
                        r.center(),
                        "Drop to open image",
                        bold(25.),
                        GREEN,
                    );
                }
            });
        if self.palette.active() {
            self.show_palette(ctx);
        } else {
            self.dialogs(ctx);
        }
        end_slider_frame(ctx);
    }
}

fn scaled(img: &RgbaImage, long_edge: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let ratio = (long_edge as f64 / w.max(h) as f64).min(1.);
    let extent = |n: u32| ((n as f64 * ratio).round() as u32).max(1);
    imageops::thumbnail(img, extent(w), extent(h))
}
