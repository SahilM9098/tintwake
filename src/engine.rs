//! Photo operations in straight-alpha, 8-bit RGBA. Preview and export share this pipeline.
use ab_glyph::{Font, ScaleFont, point};
use image::{Rgba, RgbaImage, imageops};
use rayon::prelude::*;

pub const CONTROLS: [&str; 8] = [
    "Exposure",
    "Contrast",
    "Highlights",
    "Shadows",
    "Saturation",
    "Warmth",
    "Tint",
    "Vignette",
];

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize, Debug, PartialEq, Eq)]
pub struct Grade {
    pub curve: [i16; 3],
    pub values: [i16; 8],
}

impl Grade {
    pub fn render(self, src: &RgbaImage) -> RgbaImage {
        self.render_region(src.clone(), (0, 0), src.dimensions())
    }

    // Absolute coordinates keep spatial effects consistent across zoomed tiles.
    pub fn render_region(
        self,
        mut out: RgbaImage,
        (ox, oy): (u32, u32),
        (w, h): (u32, u32),
    ) -> RgbaImage {
        if self == Self::default() {
            return out;
        }
        let [
            exposure,
            contrast,
            highlights,
            shadows,
            saturation,
            warmth,
            tint,
            vignette,
        ] = self.values.map(|v| v as f32 * 0.01);
        let mut lut = [0u8; 256];
        let [a, b, c] = self.curve.map(|v| v as f32);
        let stops = [0., 64. + a, 128. + b, 192. + c, 255.];
        for (i, v) in lut.iter_mut().enumerate() {
            let k = i / 64;
            let t = (i % 64) as f32 / if k == 3 { 63. } else { 64. };
            *v = (stops[k] * (1. - t) + stops[k + 1] * t).round() as u8;
        }
        let multiplier = (exposure * 2.).exp2();
        let slope = contrast + 1.;
        let sat = saturation + 1.;
        let heat = warmth * 39.;
        let stride = out.width() as usize * 4;
        out.par_chunks_mut(stride).enumerate().for_each(|(y, row)| {
            let dy = (2. * (oy + y as u32) as f32 + 1.) / h as f32 - 1.;
            for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let r = px[0] as f32;
                let g = px[1] as f32;
                let b = px[2] as f32;
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let l = luma / 255.;
                let offset = 85. * (shadows * (1. - l).powi(2) + highlights * l * l);
                let mut tone = (luma * multiplier - 127.5) * slope + 127.5 + offset;
                let dx = (2. * (ox + x as u32) as f32 + 1.) / w as f32 - 1.;
                let edge = 1. - vignette * ((dx * dx + dy * dy) * 0.55).powi(2).min(1.);
                let color = sat * multiplier * slope;
                tone += tint * 8.;
                let rgb = [
                    tone + (r - luma) * color + heat,
                    tone + (g - luma) * color - tint * 42.,
                    tone + (b - luma) * color - heat,
                ];
                for i in 0..3 {
                    px[i] = lut[(rgb[i] * edge + 0.5) as u8 as usize];
                }
            }
        });
        out
    }
}

pub type Histogram = [[u32; 128]; 3];

pub fn histogram(img: &RgbaImage) -> Histogram {
    let mut bins = [[0u32; 128]; 3];
    let step = (img.len() / 4 / 180_000).max(1);
    for p in img.pixels().step_by(step) {
        if p[3] != 0 {
            for i in 0..3 {
                bins[i][p[i] as usize / 2] += 1;
            }
        }
    }
    bins
}

pub fn resize(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    // Filter premultiplied colors so transparent pixels don't leak into nearby edges.
    let mut buf = img.clone();
    for p in buf.pixels_mut() {
        let a = p[3] as u32;
        for v in &mut p.0[..3] {
            *v = ((*v as u32 * a + 127) / 255) as u8;
        }
    }
    let mut out = imageops::resize(&buf, w, h, imageops::FilterType::Lanczos3);
    for p in out.pixels_mut() {
        let a = p[3] as u32;
        for v in &mut p.0[..3] {
            *v = (*v as u32 * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8;
        }
    }
    out
}

pub fn mix(pixel: &mut Rgba<u8>, ink: [u8; 3], alpha: f32) {
    let keep = pixel[3] as f32 / 255. * (1. - alpha);
    let total = alpha + keep;
    if total > 0. {
        for i in 0..3 {
            pixel[i] = ((pixel[i] as f32 * keep + ink[i] as f32 * alpha) / total).round() as u8;
        }
        pixel[3] = (total * 255.).round() as u8;
    }
}

pub const BOLD: &[u8] = include_bytes!("../assets/Lato-Bold.ttf");

/// Keep the ink bounds separate from the line origin. Inserting a descender
/// must not shift the rest of the line as the user types.
fn layout_caption(
    text: &str,
    size: f32,
    name: &str,
) -> Option<(ab_glyph::Rect, Vec<ab_glyph::OutlinedGlyph>)> {
    let font = crate::fonts::face(name).into_scaled(size);
    let mut x = 0.;
    let mut prev = None;
    let mut glyphs = Vec::new();
    for c in text.chars() {
        let mut glyph = font.scaled_glyph(c);
        if let Some(id) = prev {
            x += font.kern(id, glyph.id);
        }
        glyph.position = point(x, font.ascent());
        x += font.h_advance(glyph.id);
        prev = Some(glyph.id);
        if let Some(outline) = font.outline_glyph(glyph) {
            glyphs.push(outline);
        }
    }
    let mut rect = glyphs.first()?.px_bounds();
    for g in &glyphs {
        let r = g.px_bounds();
        rect.min.x = rect.min.x.min(r.min.x);
        rect.min.y = rect.min.y.min(r.min.y);
        rect.max.x = rect.max.x.max(r.max.x);
        rect.max.y = rect.max.y.max(r.max.y);
    }
    Some((rect, glyphs))
}

pub fn ink_bounds(text: &str, size: f32, name: &str) -> Option<ab_glyph::Rect> {
    layout_caption(text, size, name).map(|(bounds, _)| bounds)
}

pub fn caption(text: &str, size: f32, [r, g, b]: [u8; 3]) -> Option<RgbaImage> {
    caption_with_font(text, size, [r, g, b, 255], crate::fonts::DEFAULT)
}

pub fn caption_with_font(
    text: &str,
    size: f32,
    [r, g, b, alpha]: crate::Rgba8,
    name: &str,
) -> Option<RgbaImage> {
    let (rect, glyphs) = layout_caption(text, size, name)?;
    let mut out = RgbaImage::new(rect.width() as u32, rect.height() as u32);
    for glyph in glyphs {
        let origin = glyph.px_bounds().min;
        glyph.draw(|gx, gy, a| {
            let px = gx + (origin.x - rect.min.x) as u32;
            let py = gy + (origin.y - rect.min.y) as u32;
            if let Some(p) = out.get_pixel_mut_checked(px, py) {
                mix(p, [r, g, b], a);
            }
        });
    }
    // Tint the combined coverage once, including where glyphs overlap.
    if alpha != 255 {
        for p in out.pixels_mut() {
            p[3] = ((u16::from(p[3]) * u16::from(alpha) + 127) / 255) as u8;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detail_view_matches_full_export() {
        let img = RgbaImage::from_fn(700, 480, |x, y| Rgba([x as u8, y as u8, 150, 255]));
        let grade = Grade {
            curve: [-15, 0, 18],
            values: [17, -10, 42, 8, 9, -11, 0, 89],
        };
        let tile = |src: &RgbaImage| imageops::crop_imm(src, 275, 138, 330, 280).to_image();
        assert_eq!(
            grade.render_region(tile(&img), (275, 138), img.dimensions()),
            tile(&grade.render(&img))
        );
    }
}
