//! Selection masks live at document resolution. Only the outline is sampled
//! at display resolution so zooming in doesn't turn it into large blocks.
use super::*;
use std::sync::Weak;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}
impl Mode {
    pub fn with_modifiers(self, m: Modifiers) -> Self {
        match (m.shift, m.alt) {
            (true, true) => Self::Intersect,
            (true, false) => Self::Add,
            (false, true) => Self::Subtract,
            _ => self,
        }
    }
    pub fn combine(self, previous: Option<&GrayImage>, mut mask: GrayImage) -> GrayImage {
        if let Some(old) = previous
            && self != Self::Replace
        {
            for (new, &base) in mask.iter_mut().zip(old.iter()) {
                *new = match self {
                    Self::Add => base.max(*new),
                    Self::Subtract => base.saturating_sub(*new),
                    Self::Intersect => base.min(*new),
                    Self::Replace => unreachable!(),
                }
            }
        }
        mask
    }
}

pub struct Outline {
    source: Weak<GrayImage>,
    image: Rect,
    area: Rect,
    tex: TextureHandle,
}

fn outline(mask: &GrayImage, image: Rect, area: Rect) -> RgbaImage {
    let (w, h) = mask.dimensions();
    let width = (area.width().ceil() as u32).clamp(1, 4096);
    let height = (area.height().ceil() as u32).clamp(1, 4096);
    // Include a one-pixel margin beyond the viewport to avoid drawing a
    // false selection edge where the canvas was clipped during panning.
    let x0 = (area.min.x - image.min.x) * w as f32 / image.width();
    let y0 = (area.min.y - image.min.y) * h as f32 / image.height();
    let dx = area.width() * w as f32 / image.width() / width as f32;
    let dy = area.height() * h as f32 / image.height() / height as f32;
    let sample = GrayImage::from_fn(width + 2, height + 2, |x, y| {
        let u = x0 + (x as f32 - 0.5) * dx;
        let v = y0 + (y as f32 - 0.5) * dy;
        if u < 0. || v < 0. || u >= w as f32 || v >= h as f32 {
            Luma([0])
        } else {
            mask[(u as u32, v as u32)]
        }
    });
    RgbaImage::from_fn(width, height, |x, y| {
        let inside = |x, y| sample[(x, y)][0] >= 128;
        if inside(x + 1, y + 1)
            && (!inside(x, y + 1)
                || !inside(x + 2, y + 1)
                || !inside(x + 1, y)
                || !inside(x + 1, y + 2))
        {
            let c = if (x + y) % 10 < 5 { 255 } else { 0 };
            Rgba([c, c, c, 255])
        } else {
            Rgba([0; 4])
        }
    })
}

impl Editor {
    pub fn show_selection(&mut self, p: &Painter, image: Rect) {
        let Some(mask) = &self.doc.current().selection else {
            self.studio.outline = None;
            return;
        };
        let area = image.intersect(p.clip_rect());
        if !area.is_positive() {
            return;
        }
        if self.studio.outline.as_ref().is_none_or(|o| {
            o.image != image || o.area != area || o.source.as_ptr() != Arc::as_ptr(mask)
        }) {
            let rgba = outline(mask, image, area);
            let tex = p.ctx().load_texture(
                "selection",
                ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    &rgba,
                ),
                TextureOptions::NEAREST,
            );
            self.studio.outline = Some(Outline {
                source: Arc::downgrade(mask),
                image,
                area,
                tex,
            });
        }
        if let Some(o) = &self.studio.outline {
            p.image(o.tex.id(), area, UV, Color32::WHITE);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Seed {
    pub x: u32,
    pub y: u32,
    pub mode: Mode,
}
impl Editor {
    pub fn wand(&mut self, seed: Seed, refine: bool) {
        let mut area = paint::wand(
            &self.doc.current().pixels,
            seed.x,
            seed.y,
            self.studio.wand_tolerance,
            self.studio.contiguous,
        );
        if self.studio.feather > 0 {
            area = imageops::blur(&area, self.studio.feather as f32)
        }
        self.doc.wand_selection(seed, area, refine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wand_separates_similar_shades_and_islands() {
        let img = RgbaImage::from_fn(3, 1, |x, _| {
            if x == 1 {
                Rgba([23, 27, 39, 255])
            } else {
                Rgba([18, 23, 32, 255])
            }
        });
        assert_eq!(paint::wand(&img, 0, 0, 8, true).into_raw(), vec![255, 0, 0]);
        assert_eq!(
            paint::wand(&img, 0, 0, 8, false).into_raw(),
            vec![255, 0, 255]
        );
        assert_eq!(paint::wand(&img, 0, 0, 12, true).into_raw(), vec![255; 3]);
    }
    #[test]
    fn zoomed_outline_does_not_dim_or_frame_the_viewport() {
        let mask = GrayImage::from_pixel(5, 5, Luma([255]));
        let canvas = rect(0., 0., 100., 100.);
        let area = rect(4., 4., 90., 90.);
        assert!(outline(&mask, canvas, area).pixels().all(|p| p[3] == 0));
        let full = outline(&mask, canvas, canvas);
        assert_eq!(full[(0, 1)][3], 255);
        assert_eq!(full[(1, 1)][3], 0);
    }
}
