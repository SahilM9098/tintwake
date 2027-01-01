//! Projects store face names. Only Fontconfig and our bundled assets supply
//! file data, so opening a project never follows a path from its metadata.
use ab_glyph::{Font, FontArc, FontVec};
use eframe::egui::FontData;
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

pub const DEFAULT: &str = "Lato Bold";
pub const REGULAR: &str = "Lato Regular";
pub fn default_name() -> String {
    DEFAULT.to_owned()
}

#[derive(Clone)]
enum Source {
    Bundled(&'static [u8]),
    Local(PathBuf, u32),
}
fn catalog() -> &'static BTreeMap<String, Source> {
    static FONTS: OnceLock<BTreeMap<String, Source>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut result = BTreeMap::from([
            (default_name(), Source::Bundled(crate::engine::BOLD)),
            (
                REGULAR.into(),
                Source::Bundled(include_bytes!("../assets/Lato-Regular.ttf")),
            ),
        ]);
        if let Ok(out) = std::process::Command::new("fc-list")
            .arg("--format=%{family[0]}\t%{style[0]}\t%{index}\t%{file}\n")
            .output()
        {
            for row in String::from_utf8_lossy(&out.stdout).lines() {
                let mut fields = row.splitn(4, '\t');
                let (Some(family), Some(style), Some(id), Some(file)) =
                    (fields.next(), fields.next(), fields.next(), fields.next())
                else {
                    continue;
                };
                let Ok(index) = id.parse::<u16>() else {
                    continue;
                };
                let path = PathBuf::from(file);
                let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
                if !matches!(ext.to_str(), Some("ttf" | "otf" | "ttc" | "otc")) || family.is_empty()
                {
                    continue;
                }
                let name = format!("{family} {style}").trim().to_owned();
                if name.len() <= 256 {
                    result
                        .entry(name)
                        .or_insert(Source::Local(path, index.into()));
                }
            }
        }
        result
    })
}

pub fn names() -> impl Iterator<Item = &'static String> {
    catalog().keys()
}

fn data(name: &str) -> Option<FontData> {
    match catalog().get(name)? {
        Source::Bundled(bytes) => Some(FontData::from_static(bytes)),
        Source::Local(file, index) => {
            if std::fs::metadata(file).ok()?.len() > 32 * 1024 * 1024 {
                return None;
            }
            let mut data = FontData::from_owned(std::fs::read(file).ok()?);
            data.index = *index;
            Some(data)
        }
    }
}

type Cache = VecDeque<(String, Option<FontArc>)>;
pub fn lookup(name: &str) -> Option<FontArc> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    if let Some((_, font)) = cache.iter().find(|(n, _)| n == name) {
        return font.clone();
    }
    let font = data(name).and_then(|data| {
        let face = FontVec::try_from_vec_and_index(data.font.into_owned(), data.index).ok()?;
        (face.height_unscaled() > 0. && face.units_per_em().is_some()).then(|| FontArc::new(face))
    });
    cache.push_front((name.to_owned(), font.clone()));
    cache.truncate(8);
    font
}
pub fn face(name: &str) -> FontArc {
    lookup(name)
        .unwrap_or_else(|| FontArc::try_from_slice(crate::engine::BOLD).expect("bundled typeface"))
}
pub fn editor_data(name: &str) -> FontData {
    lookup(name)
        .and_then(|_| data(name))
        .unwrap_or_else(|| FontData::from_static(crate::engine::BOLD))
}
