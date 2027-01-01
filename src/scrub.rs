//! A drag has a private preview and a single full-resolution commit. The
//! worker owns a snapshot, skips superseded values and never mutates a project.
use super::*;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq)]
pub enum Change {
    Tone(Grade, &'static str),
    Opacity(i16),
    Effects(effects::Effects),
    Transform([i16; 2]),
}

impl Change {
    fn apply(self, doc: &mut Document) {
        match self {
            Self::Tone(grade, name) => doc.adjust(grade, name, false),
            Self::Opacity(value) if doc.stack().selected().props.opacity != value => {
                let mut stack = doc.stack().clone();
                stack.selected_mut().props.opacity = value;
                doc.commit(stack, "Blending", false);
            }
            Self::Effects(value) if doc.stack().selected().props.effects != value => {
                let mut stack = doc.stack().clone();
                stack.selected_mut().props.effects = value;
                doc.commit(stack, "Layer effects", false);
            }
            // Free Transform keeps its own Apply / Cancel transaction.
            _ => {}
        }
    }
}

const PREVIEW_EDGE: u32 = 1024;
enum Base {
    Image(Arc<RgbaImage>),
    Layers {
        stack: Stack,
        grade: Grade,
        free: Option<free_transform::Free>,
        transform: [i16; 2],
        scale: f32,
    },
}
impl Base {
    fn prepare(&mut self) {
        match self {
            Self::Image(pixels) => {
                if pixels.width().max(pixels.height()) > PREVIEW_EDGE {
                    *pixels = Arc::new(scaled(pixels, PREVIEW_EDGE));
                }
            }
            Self::Layers {
                stack, scale, free, ..
            } => {
                let (w, h) = stack.dims();
                if w.max(h) <= PREVIEW_EDGE {
                    return;
                }
                *scale = PREVIEW_EDGE as f32 / w.max(h) as f32;
                let extent = |n: u32| (n as f32 * *scale).round().max(1.) as u32;
                for layer in &mut stack.layers {
                    layer.data = Arc::new(imageops::thumbnail(&*layer.data, extent(w), extent(h)));
                    if let Some(mask) = &mut layer.mask {
                        *mask = Arc::new(imageops::thumbnail(&**mask, extent(w), extent(h)));
                    }
                    layer.props.offset = layer
                        .props
                        .offset
                        .map(|v| (v as f32 * *scale).round() as i32);
                    layer.props.effects = layer.props.effects.rescaled(*scale);
                }
                *free = free.map(|f| f.rescaled(*scale));
            }
        }
    }
    fn render(&self, change: Change) -> Arc<RgbaImage> {
        match self {
            Self::Image(pixels) => {
                let Change::Tone(grade, _) = change else {
                    return pixels.clone();
                };
                Arc::new(grade.render(pixels))
            }
            Self::Layers {
                stack,
                grade,
                free,
                transform,
                scale,
            } => {
                let mut next = stack.clone();
                let mut values = *transform;
                match change {
                    Change::Opacity(v) => next.selected_mut().props.opacity = v,
                    Change::Effects(v) => next.selected_mut().props.effects = v.rescaled(*scale),
                    Change::Transform(v) => values = v,
                    _ => {}
                }
                if let Some(free) = free {
                    free.apply(&mut next, values)
                }
                let image = next.composite();
                if *grade == Grade::default() {
                    image
                } else {
                    Arc::new(grade.render(&image))
                }
            }
        }
    }
}

type FrameSlot = Arc<Mutex<Option<(ColorImage, Histogram)>>>;
pub struct Scrub {
    pub change: Change,
    revision: u64,
    active: usize,
    send: mpsc::Sender<Change>,
    result: FrameSlot,
    pub texture: Option<TextureHandle>,
    pub bins: Option<Histogram>,
}

impl Scrub {
    fn start(ctx: &Context, editor: &Editor, change: Change) -> Self {
        let current = editor.doc.current();
        let mut base = match change {
            Change::Tone(..) => Base::Image(current.pixels.clone()),
            _ => {
                let mut stack = current.stack.clone();
                if editor.studio.edit_type {
                    stack.selected_mut().props.visible = false;
                }
                Base::Layers {
                    stack,
                    grade: current.grade,
                    free: editor.arrange.free,
                    transform: editor.studio.transform,
                    scale: 1.,
                }
            }
        };
        let (send, receive) = mpsc::channel();
        let result: FrameSlot = Arc::default();
        let slot = result.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            base.prepare();
            while let Ok(first) = receive.recv() {
                let mut newest = first;
                loop {
                    match receive.try_recv() {
                        Ok(value) => newest = value,
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => return,
                    }
                }
                let img = base.render(newest);
                let bins = engine::histogram(&img);
                let frame = ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    &img,
                );
                *slot.lock().unwrap() = Some((frame, bins));
                ctx.request_repaint();
            }
        });
        let _ = send.send(change);
        Self {
            change,
            active: current.stack.active,
            revision: current.id,
            send,
            result,
            texture: None,
            bins: None,
        }
    }
    fn poll(&mut self, ctx: &Context) {
        let Some((image, bins)) = self.result.lock().unwrap().take() else {
            return;
        };
        if let Some(texture) = &mut self.texture {
            texture.set(image, TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture("slider preview", image, TextureOptions::LINEAR));
        }
        self.bins = Some(bins);
        ctx.request_repaint();
    }
}

impl Editor {
    pub fn live_change(&self) -> Option<Change> {
        self.scrub.as_ref().map(|s| s.change)
    }
    pub fn set_change(&mut self, ctx: &Context, change: Change) {
        if let Some(live) = self.scrub.as_mut() {
            if live.change != change {
                live.change = change;
                if slider_active(ctx) {
                    let _ = live.send.send(change);
                }
            }
        } else if slider_active(ctx) {
            self.scrub = Some(Scrub::start(ctx, self, change));
        } else {
            change.apply(&mut self.doc);
        }
    }
    pub fn update_preview(&mut self, ctx: &Context) {
        if let Some(live) = &mut self.scrub {
            if live.revision != self.doc.current().id || live.active != self.doc.stack().active {
                self.scrub = None;
            } else if slider_active(ctx) {
                live.poll(ctx);
                return;
            } else if let Some(live) = self.scrub.take() {
                live.change.apply(&mut self.doc);
                ctx.request_repaint();
            }
        }
        self.refresh_photo(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_leaves_source_and_history_untouched_until_commit() {
        let image = RgbaImage::from_pixel(2048, 64, Rgba([50, 120, 200, 255]));
        let mut doc = Document::new(image, None);
        let mut base = Base::Layers {
            stack: doc.stack().clone(),
            grade: Grade::default(),
            free: None,
            transform: [100, 0],
            scale: 1.,
        };
        base.prepare();
        for value in [90, 22, 78] {
            let preview = base.render(Change::Opacity(value));
            assert_eq!(preview.dimensions(), (1024, 32));
            assert_eq!(doc.stack().selected().props.opacity, 100);
            assert_eq!(doc.history.len(), 1);
            assert_eq!(preview[(0, 0)][3], (value as f32 * 2.55).round() as u8);
        }
        Change::Opacity(78).apply(&mut doc);
        assert_eq!(doc.history.len(), 2);
        assert_eq!(doc.current().pixels.dimensions(), (2048, 64));
        assert_eq!(doc.stack().selected().props.opacity, 78);
        doc.cursor -= 1;
        assert_eq!(doc.stack().selected().props.opacity, 100);
        assert!(!doc.dirty());
    }
}
