//! Versioned, length-delimited metadata and PNG planes. No external file references.
use crate::{
    document::{Document, Revision},
    engine::Grade,
    layers::{Layer, MODES, Properties, Stack},
};
use image::{DynamicImage, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read, Write},
    path::Path,
    sync::Arc,
};
type Problem = Box<dyn std::error::Error>;
const MAGIC: &[u8] = b"TINTWAKE\x01";
#[derive(Serialize, Deserialize)]
struct Header {
    width: u32,
    height: u32,
    active: usize,
    #[serde(default)]
    guides: Vec<crate::arrange::Guide>,
    grade: Grade,
    layers: Vec<(Properties, bool)>,
}

fn block(w: &mut impl Write, data: &[u8]) -> Result<(), Problem> {
    w.write_all(&u32::try_from(data.len())?.to_le_bytes())?;
    w.write_all(data)?;
    Ok(())
}
fn read(r: &mut impl Read, limit: usize) -> Result<Vec<u8>, Problem> {
    let mut len = [0; 4];
    r.read_exact(&mut len)?;
    let size = u32::from_le_bytes(len) as usize;
    if size > limit {
        return Err("Project block exceeds its size limit.".into());
    }
    let mut data = vec![0; size];
    r.read_exact(&mut data)?;
    Ok(data)
}
pub fn save(rev: &Revision, path: &Path) -> Result<(), Problem> {
    let stack = &rev.stack;
    let (width, height) = stack.dims();
    let header = Header {
        width,
        height,
        grade: rev.grade,
        active: stack.active,
        guides: stack.guides.clone(),
        layers: stack
            .layers
            .iter()
            .map(|l| (l.props.clone(), l.mask.is_some()))
            .collect(),
    };
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    file.write_all(MAGIC)?;
    block(&mut file, &serde_json::to_vec(&header)?)?;
    let mut png = Cursor::new(Vec::new());
    for layer in &stack.layers {
        png.set_position(0);
        png.get_mut().clear();
        layer.data.write_to(&mut png, ImageFormat::Png)?;
        block(&mut file, png.get_ref())?;
        if let Some(mask) = &layer.mask {
            png.set_position(0);
            png.get_mut().clear();
            mask.write_to(&mut png, ImageFormat::Png)?;
            block(&mut file, png.get_ref())?;
        }
    }
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
pub fn open(path: &Path) -> Result<Document, Problem> {
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("twake"))
    {
        return Ok(Document::new(
            crate::document::load(path)?,
            Some(path.into()),
        ));
    }
    let mut file = std::fs::File::open(path)?;
    let mut magic = [0; 9];
    file.read_exact(&mut magic)?;
    if magic != MAGIC {
        return Err("Unknown project format or version.".into());
    }
    let meta: Header = serde_json::from_slice(&read(&mut file, 1_048_576)?)?;
    let size = (meta.width, meta.height);
    if !Stack::fits(meta.layers.len(), size)
        || meta.active >= meta.layers.len()
        || meta.guides.len() > 256
        || meta.guides.iter().any(|g| {
            g.axis > 1 || g.position < 0 || g.position as u32 > [meta.width, meta.height][g.axis]
        })
        || meta.grade.values.iter().any(|v| !(-100..=100).contains(v))
        || meta.grade.curve.iter().any(|v| !(-64..=64).contains(v))
    {
        return Err("Invalid project dimensions, layers or settings.".into());
    }
    let mut plane = || -> Result<DynamicImage, Problem> {
        let data = read(
            &mut file,
            meta.width as usize * meta.height as usize * 6 + 1_048_576,
        )?;
        let reader = ImageReader::with_format(Cursor::new(&data), ImageFormat::Png);
        if reader.into_dimensions()? != size {
            return Err("Layer size does not match the canvas.".into());
        }
        Ok(image::load_from_memory_with_format(
            &data,
            ImageFormat::Png,
        )?)
    };
    let mut layers = Vec::new();
    for (props, masked) in meta.layers {
        if props.lettering.as_ref().is_some_and(|info| {
            info.text.chars().count() > 80
                || info.font.len() > 256
                || !(6..=256).contains(&info.size)
                || info
                    .center
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 100000.)
        }) || !props.effects.valid()
            || props
                .group
                .is_some_and(|id| id == 0 || id > crate::layers::MAX_LAYERS as u32 + 1)
            || props.mode >= MODES.len()
            || !(0..=100).contains(&props.opacity)
            || props.offset.iter().any(|v| v.unsigned_abs() > 65536)
            || props.name.len() > 4096
        {
            return Err("Invalid layer properties.".into());
        }
        let data = Arc::new(plane()?.into_rgba8());
        let mask = if masked {
            Some(Arc::new(plane()?.into_luma8()))
        } else {
            None
        };
        let mut layer = Layer { data, mask, props };
        crate::studio::restore_sample_type(&mut layer);
        layers.push(layer);
    }
    let mut doc = Document::from_stack(
        Stack {
            layers,
            active: meta.active,
            extra: vec![],
            guides: meta.guides,
        },
        meta.grade,
        None,
    );
    doc.project = Some(path.into());
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editable_roundtrip_and_bad_input() {
        let temp = tempfile::tempdir().unwrap();
        let p = temp.path().join("untitled.twake");
        let mut stack = Stack::single(Arc::new(image::RgbaImage::new(128, 65)));
        stack.insert(Layer::blank("Ink", (128, 65)));
        stack.selected_mut().add_mask(None);
        stack.selected_mut().props.opacity = 73;
        stack.selected_mut().props.mode = 2;
        stack.selected_mut().props.lettering = Some(crate::layers::TypeInfo {
            text: "Hello".into(),
            font: crate::fonts::REGULAR.into(),
            size: 30,
            center: [0.4, 0.7],
            color: [10, 20, 30],
            alpha: 114,
        });
        stack.guides.push(crate::arrange::Guide {
            axis: 0,
            position: 16,
        });
        for l in &mut stack.layers {
            l.props.group = Some(3);
        }
        let grade = Grade {
            curve: [12, 1, -16],
            values: [4; 8],
        };
        let doc = Document::from_stack(stack, grade, None);
        save(doc.current(), &p).unwrap();
        let recovered = open(&p).unwrap();
        assert_eq!(recovered.current().grade, grade);
        assert_eq!(recovered.stack().guides, doc.stack().guides);
        assert!(
            recovered
                .stack()
                .layers
                .iter()
                .all(|l| l.props.group == Some(3))
        );
        assert_eq!(recovered.stack().selected().props.opacity, 73);
        assert_eq!(recovered.stack().selected().props.mode, 2);
        assert_eq!(
            recovered.stack().selected().mask,
            doc.stack().selected().mask
        );
        assert_eq!(recovered.stack().active, 1);
        let info = recovered
            .stack()
            .selected()
            .props
            .lettering
            .as_ref()
            .unwrap();
        assert_eq!(info.text, "Hello");
        assert_eq!(info.rgba(), [10, 20, 30, 114]);
        let mut legacy = serde_json::to_value(info).unwrap();
        legacy.as_object_mut().unwrap().remove("alpha");
        let legacy: crate::layers::TypeInfo = serde_json::from_value(legacy).unwrap();
        assert_eq!(legacy.rgba(), [10, 20, 30, 255]);
        assert_eq!(info.font, crate::fonts::REGULAR);
        assert_eq!(info.center, [0.4, 0.7]);
        std::fs::write(&p, b"TINTWAKE\x01\xff\xff\xff\xff").unwrap();
        assert!(open(&p).is_err());
    }
}
