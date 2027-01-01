//! Layer effects use the masked alpha channel. The source pixels and editable
//! text are never modified, and the same composite drives preview and export.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, Weak};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    enabled: bool,
    color: [u8; 3],
    opacity: i16,
    size: i16,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    styles: [Style; 3],
    offset: [i16; 2],
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            styles: [
                Style {
                    enabled: false,
                    color: [6, 9, 20],
                    opacity: 75,
                    size: 9,
                },
                Style {
                    enabled: false,
                    color: [15, 20, 31],
                    opacity: 100,
                    size: 3,
                },
                Style {
                    enabled: false,
                    color: [115, 241, 211],
                    opacity: 85,
                    size: 12,
                },
            ],
            offset: [7, 9],
        }
    }
}
impl Effects {
    pub fn enabled(&self) -> bool {
        self.styles.iter().any(|s| s.enabled && s.opacity > 0)
    }
    pub fn valid(&self) -> bool {
        self.styles
            .iter()
            .all(|s| (0..=100).contains(&s.opacity) && (1..=64).contains(&s.size))
            && self.offset.iter().all(|v| (-256..=256).contains(v))
    }
}

// Two distance passes keep the cost of a wide stroke linear in the image size.
fn stroke(alpha: &GrayImage, radius: i16) -> GrayImage {
    let w = alpha.width() as usize;
    let n = alpha.len();
    let mut d: Vec<u16> = alpha
        .iter()
        .map(|&v| if v == 0 { 32000 } else { 255 - u16::from(v) })
        .collect();
    for i in 0..n {
        let x = i % w;
        if x > 0 {
            d[i] = d[i].min(d[i - 1] + 256);
        }
        if i >= w {
            d[i] = d[i].min(d[i - w] + 256);
            if x > 0 {
                d[i] = d[i].min(d[i - w - 1] + 362);
            }
            if x + 1 < w {
                d[i] = d[i].min(d[i - w + 1] + 362);
            }
        }
    }
    for i in (0..n).rev() {
        let x = i % w;
        if x + 1 < w {
            d[i] = d[i].min(d[i + 1] + 256);
        }
        if i + w < n {
            d[i] = d[i].min(d[i + w] + 256);
            if x > 0 {
                d[i] = d[i].min(d[i + w - 1] + 362);
            }
            if x + 1 < w {
                d[i] = d[i].min(d[i + w + 1] + 362);
            }
        }
    }
    GrayImage::from_raw(
        alpha.width(),
        alpha.height(),
        d.into_iter()
            .map(|v| ((radius as i32 + 1) * 256 - i32::from(v)).clamp(0, 255) as u8)
            .collect(),
    )
    .unwrap()
}

fn render(layer: &Layer) -> RgbaImage {
    let (w, h) = layer.data.dimensions();
    let fx = layer.props.effects;
    let alpha = GrayImage::from_fn(w, h, |x, y| {
        let m = layer.mask.as_ref().map_or(255, |m| m[(x, y)][0]);
        Luma([((u16::from(layer.data[(x, y)][3]) * u16::from(m) + 127) / 255) as u8])
    });
    let mut out = RgbaImage::new(w, h);
    for i in [0, 2, 1] {
        let style = fx.styles[i];
        if !style.enabled || style.opacity == 0 {
            continue;
        }
        let coverage = if i == 1 {
            stroke(&alpha, style.size)
        } else {
            imageops::fast_blur(&alpha, style.size as f32)
        };
        let [dx, dy] = if i == 0 {
            fx.offset.map(i32::from)
        } else {
            [0, 0]
        };
        for (x, y, p) in out.enumerate_pixels_mut() {
            if let Some(v) =
                coverage.get_pixel_checked((x as i32 - dx) as u32, (y as i32 - dy) as u32)
                && v[0] > 0
            {
                let strength = if i == 2 { 2.0 } else { 1.0 };
                engine::mix(
                    p,
                    style.color,
                    (strength * v[0] as f32 / 255.).min(1.) * style.opacity as f32 / 100.,
                );
            }
        }
    }
    for ((p, src), a) in out.pixels_mut().zip(layer.data.pixels()).zip(alpha.iter()) {
        if *a > 0 {
            engine::mix(p, [src[0], src[1], src[2]], *a as f32 / 255.)
        }
    }
    out
}

struct Cached {
    pixels: Weak<RgbaImage>,
    mask: Option<Weak<GrayImage>>,
    effects: Effects,
    output: Arc<RgbaImage>,
}
impl Layer {
    pub fn rendered(&self) -> Self {
        let mut layer = self.clone();
        if !self.props.effects.enabled() {
            return layer;
        }
        // Moving or changing opacity doesn't require re-blurring the layer.
        static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
        let mask = self.mask.as_ref().map(Arc::downgrade);
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let effects = self.props.effects;
        layer.mask = None;
        layer.props.effects = Effects::default();
        if let Some(hit) = cache.iter().find(|c| {
            c.effects == effects
                && c.pixels.as_ptr() == Arc::as_ptr(&self.data)
                && c.mask.as_ref().map(Weak::as_ptr) == mask.as_ref().map(Weak::as_ptr)
        }) {
            layer.data = hit.output.clone();
            return layer;
        }
        layer.data = Arc::new(render(self));
        let limit = 96 * 1024 * 1024;
        cache.retain(|c| c.pixels.strong_count() > 0);
        if layer.data.len() <= limit {
            while cache.len() >= 6
                || cache.iter().map(|c| c.output.len()).sum::<usize>() + layer.data.len() > limit
            {
                cache.remove(0);
            }
            cache.push(Cached {
                pixels: Arc::downgrade(&self.data),
                mask,
                effects,
                output: layer.data.clone(),
            });
        }
        layer
    }
}

impl Editor {
    pub fn effect_options(&mut self, ui: &mut Ui, index: usize) {
        let mut fx = self.doc.stack().selected().props.effects;
        let old = fx;
        ui.horizontal(|ui| {
            if ui.button("‹  Move").clicked() {
                self.studio.effects_tab = None;
            }
            ui.heading("Layer effects");
        });
        let tabs = ["Shadow", "Stroke", "Glow"];
        ui.columns(3, |cols| {
            for (i, title) in tabs.iter().enumerate() {
                if wide(
                    &mut cols[i],
                    "",
                    title,
                    if index == i {
                        Kind::Selected
                    } else {
                        Kind::Solid
                    },
                ) {
                    self.studio.effects_tab = Some(i);
                }
            }
        });
        let style = &mut fx.styles[index];
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut style.enabled,
                ["Drop shadow", "Outer stroke", "Outer glow"][index],
            );
            ui.color_edit_button_srgb(&mut style.color);
        });
        let mut dragging = false;
        dragging |= slider(
            ui,
            "Opacity (%)",
            &mut style.opacity,
            0,
            100,
            [75, 100, 85][index],
        )
        .is_pointer_button_down_on();
        dragging |= slider(
            ui,
            if index == 1 {
                "Width (px)"
            } else {
                "Blur (px)"
            },
            &mut style.size,
            1,
            64,
            [9, 3, 12][index],
        )
        .is_pointer_button_down_on();
        if index == 0 {
            for (a, name) in ["Offset X", "Offset Y"].into_iter().enumerate() {
                dragging |= slider(ui, name, &mut fx.offset[a], -128, 128, [7, 9][a])
                    .is_pointer_button_down_on();
            }
        }
        if style.enabled == old.styles[index].enabled && fx != old {
            fx.styles[index].enabled = true;
        }
        if wide(
            ui,
            ic::ARROW_COUNTER_CLOCKWISE,
            "Reset effects",
            Kind::Ghost,
        ) {
            fx = Effects::default();
        }
        if old != fx && self.writable() {
            let mut stack = self.doc.stack().clone();
            stack.selected_mut().props.effects = fx;
            self.doc
                .commit(stack, "Layer effects", self.studio.effects_sliding);
        }
        self.studio.effects_sliding = dragging;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effects_are_reversible_and_survive_reopening() {
        let mut s = Stack::single(Arc::new(RgbaImage::new(48, 48)));
        let l = s.selected_mut();
        Arc::make_mut(&mut l.data)[(15, 15)] = Rgba([255; 4]);
        let original = l.data.clone();
        for style in &mut l.props.effects.styles {
            style.enabled = true
        }
        let rendered = s.composite();
        assert_eq!(original[(16, 15)][3], 0);
        assert!(rendered[(16, 15)][3] > 0);
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("style.twake");
        let doc = Document::from_stack(s.clone(), Grade::default(), None);
        project::save(doc.current(), &file).unwrap();
        let reopened = project::open(&file).unwrap();
        assert_eq!(reopened.current().pixels, rendered);
        assert_eq!(reopened.stack().selected().data, original);
        s.selected_mut().props.effects = Effects::default();
        assert_eq!(s.composite(), original);
    }
    #[test]
    fn fully_masked_layer_casts_no_shadow() {
        let mut l = Layer::new(
            "masked",
            Arc::new(RgbaImage::from_pixel(6, 6, Rgba([255; 4]))),
        );
        l.props.effects.styles[0].enabled = true;
        l.props.effects.offset = [0; 2];
        l.mask = Some(Arc::new(GrayImage::new(6, 6)));
        assert!(l.rendered().data.pixels().all(|p| p[3] == 0));
    }
}
