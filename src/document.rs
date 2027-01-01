use crate::layers::Stack;
use crate::{engine::Grade, selection::Seed};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use std::{
    io::BufWriter,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const MAX_PIXELS: u64 = 48_000_000;
pub const MAX_EDGE: u32 = 16384;
const MEMORY: usize = 384 * 1024 * 1024;
type Problem = Box<dyn std::error::Error>;

pub fn valid_size(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w <= MAX_EDGE && h <= MAX_EDGE && u64::from(w) * u64::from(h) <= MAX_PIXELS
}

pub fn load(path: &Path) -> Result<RgbaImage, Problem> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let (w, h) = decoder.dimensions();
    if !valid_size(w, h) {
        return Err("This image exceeds 48 megapixels or 16,384 pixels on one side.".into());
    }
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img.into_rgba8())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Webp,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }
    pub fn accepts(self, path: &Path) -> bool {
        path.extension().and_then(|x| x.to_str()).is_some_and(|s| {
            s.eq_ignore_ascii_case(self.ext())
                || self == Self::Jpeg && s.eq_ignore_ascii_case("jpeg")
        })
    }
}

/// Encode next to the destination, then rename only after a successful write.
pub fn save(img: RgbaImage, path: &Path, format: Format, quality: u8) -> Result<(), Problem> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    {
        let mut writer = BufWriter::new(tmp.as_file_mut());
        match format {
            Format::Png => img.write_to(&mut writer, ImageFormat::Png)?,
            Format::Webp => img.write_to(&mut writer, ImageFormat::WebP)?,
            Format::Jpeg => {
                let mut rgb = image::RgbImage::new(img.width(), img.height());
                for (dest, src) in rgb.pixels_mut().zip(img.pixels()) {
                    let a = src[3] as u32;
                    for i in 0..3 {
                        dest[i] = ((src[i] as u32 * a + 127) / 255 + 255 - a) as u8;
                    }
                }
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, quality)
                    .encode_image(&rgb)?;
            }
        }
        writer.flush()?;
    }
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[derive(Clone)]
pub struct Revision {
    pub stack: Stack,
    pub pixels: Arc<RgbaImage>,
    pub grade: Grade,
    pub label: &'static str,
    pub id: u64,
    // A selection changes history but does not change the saved project.
    content_id: u64,
    pub selection: Option<Arc<GrayImage>>,
    pub wand: Option<Seed>,
}

pub struct Document {
    pub path: Option<PathBuf>,
    pub base: Revision,
    pub project: Option<PathBuf>,
    pub original: Arc<RgbaImage>,
    pub history: Vec<Revision>,
    pub cursor: usize,
    saved: u64,
    sequence: u64,
}

impl Document {
    pub fn new(img: RgbaImage, path: Option<PathBuf>) -> Self {
        Self::from_stack(Stack::single(Arc::new(img)), Grade::default(), path)
    }
    pub fn from_stack(stack: Stack, grade: Grade, path: Option<PathBuf>) -> Self {
        let pixels = stack.composite();
        let original = if grade == Grade::default() {
            pixels.clone()
        } else {
            Arc::new(grade.render(&pixels))
        };
        let revision = Revision {
            stack,
            pixels,
            grade,
            label: "Opened image",
            id: 0,
            content_id: 0,
            wand: None,
            selection: None,
        };
        Self {
            original,
            base: revision.clone(),
            project: None,
            history: vec![revision],
            path,
            cursor: 0,
            saved: 0,
            sequence: 0,
        }
    }
    pub fn name(&self) -> String {
        self.project
            .as_ref()
            .or(self.path.as_ref())
            .map(PathBuf::as_path)
            .and_then(Path::file_name)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_owned())
    }
    pub fn current(&self) -> &Revision {
        &self.history[self.cursor]
    }
    pub fn dirty(&self) -> bool {
        self.current().content_id != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.current().content_id;
    }
    pub fn stack(&self) -> &Stack {
        &self.current().stack
    }
    pub fn select(&mut self, i: usize) {
        self.history[self.cursor].stack.select_one(i);
    }
    pub fn commit(&mut self, stack: Stack, label: &'static str, merge: bool) {
        let pixels = stack.composite();
        self.push(
            Revision {
                selection: self
                    .current()
                    .selection
                    .clone()
                    .filter(|m| m.dimensions() == pixels.dimensions()),
                content_id: 0,
                wand: None,
                stack,
                pixels,
                grade: self.current().grade,
                label,
                id: 0,
            },
            merge,
        );
    }
    pub fn adjust(&mut self, grade: Grade, label: &'static str, merge: bool) {
        if self.current().grade != grade {
            self.push(
                Revision {
                    grade,
                    label,
                    ..self.current().clone()
                },
                merge,
            );
        }
    }
    pub fn reset(&mut self) {
        self.push(
            Revision {
                label: "Revert to original",
                ..self.base.clone()
            },
            false,
        );
    }
    fn push(&mut self, mut revision: Revision, merge: bool) {
        revision.wand = None;
        revision.content_id = self.sequence + 1;
        self.append(revision, merge);
    }
    pub fn select_pixels(&mut self, mask: Option<GrayImage>, label: &'static str) {
        let selection =
            mask.filter(|m| m.dimensions() == self.stack().dims() && m.iter().any(|&v| v != 0));
        if self.current().selection.as_deref() == selection.as_ref() {
            return;
        }
        self.append(
            Revision {
                selection: selection.map(Arc::new),
                wand: None,
                label,
                ..self.current().clone()
            },
            false,
        );
    }
    // Refining a wand click always uses its original starting mask. This
    // allows narrowing an additive selection and undoing the click in one step.
    pub fn wand_selection(&mut self, seed: Seed, area: GrayImage, refine: bool) {
        if refine && (self.cursor == 0 || self.current().wand.is_none()) {
            return;
        }
        let before = &self.history[self.cursor - usize::from(refine)];
        let mask = seed.mode.combine(before.selection.as_deref(), area);
        let selection = mask.iter().any(|&a| a != 0).then(|| Arc::new(mask));
        if refine {
            self.history.truncate(self.cursor + 1);
            self.history[self.cursor].selection = selection;
        } else if self.current().selection != selection {
            self.append(
                Revision {
                    selection,
                    wand: Some(seed),
                    label: "Magic wand",
                    ..self.current().clone()
                },
                false,
            );
        }
    }
    // Called only immediately after committing an operation that consumes the
    // mask. Undo still has the mask from before the crop, paste or layer mask.
    pub fn consume_selection(&mut self) {
        self.history[self.cursor].selection = None;
    }
    fn append(&mut self, mut revision: Revision, merge: bool) {
        let label = revision.label;
        self.history.truncate(self.cursor + 1);
        if merge && self.cursor > 0 && self.current().label == label && self.dirty() {
            self.history.pop();
        }
        self.sequence += 1;
        revision.id = self.sequence;
        self.history.push(revision);
        // Slider changes share the source allocation. Only count distinct frames.
        let mut total = 0;
        let mut seen = std::collections::HashSet::new();
        let mut start = 0;
        for (n, r) in self.history.iter().rev().enumerate() {
            if let Some(mask) = &r.selection
                && seen.insert(Arc::as_ptr(mask) as usize)
            {
                total += mask.len();
            }
            for l in &r.stack.layers {
                if seen.insert(Arc::as_ptr(&l.data) as usize) {
                    total += l.data.len();
                }
                if let Some(m) = &l.mask
                    && seen.insert(Arc::as_ptr(m) as usize)
                {
                    total += m.len();
                }
            }
            if seen.insert(Arc::as_ptr(&r.pixels) as usize) {
                total += r.pixels.len();
            }
            if (n >= 2 && total > MEMORY) || n >= 80 {
                start = self.history.len() - n;
                break;
            }
        }
        self.history.drain(..start);
        self.cursor = self.history.len() - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{caption, resize};
    use image::Rgba;

    #[test]
    fn roundtrip_and_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        for fmt in [Format::Png, Format::Webp, Format::Jpeg] {
            let path = tmp.path().join("example").with_extension(fmt.ext());
            for a in [255, 127] {
                let img = RgbaImage::from_pixel(21, 17, Rgba([60, 100, 200, a]));
                save(img.clone(), &path, fmt, 95).unwrap();
                let result = load(&path).unwrap();
                if fmt != Format::Jpeg {
                    assert_eq!(result, img);
                } else {
                    assert_eq!(result.dimensions(), (21, 17));
                    assert!(result[(1, 1)][0].abs_diff(if a == 255 { 60 } else { 158 }) < 4);
                }
            }
        }
    }

    #[test]
    fn branch_keeps_saved_revision_distinct() {
        let mut doc = Document::new(RgbaImage::new(4, 3), None);
        for i in 1..=14 {
            doc.adjust(
                Grade {
                    values: [i; 8],
                    curve: [0; 3],
                },
                "Contrast",
                i > 1,
            );
        }
        assert_eq!(doc.history.len(), 2);
        doc.mark_saved();
        assert!(!doc.dirty());
        doc.commit(Stack::single(Arc::new(RgbaImage::new(2, 3))), "Crop", false);
        doc.cursor -= 1;
        assert!(!doc.dirty());
        doc.cursor -= 1;
        doc.commit(
            Stack::single(Arc::new(RgbaImage::new(1, 1))),
            "Resize",
            false,
        );
        assert!(doc.dirty());
        assert_eq!(doc.history.len(), 2);
        doc.reset();
        assert_eq!(doc.current().pixels.dimensions(), (4, 3));
    }

    #[test]
    fn wand_refinement_undo_and_save_state() {
        use crate::selection::Mode;
        let mut doc = Document::new(RgbaImage::new(3, 1), None);
        let mask = |a| GrayImage::from_raw(3, 1, a).unwrap();
        let seed = Seed {
            x: 1,
            y: 0,
            mode: Mode::Add,
        };
        doc.select_pixels(Some(mask(vec![255, 0, 0])), "Marquee");
        doc.wand_selection(seed, mask(vec![0, 255, 255]), false);
        doc.wand_selection(seed, mask(vec![0, 255, 0]), true);
        assert_eq!(doc.cursor, 2);
        assert_eq!(
            doc.current().selection.as_deref(),
            Some(&mask(vec![255, 255, 0]))
        );
        doc.cursor -= 1;
        assert_eq!(
            doc.current().selection.as_deref(),
            Some(&mask(vec![255, 0, 0]))
        );
        assert!(!doc.dirty());
        doc.cursor += 1;
        doc.commit(doc.stack().clone(), "Paint", false);
        assert!(doc.dirty());
        doc.mark_saved();
        doc.select_pixels(None, "Deselect");
        assert!(!doc.dirty());
        doc.cursor -= 1;
        assert!(doc.current().selection.is_some());
        doc.cursor -= 1;
        assert!(doc.dirty());
    }

    #[test]
    fn marks_and_transparency() {
        let mut image = RgbaImage::new(128, 32);
        crate::engine::mix(&mut image[(66, 16)], [150, 20, 30], 1.);
        assert_eq!(image[(66, 16)], Rgba([150, 20, 30, 255]));
        assert!(
            caption("Tintwake", 24., [150, 20, 30])
                .unwrap()
                .pixels()
                .any(|p| p[3] == 255)
        );
        assert!(caption(" ", 24., [150, 20, 30]).is_none());
        assert_eq!(resize(&image, 64, 16).dimensions(), (64, 16));
    }

    #[test]
    fn filters_preserve_alpha_and_source() {
        let src = RgbaImage::from_pixel(46, 25, Rgba([184, 68, 109, 145]));
        assert_eq!(Grade::default().render(&src), src);
        for i in 0..8 {
            let mut grade = Grade::default();
            grade.values[i] = 50;
            let out = grade.render(&src);
            assert_ne!(out, src);
            assert_eq!(out[(0, 0)][3], 145);
        }
        assert_eq!(src[(1, 1)], Rgba([184, 68, 109, 145]));
    }
}
