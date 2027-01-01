//! On-canvas text entry. Sizes, the line origin and drag references use image
//! pixels. Only the border and handles have a fixed size in screen points.
use super::*;
use eframe::egui;
use egui::text::{CCursor, CCursorRange};

pub struct Inline {
    origin: Pos2,
    focus: bool,
    cursor: Option<usize>,
    drag: Option<Gesture>,
    quick: bool,
    cached: Option<(String, i16, Rgba8, TextureHandle)>,
}

impl Inline {
    fn new(origin: Pos2, cursor: Option<usize>) -> Self {
        Self {
            origin,
            focus: true,
            cursor,
            drag: None,
            quick: false,
            cached: None,
        }
    }
}

#[derive(Clone, Copy)]
struct Gesture {
    base: Rect,
    origin: Pos2,
    size: i16,
    handle: usize,
    start: Pos2,
}

fn type_font(size: i16, scale: f32, name: &str) -> FontId {
    use ab_glyph::Font;
    // egui measures ems, whereas the layer renderer measures ascent minus descent.
    let font = fonts::face(name);
    let em = font.units_per_em().unwrap_or(font.height_unscaled()) / font.height_unscaled();
    FontId::new(
        (size as f32 * em * scale).clamp(2., 384.),
        FontFamily::Name("type".into()),
    )
}

fn ink(s: &str, size: i16, name: &str) -> Rect {
    engine::ink_bounds(s, size as f32, name).map_or_else(
        || rect(0., 0., 0., size as f32),
        |b| rect(b.min.x, b.min.y, b.width(), b.height()),
    )
}

pub fn grips(r: Rect) -> [Pos2; 8] {
    [
        r.left_top(),
        r.center_top(),
        r.right_top(),
        r.right_center(),
        r.right_bottom(),
        r.center_bottom(),
        r.left_bottom(),
        r.left_center(),
    ]
}
pub fn cursor(i: usize) -> CursorIcon {
    match i {
        0 | 4 => CursorIcon::ResizeNwSe,
        2 | 6 => CursorIcon::ResizeNeSw,
        1 | 5 => CursorIcon::ResizeVertical,
        3 | 7 => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::Move,
    }
}

impl Gesture {
    fn placement(self, point: Pos2, text: &str, name: &str) -> (i16, Pos2) {
        let delta = point - self.start;
        if self.handle >= 8 {
            return (self.size, self.origin + delta);
        }
        let opposite = (self.handle + 4) % 8;
        let pivot = grips(self.base)[opposite];
        let vector = grips(self.base)[self.handle] - pivot;
        let factor = 1. + delta.dot(vector) / vector.length_sq().max(1.);
        let size = (self.size as f32 * factor).round().clamp(6., 256.) as i16;
        let offset = grips(ink(text, size, name))[opposite].to_vec2();
        (size, pivot - offset)
    }
}

fn screen(bounds: Rect, img: Rect, scale: f32) -> Rect {
    Rect::from_min_size(
        img.min + bounds.min.to_vec2() * scale,
        bounds.size() * scale,
    )
}

enum BorderAction {
    Edit,
    Drag(usize),
}

fn border(ui: &Ui, clip: Rect, bounds: Rect, active: bool) -> Option<BorderAction> {
    let p = ui.painter_at(clip);
    let frame =
        Rect::from_center_size(bounds.center(), bounds.size().max(vec2(20., 16.))).expand(9.);
    let mut started = None;
    // Clip before dashing so extreme zoom levels do not build huge offscreen meshes.
    for (i, (a, b)) in [
        (frame.left_top(), frame.right_top()),
        (frame.left_bottom(), frame.right_bottom()),
        (frame.left_top(), frame.left_bottom()),
        (frame.right_top(), frame.right_bottom()),
    ]
    .into_iter()
    .enumerate()
    {
        let edge = Rect::from_two_pos(a, b);
        if !clip.intersects(edge) {
            continue;
        }
        let segment = edge.intersect(clip);
        p.line_segment(
            [segment.min, segment.max],
            Stroke::new(2_f32, Color32::from_black_alpha(195)),
        );
        p.extend(Shape::dashed_line(
            &[segment.min, segment.max],
            Stroke::new(1.5_f32, Color32::WHITE),
            4.,
            3.,
        ));
        let res = ui
            .interact(
                edge.expand(5.).intersect(clip),
                ui.id().with(("text edge", i)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Move)
            .on_hover_text("Click to edit text   ·   Drag to move");
        if res.clicked_by(PointerButton::Primary) {
            started = Some(BorderAction::Edit);
        }
        if res.drag_started_by(PointerButton::Primary) {
            started = Some(BorderAction::Drag(8));
        }
    }
    for (i, pt) in grips(frame).into_iter().enumerate() {
        let hit = Rect::from_center_size(pt, Vec2::splat(16.));
        if !hit.intersects(clip) {
            continue;
        }
        let res = ui
            .interact(
                hit.intersect(clip),
                ui.id().with(("text handle", i)),
                Sense::drag(),
            )
            .on_hover_cursor(cursor(i));
        if res.drag_started_by(PointerButton::Primary) {
            started = Some(BorderAction::Drag(i));
        }
        let r = Rect::from_center_size(pt, Vec2::splat(if res.hovered() { 11. } else { 9. }));
        p.rect_filled(r.expand(1.5), 2, INK);
        p.rect_filled(
            r,
            1,
            if res.hovered() || res.dragged() {
                GREEN
            } else if active {
                rgb(193, 255, 235)
            } else {
                Color32::WHITE
            },
        );
    }
    started
}

impl Editor {
    fn type_geometry(&self, index: usize) -> Option<(Pos2, Rect)> {
        let l = self.doc.stack().layers.get(index)?;
        let info = l.props.lettering.as_ref()?;
        if !l.props.visible || l.props.opacity == 0 {
            return None;
        }
        let (w, h) = self.doc.stack().dims();
        let center = pos2(
            info.center[0] * w as f32 + l.props.offset[0] as f32,
            info.center[1] * h as f32 + l.props.offset[1] as f32,
        );
        let local = ink(&info.text, info.size, &info.font);
        let origin = center - local.center().to_vec2();
        Some((origin, local.translate(origin.to_vec2())))
    }
    pub fn hit_text(&self, img: Rect, pt: Pos2) -> Option<usize> {
        if !img.contains(pt) {
            return None;
        }
        let scale = img.width() / self.doc.stack().dims().0 as f32;
        (0..self.doc.stack().layers.len()).rev().find(|&index| {
            self.type_geometry(index)
                .is_some_and(|(_, r)| screen(r, img, scale).expand(4.).contains(pt))
        })
    }
    pub fn edit_existing(&mut self, index: usize, cursor: Option<usize>) {
        let Some((origin, _)) = self.type_geometry(index) else {
            return;
        };
        self.doc.select(index);
        if !self.writable() {
            return;
        }
        let Some(info) = self.doc.stack().selected().props.lettering.clone() else {
            return;
        };
        self.choose_tool(Tool::Text);
        self.studio.edit_type = true;
        self.text_size = info.size;
        self.color = info.rgba();
        self.font_name = info.font;
        self.text = info.text;
        self.inline = Some(Inline::new(origin, cursor));
    }
    pub fn commit_text(&mut self) {
        let Some(edit) = self.inline.take() else {
            return;
        };
        if let Some(pixels) = engine::caption_with_font(
            &self.text,
            self.text_size as f32,
            self.color,
            &self.font_name,
        ) {
            let bounds =
                ink(&self.text, self.text_size, &self.font_name).translate(edit.origin.to_vec2());
            let mut stack = self.doc.stack().clone();
            let (w, h) = stack.dims();
            let center = [bounds.center().x / w as f32, bounds.center().y / h as f32];
            let original = stack.selected().props.lettering.as_ref();
            let unchanged = self.studio.edit_type
                && original.is_some_and(|info| {
                    let off = stack.selected().props.offset;
                    info.font == self.font_name
                        && info.size == self.text_size
                        && info.text == self.text
                        && info.rgba() == self.color
                        && ((info.center[0] - center[0]) * w as f32 + off[0] as f32).abs() < 0.01
                        && ((info.center[1] - center[1]) * h as f32 + off[1] as f32).abs() < 0.01
                });
            if !unchanged {
                if !self.studio.edit_type && !self.room() {
                    self.inline = Some(edit);
                    return;
                }
                let mut data = RgbaImage::new(w, h);
                imageops::overlay(
                    &mut data,
                    &pixels,
                    bounds.min.x.round() as i64,
                    bounds.min.y.round() as i64,
                );
                if self.studio.edit_type {
                    let layer = stack.selected_mut();
                    layer.align();
                    layer.data = Arc::new(data);
                    if layer
                        .props
                        .lettering
                        .as_ref()
                        .is_some_and(|info| info.text != self.text)
                    {
                        layer.props.name = self.text.clone();
                    }
                } else {
                    stack.insert(Layer::new(self.text.clone(), Arc::new(data)));
                }
                let [r, g, b, alpha] = self.color;
                stack.selected_mut().props.lettering = Some(layers::TypeInfo {
                    text: self.text.clone(),
                    font: self.font_name.clone(),
                    size: self.text_size,
                    color: [r, g, b],
                    alpha,
                    center,
                });
                self.doc.commit(
                    stack,
                    if edit.quick {
                        "Resize text"
                    } else {
                        "Text layer"
                    },
                    false,
                );
            }
        }
        self.choose_tool(Tool::Move);
    }

    pub fn canvas_text(&mut self, ui: &mut Ui, target: &Response, img: Rect, viewport: Rect) {
        let scale = img.width() / self.doc.stack().dims().0 as f32;
        let ctx = &ui.ctx().clone();
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let image_point = |pt: Pos2| ((pt - img.min) / scale).to_pos2();
        if self.tool == Tool::Move
            && (!self.doc.stack().extra.is_empty() || self.arrange.delta() != [0; 2])
        {
            return;
        }
        if target.clicked_by(PointerButton::Primary)
            && (self.tool == Tool::Text || target.double_clicked())
            && let Some(pt) = pointer
        {
            let typing = self.tool == Tool::Text;

            if typing {
                self.commit_text();
            }
            if let Some(index) = self.hit_text(img, pt) {
                if typing || self.doc.stack().active == index {
                    let caret = self.type_geometry(index).and_then(|(at, _)| {
                        let info = self.doc.stack().layers[index].props.lettering.as_ref()?;
                        let galley = ui.painter().layout_no_wrap(
                            info.text.clone(),
                            type_font(info.size, scale, &info.font),
                            TEXT,
                        );
                        Some(
                            galley
                                .cursor_from_pos(pt - (img.min + at.to_vec2() * scale))
                                .index,
                        )
                    });
                    self.edit_existing(index, caret);
                }
            } else if typing && img.contains(pt) && self.room() {
                self.choose_tool(Tool::Text);
                let origin = image_point(pt) - vec2(0., self.text_size as f32 * 0.5);
                self.inline = Some(Inline::new(origin, Some(0)));
            }
            ctx.request_repaint();
        }
        if self.studio.transform != [100, 0] {
            return;
        }
        let existing = self.doc.stack().active;
        let focused = self.inline.is_some();
        let (origin, bounds, size) = if let Some(session) = self.inline.as_mut() {
            if self.editor_font != self.font_name {
                self.editor_font = self.font_name.clone();
                install_fonts(ctx, &self.editor_font);
                session.cached = None;
                ctx.request_repaint();
            }
            if let Some(drag) = session.drag
                && let Some(pt) = pointer
            {
                ctx.set_cursor_icon(cursor(drag.handle));
                (self.text_size, session.origin) =
                    drag.placement(image_point(pt), &self.text, &self.font_name);
                if !ui.input(|i| i.pointer.primary_down()) {
                    session.drag = None;
                    if session.quick {
                        self.commit_text();
                        ctx.request_repaint();
                        return;
                    }
                }
            }
            let at = session.origin;
            let local = ink(&self.text, self.text_size, &self.font_name);
            let r = local.translate(at.to_vec2());
            let original = screen(r, img, scale);
            if local.width() > 0. {
                if session.cached.as_ref().is_none_or(|(t, s, c, _)| {
                    t != &self.text || *s != self.text_size || *c != self.color
                }) && let Some(img) = engine::caption_with_font(
                    &self.text,
                    self.text_size as f32,
                    self.color,
                    &self.font_name,
                ) {
                    session.cached = Some((
                        self.text.clone(),
                        self.text_size,
                        self.color,
                        texture(ctx, &img, "active text"),
                    ));
                }
                if let Some((_, _, _, tex)) = &session.cached {
                    ui.painter_at(img.intersect(viewport)).image(
                        tex.id(),
                        original,
                        UV,
                        Color32::WHITE,
                    );
                }
            }
            // A batch can include both the end of a font query and its Enter.
            // Never replay that batch into the canvas after closing the popup.
            if !session.quick
                && !self.palette.active()
                && !Popup::is_any_open(ctx)
                && !ctx.input(|i| i.key_pressed(Key::Enter))
            {
                let id = Id::new("inline type");
                let font = type_font(self.text_size, scale, &self.font_name);
                let line = img.min + at.to_vec2() * scale;
                let width = ui
                    .painter()
                    .layout_no_wrap(self.text.clone(), font.clone(), TEXT)
                    .size()
                    .x
                    .max(24.)
                    + 1.;
                let line_rect = Rect::from_min_size(line, vec2(width, font.size));
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(line_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                child.set_clip_rect(viewport.intersect(img));
                child.visuals_mut().selection.stroke.color = Color32::TRANSPARENT;
                child.visuals_mut().selection.bg_fill =
                    Color32::from_rgba_unmultiplied(20, 137, 238, 115);
                child.visuals_mut().text_cursor.stroke = Stroke::new(2_f32, GREEN);
                if session.focus {
                    let mut state = egui::text_edit::TextEditState::default();
                    let from = text::CCursor::new(session.cursor.unwrap_or(0));
                    let to =
                        CCursor::new(session.cursor.unwrap_or_else(|| self.text.chars().count()));
                    state
                        .cursor
                        .set_char_range(Some(CCursorRange::two(from, to)));
                    state.store(ctx, id);
                    session.focus = false;
                }
                if ui.is_enabled()
                    && session.drag.is_none()
                    && !ctx.input(|i| i.pointer.any_down())
                    && !ctx.wants_keyboard_input()
                {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                // A real text widget owns cursor movement, selection, IME and the clipboard.
                // The glyphs themselves use the exact same rasterizer as the saved layer.
                let response = child.add(
                    TextEdit::singleline(&mut self.text)
                        .id(id)
                        .font(font)
                        .frame(false)
                        .margin(Margin::ZERO)
                        .char_limit(80)
                        .clip_text(false)
                        .desired_width(width)
                        .text_color(Color32::TRANSPARENT),
                );
                if response.changed() {
                    ctx.request_repaint();
                }
            }
            (at, r, self.text_size)
        } else {
            let Some((at, r)) = self.type_geometry(existing) else {
                return;
            };
            if self.doc.stack().selected().props.locked {
                return;
            }
            let Some(info) = self.doc.stack().selected().props.lettering.as_ref() else {
                return;
            };
            (at, r, info.size)
        };
        let mut visible = screen(bounds, img, scale);
        if bounds.width() == 0. {
            visible.max.x += 40.;
        }
        let action = border(ui, viewport, visible, focused);
        if matches!(action, Some(BorderAction::Edit)) && !focused {
            self.edit_existing(existing, None);
            ctx.request_repaint();
        } else if let Some(BorderAction::Drag(handle)) = action
            && let Some(pt) = pointer
        {
            if !focused {
                self.edit_existing(existing, Some(0));
                if let Some(session) = &mut self.inline {
                    session.quick = true;
                }
            }
            if let Some(session) = &mut self.inline {
                let pt = ctx.input(|i| i.pointer.press_origin()).unwrap_or(pt);
                session.drag = Some(Gesture {
                    base: bounds,
                    origin,
                    size,
                    handle,
                    start: image_point(pt),
                });
            }
        }
    }
}

impl Editor {
    pub fn font_picker(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Typeface").color(SOFT));
        let width = ui.available_width();
        let response = ComboBox::from_id_salt("font picker")
            .width(width)
            .height(350.)
            .truncate()
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .selected_text(&self.font_name)
            .show_ui(ui, |ui| {
                let search = ui.add(
                    TextEdit::singleline(&mut self.font_search)
                        .hint_text("Search families and styles")
                        .desired_width(width - 22.),
                );
                if !ui.ctx().input(|i| i.pointer.any_down()) {
                    search.request_focus()
                }
                let query = self.font_search.trim().to_lowercase();
                let mut matches: Vec<_> = fonts::names()
                    .filter(|s| {
                        let lower = s.to_lowercase();
                        query.split_whitespace().all(|part| lower.contains(part))
                    })
                    .collect();
                if let Some(i) = matches.iter().position(|name| name.to_lowercase() == query) {
                    matches.swap(0, i);
                }
                if matches.is_empty() {
                    hint(ui, "No matching fonts.")
                }
                let row = 29.;
                ScrollArea::vertical().max_height(240.).show_rows(
                    ui,
                    row,
                    matches.len(),
                    |ui, range| {
                        for i in range {
                            let name = matches[i];
                            let selected = ui
                                .add_sized(
                                    [width - 30., row],
                                    Button::selectable(&self.font_name == name, name).truncate(),
                                )
                                .on_hover_text(name);
                            if selected.clicked()
                                || (i == 0 && ui.input(|i| i.key_pressed(Key::Enter)))
                            {
                                if fonts::lookup(name).is_some() {
                                    self.font_name = name.clone();
                                } else {
                                    self.toast(
                                        "Could not load that font. Please choose a different face.",
                                    )
                                }
                                self.font_search.clear();
                                search.surrender_focus();
                                ui.close();
                            }
                        }
                    },
                );
            });
        if response.inner.is_none() {
            self.font_search.clear()
        }
        if fonts::lookup(&self.font_name).is_none() {
            hint(ui, "Font unavailable. Text edits will use Lato Bold.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_just_text_alpha_updates_pixels_and_remains_editable() {
        let ctx = Context::default();
        setup(&ctx);
        let mut editor = Editor::new(&ctx, None);
        let index = editor.doc.stack().active;
        let before = editor.doc.stack().selected().data.clone();
        let revision = editor.doc.cursor;
        editor.edit_existing(index, None);
        editor.color[3] = 102;
        editor.commit_text();
        let after = &editor.doc.stack().selected().data;
        assert_eq!(after.pixels().map(|px| px[3]).max(), Some(102));
        for (old, new) in before.pixels().zip(after.pixels()) {
            assert_eq!(new[3], (old[3] as f32 * 0.4).round() as u8);
        }
        editor.reset_colors();
        editor.edit_existing(index, None);
        assert_eq!(editor.color[3], 102);
        editor.commit_text();
        assert_eq!(editor.doc.cursor, revision + 1);
        editor.jump(revision);
        assert_eq!(
            editor
                .doc
                .stack()
                .selected()
                .props
                .lettering
                .as_ref()
                .unwrap()
                .alpha,
            255
        );
        editor.jump(revision + 1);
        editor.choose_tool(Tool::Draw);
        editor.color[3] = 0;
        editor.stroke.push([10., 10.]);
        editor.finish_mark(&ctx);
        assert_eq!(editor.doc.cursor, revision + 1);
        assert!(editor.doc.stack().selected().props.lettering.is_some());
    }

    #[test]
    fn resizing_keeps_opposite_handle_fixed() {
        let origin = pos2(30., 50.);
        let before = ink("Editing", 60, fonts::REGULAR).translate(origin.to_vec2());
        for handle in 0..8 {
            let start = grips(before)[handle];
            let anchor = grips(before)[(handle + 4) % 8];
            let drag = Gesture {
                base: before,
                origin,
                size: 60,
                handle,
                start,
            };
            let (size, at) = drag.placement(start + (start - anchor), "Editing", fonts::REGULAR);
            assert_eq!(size, 120);
            assert_eq!(
                grips(ink("Editing", size, fonts::REGULAR).translate(at.to_vec2()))
                    [(handle + 4) % 8],
                anchor
            );
        }
    }
}
