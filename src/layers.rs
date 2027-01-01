//! A stack of copy-on-write raster planes, composed bottom to top.
use crate::engine;
use image::{GrayImage, Luma, Rgba, RgbaImage, imageops};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MODES: [&str; 12] = [
    "Normal",
    "Multiply",
    "Screen",
    "Overlay",
    "Soft light",
    "Hard light",
    "Darken",
    "Lighten",
    "Difference",
    "Add",
    "Color dodge",
    "Color burn",
];
pub const MAX_STACK_PIXELS: u64 = 96_000_000;
pub const MAX_LAYERS: usize = 96;

fn opaque() -> u8 {
    255
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TypeInfo {
    #[serde(default = "crate::fonts::default_name")]
    pub font: String,
    pub text: String,
    pub color: [u8; 3],
    #[serde(default = "opaque")]
    pub alpha: u8,
    pub size: i16,
    pub center: [f32; 2],
}
impl TypeInfo {
    pub fn rgba(&self) -> crate::Rgba8 {
        let [r, g, b] = self.color;
        [r, g, b, self.alpha]
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Properties {
    #[serde(default)]
    pub group: Option<u32>,
    #[serde(default)]
    pub effects: crate::effects::Effects,
    #[serde(default)]
    pub lettering: Option<TypeInfo>,
    pub name: String,
    pub opacity: i16,
    pub mode: usize,
    pub visible: bool,
    pub locked: bool,
    pub offset: [i32; 2],
}

#[derive(Clone)]
pub struct Layer {
    pub data: Arc<RgbaImage>,
    pub mask: Option<Arc<GrayImage>>,
    pub props: Properties,
}
impl Layer {
    pub fn new(name: impl Into<String>, data: Arc<RgbaImage>) -> Self {
        Self {
            data,
            mask: None,
            props: Properties {
                name: name.into(),
                opacity: 100,
                mode: 0,
                visible: true,
                locked: false,
                offset: [0; 2],
                lettering: None,
                group: None,
                effects: Default::default(),
            },
        }
    }
    pub fn blank(name: impl Into<String>, (w, h): (u32, u32)) -> Self {
        Self::new(name, Arc::new(RgbaImage::new(w, h)))
    }
    pub fn add_mask(&mut self, selection: Option<&GrayImage>) {
        let (w, h) = self.data.dimensions();
        self.align();
        self.mask = Some(Arc::new(
            selection
                .cloned()
                .unwrap_or_else(|| GrayImage::from_pixel(w, h, Luma([255]))),
        ));
    }
    pub fn align(&mut self) {
        let [x, y] = self.props.offset.map(i64::from);
        if x == 0 && y == 0 {
            return;
        }
        let (w, h) = self.data.dimensions();
        let mut buf = RgbaImage::new(w, h);
        imageops::overlay(&mut buf, &*self.data, x, y);
        self.data = Arc::new(buf);
        if let Some(mask) = &self.mask {
            let mut out = GrayImage::new(w, h);
            imageops::replace(&mut out, &**mask, x, y);
            self.mask = Some(Arc::new(out));
        }
        if let Some(info) = &mut self.props.lettering {
            info.center[0] += x as f32 / w as f32;
            info.center[1] += y as f32 / h as f32;
        }
        self.props.offset = [0; 2];
    }
}

#[derive(Clone)]
pub struct Stack {
    pub layers: Vec<Layer>,
    pub active: usize,
    pub extra: Vec<usize>,
    pub guides: Vec<crate::arrange::Guide>,
}
impl Stack {
    pub fn single(data: Arc<RgbaImage>) -> Self {
        Self {
            layers: vec![Layer::new("Background", data)],
            active: 0,
            extra: vec![],
            guides: vec![],
        }
    }
    pub fn selected(&self) -> &Layer {
        &self.layers[self.active]
    }
    pub fn selected_mut(&mut self) -> &mut Layer {
        &mut self.layers[self.active]
    }
    pub fn dims(&self) -> (u32, u32) {
        self.layers[0].data.dimensions()
    }
    pub fn fits(count: usize, (w, h): (u32, u32)) -> bool {
        count > 0
            && count <= MAX_LAYERS
            && crate::document::valid_size(w, h)
            && count as u64 * w as u64 * h as u64 <= MAX_STACK_PIXELS
    }
    pub fn insert(&mut self, layer: Layer) {
        self.extra.clear();
        self.active += 1;
        self.layers.insert(self.active, layer);
    }
    pub fn composite(&self) -> Arc<RgbaImage> {
        let (w, h) = self.dims();
        let mut visible = self
            .layers
            .iter()
            .filter(|l| l.props.visible && l.props.opacity > 0);
        let Some(first) = visible.next() else {
            return Arc::new(RgbaImage::new(w, h));
        };
        let first = first.rendered();
        let mut output =
            if first.props.opacity == 100 && first.mask.is_none() && first.props.offset == [0; 2] {
                first.data.clone()
            } else {
                let mut base = RgbaImage::new(w, h);
                blend(&mut base, &first);
                Arc::new(base)
            };
        for layer in visible {
            blend(Arc::make_mut(&mut output), &layer.rendered());
        }
        output
    }
    pub fn merge_down(&mut self) {
        if self.active == 0 {
            return;
        }
        let i = self.active;
        let pair = Self {
            layers: self.layers[i - 1..=i].to_vec(),
            active: 0,
            extra: vec![],
            guides: vec![],
        };
        let name = self.layers[i - 1].props.name.clone();
        self.layers.remove(i);
        self.extra.clear();
        self.active -= 1;
        self.layers[i - 1] = Layer::new(name, pair.composite());
    }
    pub fn transform(&mut self, op: Transform, all: bool) {
        if all {
            self.transform_guides(op);
        }
        for (i, layer) in self.layers.iter_mut().enumerate() {
            if !all && i != self.active && !self.extra.contains(&i) {
                continue;
            }
            layer.align();
            layer.props.lettering = None;
            layer.data = Arc::new(op.apply(&layer.data));
            if let Some(mask) = &layer.mask {
                let (w, h) = mask.dimensions();
                let rgba = RgbaImage::from_fn(w, h, |x, y| Rgba([255, 255, 255, mask[(x, y)][0]]));
                let mapped = op.apply(&rgba);
                layer.mask = Some(Arc::new(GrayImage::from_fn(
                    mapped.width(),
                    mapped.height(),
                    |x, y| Luma([mapped[(x, y)][3]]),
                )));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Transform {
    Crop(u32, u32, u32, u32),
    Resize(u32, u32),
    Left,
    Right,
    Mirror,
    Flip,
    Affine {
        scale: f32,
        degrees: f32,
        center: [f32; 2],
        shift: [i32; 2],
    },
}
impl Transform {
    fn apply(self, src: &RgbaImage) -> RgbaImage {
        match self {
            Self::Crop(x, y, w, h) => imageops::crop_imm(src, x, y, w, h).to_image(),
            Self::Resize(w, h) => engine::resize(src, w, h),
            Self::Left => imageops::rotate270(src),
            Self::Right => imageops::rotate90(src),
            Self::Mirror => imageops::flip_horizontal(src),
            Self::Flip => imageops::flip_vertical(src),
            Self::Affine {
                scale,
                degrees,
                center,
                shift,
            } => {
                let (w, h) = src.dimensions();
                let [cx, cy] = center.map(|v| v - 0.5);
                let (s, c) = degrees.to_radians().sin_cos();
                let mut result = RgbaImage::new(w, h);
                result
                    .par_chunks_mut(4 * w as usize)
                    .enumerate()
                    .for_each(|(y, line)| {
                        let dy = (y as f32 - cy - shift[1] as f32) / scale;
                        for (x, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                            let dx = (x as f32 - cx - shift[0] as f32) / scale;
                            *p = sample(src, cx + c * dx + s * dy, cy - s * dx + c * dy).0;
                        }
                    });
                result
            }
        }
    }
}
fn sample(src: &RgbaImage, x: f32, y: f32) -> Rgba<u8> {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (a, b) = (x - ix as f32, y - iy as f32);
    let mut sum = [0.; 4];
    for (dx, dy, weight) in [
        (0, 0, (1. - a) * (1. - b)),
        (1, 0, a * (1. - b)),
        (0, 1, (1. - a) * b),
        (1, 1, a * b),
    ] {
        if let Some(p) = src.get_pixel_checked((ix + dx) as u32, (iy + dy) as u32) {
            let alpha = p[3] as f32 * weight;
            for i in 0..3 {
                sum[i] += p[i] as f32 * alpha;
            }
            sum[3] += alpha;
        }
    }
    let a = sum[3].max(1e-8);
    Rgba([
        (sum[0] / a).round() as u8,
        (sum[1] / a).round() as u8,
        (sum[2] / a).round() as u8,
        sum[3].round() as u8,
    ])
}

fn mode(d: f32, s: f32, m: usize) -> f32 {
    match m {
        1 => d * s,
        2 => d + s - d * s,
        3 => {
            if d < 0.5 {
                2. * d * s
            } else {
                1. - 2. * (1. - d) * (1. - s)
            }
        }
        4 => {
            if s <= 0.5 {
                d - (1. - 2. * s) * d * (1. - d)
            } else {
                let v = if d <= 0.25 {
                    ((16. * d - 12.) * d + 4.) * d
                } else {
                    d.sqrt()
                };
                d + (2. * s - 1.) * (v - d)
            }
        }
        5 => {
            if s < 0.5 {
                2. * d * s
            } else {
                1. - 2. * (1. - d) * (1. - s)
            }
        }
        6 => d.min(s),
        7 => d.max(s),
        8 => (d - s).abs(),
        9 => (d + s).min(1.),
        10 => (d / (1. - s).max(1e-6)).min(1.),
        11 => 1. - ((1. - d) / s.max(1e-6)).min(1.),
        _ => s,
    }
}
fn blend(dst: &mut RgbaImage, layer: &Layer) {
    let (w, h) = dst.dimensions();
    let [dx, dy] = layer.props.offset;
    let opacity = layer.props.opacity as f32 / 100.;
    let m = layer.props.mode;
    let stride = w as usize * 4;
    dst.par_chunks_mut(stride).enumerate().for_each(|(y, row)| {
        let sy = y as i32 - dy;
        if sy < 0 || sy >= h as i32 {
            return;
        }
        for (x, d) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let sx = x as i32 - dx;
            if sx < 0 || sx >= w as i32 {
                continue;
            }
            let pt = (sx as u32, sy as u32);
            let src = layer.data[pt];
            if src[3] == 0 {
                continue;
            }
            let mask = layer
                .mask
                .as_ref()
                .map_or(1., |mask| mask[pt][0] as f32 / 255.);
            let a = opacity * mask * src[3] as f32 / 255.;
            if a == 0. {
                continue;
            }
            if a == 1. && m == 0 {
                *d = src.0;
                continue;
            }
            let b = d[3] as f32 / 255.;
            let total = a + b * (1. - a);
            for i in 0..3 {
                let s = src[i] as f32 / 255.;
                let dest = d[i] as f32 / 255.;
                let mixed = s * (1. - b) + b * mode(dest, s, m);
                d[i] = ((a * mixed + b * (1. - a) * dest) / total * 255.).round() as u8;
            }
            d[3] = (total * 255.).round() as u8;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mask_and_blend() {
        let mut stack = Stack::single(Arc::new(RgbaImage::from_pixel(
            4,
            3,
            Rgba([100, 100, 100, 255]),
        )));
        stack.insert(Layer::new(
            "Tint",
            Arc::new(RgbaImage::from_pixel(4, 3, Rgba([255, 0, 0, 255]))),
        ));
        stack.selected_mut().props.mode = 1;
        stack.selected_mut().props.opacity = 50;
        stack.selected_mut().add_mask(None);
        Arc::make_mut(stack.selected_mut().mask.as_mut().unwrap())[(0, 0)] = Luma([0]);
        let image = stack.composite();
        assert_eq!(image[(1, 1)], Rgba([100, 50, 50, 255]));
        assert_eq!(image[(0, 0)], Rgba([100, 100, 100, 255]));
        stack.transform(Transform::Right, true);
        assert_eq!(stack.dims(), (3, 4));
        assert_eq!(stack.composite()[(2, 0)], image[(0, 0)]);
        stack.merge_down();
        assert_eq!(stack.layers.len(), 1);
        assert_eq!(stack.composite()[(2, 1)], Rgba([100, 50, 50, 255]));
    }
}
