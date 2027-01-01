use crate::{Rgba8, Tool, engine::mix, layers::Layer};
use image::{GrayImage, Luma, Rgba, RgbaImage};
use std::{collections::VecDeque, sync::Arc};

pub fn flood(image: &RgbaImage, x: u32, y: u32, tolerance: i16) -> GrayImage {
    color_region(image, x, y, true, |p, key| {
        (0..4).all(|i| key[i].abs_diff(p[i]) <= tolerance as u8)
    })
}

pub fn wand(image: &RgbaImage, x: u32, y: u32, tolerance: i16, contiguous: bool) -> GrayImage {
    let limit = i32::from(tolerance).pow(2);
    color_region(image, x, y, contiguous, |p, key| {
        if p[3] == 0 && key[3] == 0 {
            return true;
        }
        (0..4)
            .map(|i| (i32::from(key[i]) - i32::from(p[i])).pow(2))
            .sum::<i32>()
            <= limit
    })
}

fn color_region(
    image: &RgbaImage,
    x: u32,
    y: u32,
    contiguous: bool,
    matches: impl Fn(Rgba<u8>, Rgba<u8>) -> bool,
) -> GrayImage {
    let (w, h) = image.dimensions();
    let (x, y) = (x.min(w - 1), y.min(h - 1));
    let key = image[(x, y)];
    if !contiguous {
        return GrayImage::from_fn(w, h, |x, y| {
            Luma([if matches(image[(x, y)], key) { 255 } else { 0 }])
        });
    }
    let mut mask = GrayImage::new(w, h);
    let mut queue = VecDeque::from([(x, y)]);
    mask[(x, y)] = Luma([255]);
    while let Some((x, y)) = queue.pop_front() {
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx >= w || ny >= h || mask[(nx, ny)][0] != 0 {
                continue;
            }
            let p = image[(nx, ny)];
            if matches(p, key) {
                mask[(nx, ny)] = Luma([255]);
                queue.push_back((nx, ny));
            }
        }
    }
    mask
}

pub fn polygon((w, h): (u32, u32), points: &[[f32; 2]]) -> GrayImage {
    let mut mask = GrayImage::new(w, h);
    if points.len() < 3 {
        return mask;
    }
    let mut xs = Vec::new();
    for y in 0..h {
        let scan = y as f32 + 0.5;
        xs.clear();
        let mut prev = points[points.len() - 1];
        for &[x1, y1] in points {
            let [x0, y0] = prev;
            if (y0 > scan) != (y1 > scan) {
                xs.push((x0 + (x1 - x0) * (scan - y0) / (y1 - y0)).round() as u32);
            }
            prev = [x1, y1];
        }
        xs.sort_unstable();
        for pair in xs.as_chunks::<2>().0 {
            for x in pair[0].min(w)..pair[1].min(w) {
                mask[(x, y)] = Luma([255]);
            }
        }
    }
    mask
}

pub fn shape((w, h): (u32, u32), a: [f32; 2], b: [f32; 2], ellipse: bool) -> GrayImage {
    let mut mask = GrayImage::new(w, h);
    let (cx, cy) = ((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5);
    let (rx, ry) = ((a[0] - b[0]).abs() * 0.5, (a[1] - b[1]).abs() * 0.5);
    for y in (cy - ry) as u32..((cy + ry).ceil() as u32).min(h) {
        for x in (cx - rx) as u32..((cx + rx).ceil() as u32).min(w) {
            let d = if ellipse {
                (((x as f32 + 0.5 - cx) / rx).powi(2) + ((y as f32 + 0.5 - cy) / ry).powi(2)).sqrt()
            } else {
                0.
            };
            mask[(x, y)] = Luma([((0.5 + (1. - d) * rx.min(ry)) * 255.) as u8]);
        }
    }
    mask
}

pub fn ribbon(
    dims: (u32, u32),
    path: &[[f32; 2]],
    pressure: &[f32],
    diameter: i16,
    hardness: i16,
) -> GrayImage {
    let mut out = GrayImage::new(dims.0, dims.1);
    brush_coverage(
        dims,
        path,
        pressure,
        diameter as f32,
        hardness,
        |x, y, a| {
            let v = &mut out[(x, y)][0];
            *v = (*v).max(a);
        },
    );
    out
}

pub fn brush_coverage(
    (w, h): (u32, u32),
    path: &[[f32; 2]],
    pressure: &[f32],
    diameter: f32,
    hardness: i16,
    mut stamp: impl FnMut(u32, u32, u8),
) {
    for (i, &[bx, by]) in path.iter().enumerate() {
        let prev = i.saturating_sub(1);
        let [ax, ay] = path[prev];
        let (dx, dy) = (bx - ax, by - ay);
        let n = (dx.hypot(dy) / (diameter * 0.08).max(0.6)).ceil().max(1.) as u32;
        for j in 1..=n {
            let t = j as f32 / n as f32;
            let (cx, cy) = (ax + dx * t, ay + dy * t);
            let force = |i: usize| pressure.get(i).copied().unwrap_or(1.).clamp(0.05, 1.);
            let r = (diameter * 0.5 * (force(prev) * (1. - t) + force(i) * t)).max(0.5);
            let falloff = (r * (1. - hardness as f32 * 0.01)).max(1.);
            for y in (cy - r - 1.) as u32..((cy + r + 1.) as u32).min(h) {
                for x in (cx - r - 1.) as u32..((cx + r + 1.) as u32).min(w) {
                    let dist =
                        ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let a = ((r + 0.5 - dist) / falloff).clamp(0., 1.);
                    stamp(x, y, (255. * a) as u8);
                }
            }
        }
    }
}

fn local_tone(img: &RgbaImage, x: i32, y: i32, r: i32) -> [f32; 3] {
    let mut out = [0.; 3];
    let mut n = 0.;
    for dy in [-r, 0, r] {
        for dx in [-r, 0, r] {
            if let Some(p) = img.get_pixel_checked((x + dx) as u32, (y + dy) as u32) {
                n += 1.;
                for i in 0..3 {
                    out[i] += p[i] as f32;
                }
            }
        }
    }
    out.map(|c| c / n)
}

pub struct Paint<'a> {
    pub tool: Tool,
    pub ink: Rgba8,
    pub end_color: Rgba8,
    pub opacity: i16,
    pub diameter: i16,
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub source: &'a RgbaImage,
    pub sample: Option<[f32; 2]>,
    pub selection: Option<&'a GrayImage>,
    pub mask_mode: bool,
}
impl Paint<'_> {
    pub fn apply(&self, layer: &mut Layer, coverage: &GrayImage) {
        layer.align();
        let src = self.sample.unwrap_or(self.start);
        let offset = [
            (src[0] - self.start[0]).round() as i32,
            (src[1] - self.start[1]).round() as i32,
        ];
        let (dx, dy) = (self.end[0] - self.start[0], self.end[1] - self.start[1]);
        let len = (dx * dx + dy * dy).max(1e-6);
        let mut mask = if self.mask_mode {
            layer.mask.as_mut().map(Arc::make_mut)
        } else {
            None
        };
        let mut data = mask.is_none().then(|| Arc::make_mut(&mut layer.data));
        let opacity = self.opacity as f32 / 100.;
        let [r, g, b, ink_alpha] = self.ink;
        for (x, y, weight) in coverage.enumerate_pixels() {
            if weight[0] == 0 {
                continue;
            }
            let s = self.selection.map_or(255, |sel| sel[(x, y)][0]);
            let alpha = opacity * weight[0] as f32 * s as f32 / 65025.;
            if alpha == 0. {
                continue;
            }
            if let Some(m) = mask.as_mut() {
                let v = &mut m[(x, y)][0];
                let target = if self.tool == Tool::Erase { 255. } else { 0. };
                *v = (*v as f32 * (1. - alpha) + target * alpha).round() as u8;
                continue;
            }
            let Some(data) = data.as_mut() else {
                continue;
            };
            let p = data.get_pixel_mut(x, y);
            match self.tool {
                Tool::Erase => p[3] = (p[3] as f32 * (1. - alpha)).round() as u8,
                Tool::Clone | Tool::Heal => {
                    let (sx, sy) = (x as i32 + offset[0], y as i32 + offset[1]);
                    if let Some(px) = self.source.get_pixel_checked(sx as u32, sy as u32) {
                        let mut ink = [px[0], px[1], px[2]];
                        if self.tool == Tool::Heal {
                            let r = (self.diameter as i32 / 5).max(2);
                            let a = local_tone(self.source, sx, sy, r);
                            let b = local_tone(self.source, x as i32, y as i32, r);
                            for i in 0..3 {
                                ink[i] = (ink[i] as f32 + b[i] - a[i]) as u8;
                            }
                        }
                        mix(p, ink, alpha * px[3] as f32 / 255.);
                    }
                }
                Tool::Gradient => {
                    let t = (((x as f32 - self.start[0]) * dx + (y as f32 - self.start[1]) * dy)
                        / len)
                        .clamp(0., 1.);
                    // Interpolate premultiplied colors so fading to a transparent
                    // stop can't pull its hidden RGB into the visible gradient.
                    let a = ink_alpha as f32 * (1. - t);
                    let b = self.end_color[3] as f32 * t;
                    let total = a + b;
                    if total > 0. {
                        let ink = std::array::from_fn(|i| {
                            ((self.ink[i] as f32 * a + self.end_color[i] as f32 * b) / total)
                                .round() as u8
                        });
                        mix(p, ink, alpha * total / 255.);
                    }
                }
                _ => mix(p, [r, g, b], alpha * ink_alpha as f32 / 255.),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_paths_and_pressure() {
        let mut img = RgbaImage::new(40, 30);
        for y in 0..30 {
            img[(15, y)] = Rgba([2, 50, 50, 255]);
        }
        let mask = flood(&img, 1, 5, 0);
        assert_eq!(mask[(14, 4)][0], 255);
        assert_eq!(mask[(16, 4)][0], 0);
        let tri = polygon((40, 30), &[[0., 0.], [40., 0.], [0., 30.]]);
        assert_eq!(tri[(3, 3)][0], 255);
        assert_eq!(tri[(33, 23)][0], 0);
        let brush = ribbon((40, 30), &[[4., 15.], [35., 15.]], &[0.2, 1.], 12, 100);
        assert_eq!(brush[(4, 18)][0], 0);
        assert_eq!(brush[(34, 18)][0], 255);
    }

    #[test]
    fn clone_heal_erase_and_restore() {
        let dims = (32, 16);
        let source = RgbaImage::from_fn(32, 16, |x, _| {
            if x < 16 {
                Rgba([200, 100, 10, 255])
            } else {
                Rgba([70, 75, 80, 255])
            }
        });
        let mut layer = Layer::blank("Retouch", dims);
        let mut op = Paint {
            tool: Tool::Clone,
            ink: [0; 4],
            end_color: [0; 4],
            opacity: 100,
            diameter: 10,
            start: [23., 8.],
            end: [24., 8.],
            sample: Some([8., 8.]),
            source: &source,
            mask_mode: false,
            selection: None,
        };
        let line = ribbon(dims, &[op.start, op.end], &[], 10, 100);
        op.apply(&mut layer, &line);
        assert_eq!(layer.data[(23, 8)], source[(8, 8)]);
        op.tool = Tool::Heal;
        op.apply(&mut layer, &line);
        assert_eq!(layer.data[(23, 8)], source[(23, 8)]);
        layer.add_mask(None);
        op.mask_mode = true;
        op.tool = Tool::Draw;
        op.apply(&mut layer, &line);
        assert_eq!(layer.mask.as_ref().unwrap()[(23, 8)][0], 0);
        op.tool = Tool::Erase;
        op.apply(&mut layer, &line);
        assert_eq!(layer.mask.as_ref().unwrap()[(23, 8)][0], 255);
        assert_eq!(layer.data[(23, 8)], source[(23, 8)]);
        op.mask_mode = false;
        op.apply(&mut layer, &line);
        assert_eq!(layer.data[(23, 8)][3], 0);
    }
    #[test]
    fn ink_alpha_combines_with_coverage_selection_and_tool_opacity_once() {
        let source = RgbaImage::new(3, 1);
        let mut coverage = GrayImage::from_pixel(3, 1, Luma([255]));
        coverage[(1, 0)] = Luma([128]);
        let mut mask = GrayImage::from_pixel(3, 1, Luma([255]));
        mask[(1, 0)] = Luma([128]);
        for tool in [Tool::Draw, Tool::Fill, Tool::Shape] {
            let mut layer = Layer::blank("Paint", (3, 1));
            let mut op = Paint {
                tool,
                ink: [250, 70, 10, 128],
                end_color: [0; 4],
                opacity: 50,
                diameter: 3,
                start: [0., 0.],
                end: [2., 0.],
                sample: None,
                source: &source,
                mask_mode: false,
                selection: Some(&mask),
            };
            op.apply(&mut layer, &coverage);
            assert_eq!(layer.data[(0, 0)], Rgba([250, 70, 10, 64]));
            assert_eq!(layer.data[(1, 0)], Rgba([250, 70, 10, 16]));
            op.ink = [0, 20, 255, 0];
            op.apply(&mut layer, &coverage);
            assert_eq!(layer.data[(0, 0)], Rgba([250, 70, 10, 64]));
        }
    }

    #[test]
    fn gradient_interpolates_alpha_without_a_color_fringe() {
        let source = RgbaImage::new(3, 1);
        let coverage = GrayImage::from_pixel(3, 1, Luma([255]));
        let mut op = Paint {
            tool: Tool::Gradient,
            ink: [255, 100, 20, 255],
            end_color: [0, 10, 255, 0],
            opacity: 100,
            diameter: 3,
            start: [0., 0.],
            end: [2., 0.],
            sample: None,
            source: &source,
            mask_mode: false,
            selection: None,
        };
        for _ in 0..2 {
            let mut layer = Layer::blank("Fade", (3, 1));
            op.apply(&mut layer, &coverage);
            assert_eq!(layer.data[(0, 0)][3], op.ink[3]);
            assert_eq!(layer.data[(1, 0)], Rgba([255, 100, 20, 128]));
            assert_eq!(layer.data[(2, 0)][3], op.end_color[3]);
            std::mem::swap(&mut op.ink, &mut op.end_color);
        }
    }

    #[test]
    fn selected_gradient_preserves_other_pixels() {
        let dims = (30, 20);
        let mut layer = Layer::blank("Gradient", dims);
        let base = layer.data.clone();
        let mask = shape(dims, [5., 0.], [20., 20.], false);
        let op = Paint {
            tool: Tool::Gradient,
            ink: [0, 0, 0, 255],
            end_color: [255; 4],
            opacity: 100,
            diameter: 10,
            start: [5., 0.],
            end: [15., 0.],
            sample: None,
            source: &base,
            mask_mode: false,
            selection: Some(&mask),
        };
        op.apply(&mut layer, &GrayImage::from_pixel(30, 20, Luma([255])));
        assert_eq!(layer.data[(10, 8)], Rgba([128, 128, 128, 255]));
        assert_eq!(layer.data[(21, 8)][3], 0);
        assert_eq!(base[(10, 8)][3], 0);
    }
}
