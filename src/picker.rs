//! Native portal requests must not block the Wayland or X11 event loop.
//! The worker has no editor state and cannot save anything on its own.
use super::*;
pub const WAITING: &str = "Waiting for the file chooser…";

#[derive(Clone, Copy)]
pub enum Pick {
    Open,
    Import,
    Project,
    Export(Format),
}

impl Editor {
    pub fn pick(&mut self, ctx: &Context, op: Pick) {
        if self.job.is_some() {
            return;
        }
        let name = self.doc.name();
        let stem = std::path::Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let folder = self
            .doc
            .project
            .as_ref()
            .or(self.doc.path.as_ref())
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from);
        self.stroke.clear();
        self.studio.pressure.clear();
        self.arrange.cancel();
        self.studio.transform = [100, 0];
        self.run(ctx, WAITING, move || {
            let mut dialog = rfd::FileDialog::new();
            if let Some(dir) = folder {
                dialog = dialog.set_directory(dir);
            }
            let path = match op {
                Pick::Open => dialog
                    .set_title("Open image or project")
                    .add_filter(
                        "Images and projects",
                        &[
                            "twake", "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff",
                        ],
                    )
                    .pick_file(),
                Pick::Import => dialog
                    .set_title("Place image as layer")
                    .add_filter(
                        "Images",
                        &["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"],
                    )
                    .pick_file(),
                Pick::Project => dialog
                    .set_title("Save Tintwake project")
                    .add_filter("Tintwake project", &["twake"])
                    .set_file_name(format!("{stem}.twake"))
                    .save_file(),
                Pick::Export(fmt) => dialog
                    .set_title("Export image")
                    .add_filter(fmt.ext().to_uppercase(), &[fmt.ext()])
                    .set_file_name(format!("{stem}-edited.{}", fmt.ext()))
                    .save_file(),
            };
            Ok(Output::Picked(op, path))
        });
    }

    pub fn picked(&mut self, ctx: &Context, op: Pick, path: PathBuf) {
        match op {
            Pick::Open => self.request(ctx, Intent::Open(path)),
            Pick::Import => self.load_layer(ctx, path),
            Pick::Project => self.write_project(ctx, path),
            Pick::Export(fmt) => self.export_to(ctx, fmt, path),
        }
    }
}
