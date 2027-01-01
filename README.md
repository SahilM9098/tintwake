# Tintwake

A desktop image editor for Linux, written in Rust. Combine images, paint on transparent layers, and retouch photos. The editor runs locally and keeps project files on your computer.

![Tintwake editing a four-layer landscape poster](docs/editor.png)

## Try it

Launch Tintwake to explore a four-layer sample. Select the title and choose **Edit text**, or click the eye beside **Foreground shade** to compare the lighting. Press **Ctrl+N** to start a white or transparent canvas. Open an image with **Ctrl+O** or drop it onto the window.

- **Compose** with 12 blend modes, layer masks, opacity, position, scale, rotation, flips, editable text, and layer reordering. The picture icon beside Layers imports an image into the current project. The plus button creates a transparent layer.
- **Select** with a rectangular or elliptical marquee, freehand lasso, or contiguous magic wand. Adjust feathering before drawing a selection. Convert the selection into a mask with the half-circle button. In mask mode the brush hides pixels and the eraser reveals them.
- **Paint** with adjustable size, hardness and opacity. Use the eyedropper, flood fill, two-color gradient and shape tools. Size follows pressure when the input backend supplies it. The two overlapping color swatches swap the foreground and background.
- **Retouch** with the clone stamp or healing brush. Click to sample, paint over the target, and Alt-click to pick a new source. Try this on a blank top layer. The tools sample the composite before global adjustments. The healing brush offsets sampled color using the local source and target tones.
- **Adjust** exposure, contrast, highlights, shadows, saturation, warmth, tint, vignette, and a three-point tone curve. Inspect the RGB histogram and hold Space to compare with the initial image. Double-click a slider to reset it.

## Projects and exports

**Ctrl+S** saves an editable `.twake` project. **Ctrl+Shift+S** saves another copy. A project contains the layer pixels, masks, visibility, lock state, blend settings, text properties, and global adjustments. Undo history and the active selection last for the current session. The format uses a versioned header, JSON metadata, and lossless PNG planes.

**Ctrl+E** exports a flattened PNG, lossless WebP or JPEG. JPEG quality is adjustable and transparent areas render white. Exporting leaves the editable project unsaved. Apply any pending text, crop, or transform before saving or exporting.

The editor works in 8-bit RGBA. It reads PNG, JPEG, WebP, BMP, GIF and TIFF, with the first frame or page used for multi-image files. It applies image orientation on import. Exports omit original metadata. Text uses the bundled Lato Bold typeface. Painting directly onto type or applying a pixel transform rasterizes it. Moving a layer preserves its offset. Pixel operations can clip off-canvas content.

Canvases are limited to 48 megapixels and 16,384 pixels per side, with a maximum of 96 layers and 96 megapixels across the stack. The history keeps up to 80 revisions and trims older entries as memory use grows.

## Keyboard reference

| Action | Shortcut |
| --- | --- |
| New canvas, open file | Ctrl+N, Ctrl+O |
| Save project, save as, export | Ctrl+S, Ctrl+Shift+S, Ctrl+E |
| Undo, redo, history | Ctrl+Z, Ctrl+Shift+Z, H |
| Copy, cut, paste within Tintwake | Ctrl+C, Ctrl+X, Ctrl+V |
| Duplicate layer | Ctrl+J |
| Marquee, lasso, magic wand | M, L, W |
| Invert selection, deselect, clear selected pixels | Ctrl+I, Ctrl+D, Delete |
| Move, crop, resize | V, C, R |
| Paint, erase, sample color | B, E, I |
| Decrease or increase brush size | [ or ] |
| Clone, heal | S, J |
| Fill, gradient, shape, text | F, G, U, T |
| Adjust tone and color | A |
| Pan, zoom | P or middle drag, scroll |
| Fit, actual pixels | 0, 1 |
| Apply crop, return to move, shortcuts | Enter, Esc, F1 |

## Build and install

Tested on Ubuntu with stable Rust, a C linker, Cargo, OpenGL, and the desktop file chooser portal. The build uses eframe with Wayland and X11 support. Install a current stable Rust toolchain and the Linux build prerequisites for your distribution. On Ubuntu the following packages provide the build tools and desktop integration utilities.

```sh
sudo apt install build-essential pkg-config libgl1-mesa-dev libxkbcommon-dev libwayland-dev desktop-file-utils xdg-user-dirs shared-mime-info libglib2.0-bin
cargo run --release --locked
```

Run `./install.sh` to install the release binary in `~/.local/bin`, register the application and project type, and create a shortcut in the configured desktop directory. No administrator access is needed for this script. You can also pass one image or project path to the executable.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

The [practice image and prompt](docs/sample.md) are included in this repository. Lato is bundled under the [SIL Open Font License](assets/Lato-LICENSE.txt). Interface icons use egui-phosphor.
