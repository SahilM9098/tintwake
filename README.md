# Tintwake

A desktop image editor for Linux, written in Rust. Combine images, paint on transparent layers, and retouch photos. The editor runs locally and keeps project files on your computer.

![Tintwake editing a four-layer landscape poster](docs/editor.png)

## Try it

Launch Tintwake to explore a four-layer sample. Click the title or the smaller **Series label** with the Move tool. Click its dotted border to edit the words, drag the border to reposition the line, or pull a handle to resize it. Click the eye beside **Foreground shade** to compare the lighting. Press **Ctrl+N** to start a white or transparent canvas. Open an image with **Ctrl+O** or drop it onto the window.

- **Compose** with 12 blend modes, layer masks, opacity, position, scale, rotation, flips, editable text, and layer reordering. The picture icon beside Layers imports an image into the current project. The plus button creates a transparent layer.
- **Type** directly on the image with **T**. Click existing text to edit it. Search **Typeface** for a family or style. Drag the dotted border to move the line or one of its eight handles to resize. Press Enter to apply or Esc to cancel. Text already flattened into an image is part of its pixels.
- **Select** with a rectangular or elliptical marquee, freehand lasso, or magic wand. Use Shift to add, Alt to subtract or both to intersect. The wand starts with connected colors at tolerance 8. Lower the tolerance to isolate similar shades or disable contiguous mode to match across the image. Adjust tolerance and feathering after the click to refine it. Undo and Redo include selections. Convert the selection into a mask with the half-circle button. In mask mode the brush hides pixels and the eraser reveals them.
- **Paint** with adjustable size, hardness and opacity. Use the eyedropper, flood fill, two-color gradient and shape tools. Size follows pressure when the input backend supplies it.
- **Choose colors** from the [color wheel](docs/color-wheel.png). Click the front square for the foreground or the exposed rear square for the background. Use the wheel for hue and saturation and the vertical strip for brightness. Drag the title to move the picker. Apply adds the current color to recents. Esc restores the original. The arrows swap the two colors, including their alpha values.
- **Set transparency** with the Alpha slider or the **A** field beside R, G and B. A value of 0 is transparent, 128 is about 50% opaque and 255 is fully opaque. Enter hex as `#RGB`, `#RGBA`, `#RRGGBB` or `#RRGGBBAA`. For example, `#00E4AE80` is translucent mint. A hex color without alpha is opaque. Double-click the Alpha slider to reset it to 100%.
- **Paint with alpha** using the brush, fill, shapes or editable text. Color alpha multiplies tool opacity, so 50% alpha at 50% brush opacity gives about 25% coverage. Transparent paint leaves existing pixels intact. Use the eraser to remove them. For a fade, set the background square to A = 0 and drag the Gradient tool from the solid end toward the transparent end.
- **Retouch** with the clone stamp or healing brush. Click to sample, paint over the target, and Alt-click to pick a new source. Try this on a blank top layer. The tools sample the composite before global adjustments. The healing brush offsets sampled color using the local source and target tones.
- **Adjust** exposure, contrast, highlights, shadows, saturation, warmth, tint, vignette, and a three-point tone curve. Inspect the RGB histogram and hold Space to compare with the initial image. Double-click a slider to reset it. Keep holding the mouse button to adjust the same slider as you move across other panels. Tone, layer opacity, effects and transform sliders use a reduced preview during drags. Releasing the mouse restores full-resolution processing. Each tone, opacity or effect drag adds at most one Undo step.

## Moving and organizing layers

Press **V** for the Move tool. Turn off **Auto-Select Layer** to keep your current layer active when you drag across other content. **Ctrl+Click** on the canvas picks a single layer, including a member of a group. With Auto-Select enabled, Tintwake checks unlocked, visible layers from the top down. Transparent pixels and fully masked areas let you reach underlying layers. Editable words can also be grabbed between their letters. The Type tool still selects text for editing.

- **Select several layers** with Ctrl+Click in the Layers panel. Shift+Click selects a range. The bright bar marks the primary layer used for painting, blending and other individual edits.
- **Group** the selection with Ctrl+G. Click a group badge such as **G1** or pick a grouped layer on the canvas to move its members together. Click a layer name to select it individually. Ctrl+Shift+G ungroups. Groups link layers for arranging and preserve stacking order. They are single-level and have no separate blending controls.
- **Align** a single layer to the canvas or multiple layers to their shared bounds. The six alignment buttons use the visible content of each layer. Move with the arrow keys in 1 px steps or hold Shift for 10 px.
- **Snap** to edges, centers and guides using the magnet button. Pink lines show the match. Shift constrains a drag to one axis. Alt temporarily bypasses snapping.
- **Place guides** with Ctrl+R and drag from either ruler. With Move active, drag a guide to reposition it, drag it off the image to remove it, or double-click it. Hiding rulers also disables guide snapping. The Auto-Select, snap and ruler settings are saved under the user's configuration directory in `tintwake/move.json`.
- **Free Transform** opens with Ctrl+T. Drag inside to move, drag one of eight handles to scale proportionally around the content center, or drag the round handle to rotate. Hold Shift to rotate in 15° steps. Enter applies the preview in one history step. Esc discards it. Scaling and rotation rasterize editable text. Use the normal text handles when you want to keep editing letters.
- **Layer effects** are available under Move → Effects for one selected layer. Shadow, Stroke and Glow can be enabled together, adjusted individually and reset. They follow the masked pixels and stay editable in projects.

## Projects and exports

**Ctrl+S** saves an editable `.twake` project. **Ctrl+Shift+S** saves another copy. A project contains the layer pixels, masks, visibility, lock state, blend settings, text properties, layer effects, groups, guides and global adjustments. Undo history and the active selection last for the current session. The format uses a versioned header, JSON metadata, and lossless PNG planes.

**Ctrl+E** exports a flattened PNG, lossless WebP or JPEG. PNG and WebP preserve transparency where the visible layers leave the canvas transparent. JPEG quality is adjustable and transparent areas render white. Exporting leaves the editable project unsaved. Apply any pending text, crop, or transform before saving or exporting.

The editor works in 8-bit RGBA. It reads PNG, JPEG, WebP, BMP, GIF and TIFF, with the first frame or page used for multi-image files. It applies image orientation on import. Exports omit original metadata. Text layers support one line of up to 80 characters. The font picker offers bundled Lato Regular and Bold plus supported installed faces from Fontconfig. Projects store rendered pixels and font names. If a font is unavailable, editing uses Lato Bold as a fallback. Painting directly onto type or applying a pixel transform rasterizes it. Moving a layer preserves its offset. Pixel operations can clip off-canvas content.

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
| Select all, invert selection, deselect, clear selected pixels | Ctrl+A, Ctrl+I, Ctrl+D or Esc, Delete |
| Move, crop, resize | V, C, R |
| Pick a single layer on the canvas | Ctrl+Click |
| Toggle a layer or select a range in Layers | Ctrl+Click, Shift+Click |
| Group, ungroup | Ctrl+G, Ctrl+Shift+G |
| Free Transform, apply, cancel | Ctrl+T, Enter, Esc |
| Toggle rulers and guides | Ctrl+R |
| Nudge 1 or 10 pixels | Arrow keys, Shift+Arrow keys |
| Paint, erase, sample color | B, E, I |
| Swap colors, reset to black and white | X, D |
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
sudo apt install fontconfig build-essential pkg-config libgl1-mesa-dev libxkbcommon-dev libwayland-dev desktop-file-utils xdg-user-dirs shared-mime-info libglib2.0-bin
cargo run --release --locked
```

Run `./install.sh` to install the release binary in `~/.local/bin`, register the application and project type, and create a shortcut in the configured desktop directory. No administrator access is needed for this script. You can also pass one image or project path to the executable.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

The [practice image and prompt](docs/sample.md) are included in this repository. Lato is bundled under the [SIL Open Font License](assets/Lato-LICENSE.txt). Interface icons use egui-phosphor.
