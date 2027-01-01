use super::*;
use engine::CONTROLS;

impl Editor {
    pub fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        p.rect_filled(r, 0, PANEL);
        line(p, r.left_top(), r.left_bottom());
        let title = match self.tool {
            Tool::Adjust => "Adjustments",
            Tool::Crop => "Crop & rotate",
            Tool::Resize => "Resize",
            Tool::Text => {
                if self.studio.edit_type {
                    "Edit text"
                } else {
                    "Add text"
                }
            }
            Tool::Draw => "Brush",
            Tool::Erase => "Eraser",
            Tool::History => "History",
            Tool::Move => "Move & transform",
            Tool::Select => "Marquee",
            Tool::Lasso => "Lasso",
            Tool::Wand => "Magic wand",
            Tool::Clone => "Clone stamp",
            Tool::Heal => "Healing brush",
            Tool::Fill => "Flood fill",
            Tool::Gradient => "Gradient",
            Tool::Shape => "Shapes",
            Tool::Pick => "Eyedropper",
            Tool::Hand => "Pan",
        };
        label(p, r.left_top() + vec2(20., 31.), title, bold(20.), TEXT);
        if self.tool == Tool::Adjust {
            if action(
                ui,
                rect(r.right() - 52., r.top() + 14., 34., 34.),
                ic::ARROW_COUNTER_CLOCKWISE,
                "",
                Kind::Ghost,
            )
            .on_hover_text("Reset tone and color")
            .clicked()
            {
                self.doc
                    .adjust(Grade::default(), "Reset adjustments", false);
            }
        } else if action(
            ui,
            rect(r.right() - 52., r.top() + 14., 34., 34.),
            ic::SLIDERS_HORIZONTAL,
            "",
            Kind::Ghost,
        )
        .on_hover_text("Tone and color")
        .clicked()
        {
            self.commit_text();
            self.choose_tool(Tool::Adjust);
        }
        let inner = Rect::from_min_max(r.min + vec2(20., 62.), r.max - vec2(20., 10.));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("inspector", title))
                .max_rect(inner)
                .layout(Layout::top_down(Align::Min)),
        );
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.set_min_width(ui.available_width());
                match self.tool {
                    Tool::Adjust => self.adjustments(ui, inner.height()),
                    Tool::Crop => self.crop_options(ui),
                    Tool::Resize => self.resize_options(ui),
                    Tool::Text | Tool::Draw | Tool::Erase => self.marks(ui),
                    Tool::History => self.history(ui),
                    Tool::Move=>self.transform_options(ui),
                    Tool::Select|Tool::Wand|Tool::Lasso=>self.selection_options(ui),
                    Tool::Clone|Tool::Heal|Tool::Fill|Tool::Gradient|Tool::Shape=>self.marks(ui),
                    Tool::Pick=>hint(ui,"Click to sample the composite before tone adjustments. Hold Alt while using the brush to sample as you paint."),
                    Tool::Hand=>hint(ui,"Scroll over the canvas to zoom. Drag to pan. Press 0 to fit or 1 to view actual pixels."),
                }
            });
    }

    fn adjustments(&mut self, ui: &mut Ui, height: f32) {
        let gap = ((height - 491.) / 16.).clamp(4., 12.);
        ui.spacing_mut().item_spacing.y = gap;
        plot(
            ui,
            &self.preview.bins,
            (height - 447. - gap * 15.).clamp(62., 112.),
        );
        ui.add_space(6.);
        let mut grade = self.doc.current().grade;
        let mut dragging = false;
        for (idx, name) in CONTROLS.iter().enumerate() {
            match idx {
                0 => heading(ui, ic::SUN, "Light"),
                4 => {
                    divider(ui);
                    heading(ui, ic::PALETTE, "Color");
                }
                7 => {
                    divider(ui);
                    heading(ui, ic::APERTURE, "Effects");
                }
                _ => {}
            }
            let old = grade.values[idx];
            let res = slider(
                ui,
                name,
                &mut grade.values[idx],
                if idx == 7 { 0 } else { -100 },
                100,
                0,
            );
            if grade.values[idx] != old {
                self.doc.adjust(grade, name, self.dragging_slider);
            }
            dragging |= res.is_pointer_button_down_on();
        }
        divider(ui);
        heading(ui, ic::CIRCLE_HALF, "Tone curve");
        let (_, r) = ui.allocate_space(vec2(ui.available_width(), 104.));
        let p = ui.painter();
        p.rect_filled(r, 6, CANVAS);
        for i in 1..4 {
            let x = r.left() + r.width() * i as f32 / 4.;
            let y = r.top() + r.height() * i as f32 / 4.;
            line(p, pos2(x, r.top()), pos2(x, r.bottom()));
            line(p, pos2(r.left(), y), pos2(r.right(), y));
        }
        let mut points = vec![r.left_bottom()];
        for (i, &v) in grade.curve.iter().enumerate() {
            let pt = pos2(
                r.left() + r.width() * (i + 1) as f32 * 0.25,
                r.bottom() - r.height() * ((i + 1) as f32 * 0.25 + v as f32 / 256.),
            );
            p.circle_filled(pt, 4., GREEN);
            points.push(pt);
        }
        points.push(r.right_top());
        p.add(Shape::line(points, Stroke::new(1.8_f32, GREEN)));
        for (i, name) in ["Darks", "Midtones", "Lights"].iter().enumerate() {
            let res = slider(ui, name, &mut grade.curve[i], -64, 63, 0);
            self.doc.adjust(grade, "Tone curve", self.dragging_slider);
            dragging |= res.is_pointer_button_down_on();
        }
        self.dragging_slider = dragging;
    }

    fn history(&mut self, ui: &mut Ui) {
        hint(
            ui,
            "Select a step to return to it. Editing from an earlier step replaces later changes.",
        );
        divider(ui);
        if wide(
            ui,
            ic::ARROW_COUNTER_CLOCKWISE,
            "Revert to original",
            Kind::Solid,
        ) {
            self.doc.reset();
            self.geometry_changed();
            self.view = Default::default();
        }
        divider(ui);
        let mut target = None;
        for (i, step) in self.doc.history.iter().enumerate().rev() {
            let (_, r) = ui.allocate_space(vec2(ui.available_width(), 35.));
            let res = ui
                .interact(r, ui.id().with(step.id), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let chosen = i == self.doc.cursor;
            if res.clicked() {
                target = Some(i);
            }
            if chosen || res.hovered() {
                ui.painter()
                    .rect_filled(r, 6, if chosen { ACTIVE } else { BUTTON });
            }
            let fg = if chosen {
                GREEN
            } else if i <= self.doc.cursor {
                TEXT
            } else {
                MUTED
            };
            label(
                ui.painter(),
                r.left_center() + vec2(10., 0.),
                &format!("{:02}", i + 1),
                regular(12.),
                MUTED,
            );
            label(
                ui.painter(),
                r.left_center() + vec2(38., 0.),
                step.label,
                bold(14.),
                fg,
            );
            if chosen {
                icon(
                    ui.painter(),
                    r.right_center() - vec2(18., 0.),
                    ic::CHECK,
                    17.,
                    GREEN,
                );
            }
        }
        if let Some(i) = target {
            self.jump(i);
        }
    }

    fn resize_options(&mut self, ui: &mut Ui) {
        let (w, h) = self.doc.current().pixels.dimensions();
        hint(ui, &format!("Current size   {w} × {h} px"));
        divider(ui);
        for (i, label) in ["Width", "Height"].iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized([61., 30.], Label::new(*label));
                let response = ui.add_sized(
                    [99., 30.],
                    DragValue::new(&mut self.size[i])
                        .range(1..=document::MAX_EDGE)
                        .speed(1),
                );
                if response.changed() && self.linked {
                    let ratio = if i == 0 {
                        h as f64 / w as f64
                    } else {
                        w as f64 / h as f64
                    };
                    self.size[1 - i] = ((self.size[i] as f64 * ratio).round() as u32).max(1);
                }
                ui.colored_label(MUTED, "px");
            });
        }
        if ui.checkbox(&mut self.linked, "Lock aspect ratio").changed() && self.linked {
            self.size[1] = ((self.size[0] as f64 * h as f64 / w as f64).round() as u32).max(1);
        }
        divider(ui);
        ui.label("Scale from current size");
        ui.columns(3, |cols| {
            for (col, f) in cols.iter_mut().zip([0.5, 1., 2.]) {
                if wide(col, "", &format!("{}%", (f * 100.) as i32), Kind::Solid) {
                    self.size = [w, h].map(|n| ((n as f32 * f).round() as u32).max(1));
                }
            }
        });
        divider(ui);
        let [nw, nh] = self.size;
        let valid = Stack::fits(self.doc.stack().layers.len(), (nw, nh));
        if !valid {
            hint(
                ui,
                "Use up to 48 MP per layer and 96 MP for the whole stack.",
            );
        }
        if wide(
            ui,
            ic::CHECK,
            "Apply resize",
            if valid && (nw, nh) != (w, h) {
                Kind::Accent
            } else {
                Kind::Disabled
            },
        ) {
            let mut stack = self.doc.stack().clone();
            self.run(ui.ctx(), "Resizing image", move || {
                stack.transform(Transform::Resize(nw, nh), true);
                Ok(Output::Resized(stack))
            });
        }
        hint(ui, "Drag the numbers or click to enter an exact size.");
    }

    fn crop_options(&mut self, ui: &mut Ui) {
        heading(ui, ic::CROP, "Aspect ratio");
        let dims = self.doc.current().pixels.dimensions();
        for pair in [
            [("Free", 0.), ("Original", dims.0 as f32 / dims.1 as f32)],
            [("1 : 1", 1.), ("4 : 5", 4. / 5.)],
            [("3 : 2", 1.5), ("16 : 9", 16. / 9.)],
        ] {
            ui.columns(2, |cols| {
                for (col, (name, ratio)) in cols.iter_mut().zip(pair) {
                    if wide(
                        col,
                        "",
                        name,
                        if self.crop.preset == name {
                            Kind::Selected
                        } else {
                            Kind::Solid
                        },
                    ) {
                        self.crop.set(name, ratio, dims);
                    }
                }
            });
        }
        let (_, _, w, h) = self.crop.selection(dims);
        hint(ui, &format!("Selection   {w} × {h} px"));
        divider(ui);
        heading(ui, ic::ARROWS_CLOCKWISE, "Transform");
        let mut edit = None;
        ui.columns(2, |cols| {
            if wide(
                &mut cols[0],
                ic::ARROW_COUNTER_CLOCKWISE,
                "Left",
                Kind::Solid,
            ) {
                edit = Some((Transform::Left, "Rotate left"));
            }
            if wide(&mut cols[1], ic::ARROW_CLOCKWISE, "Right", Kind::Solid) {
                edit = Some((Transform::Right, "Rotate right"));
            }
        });
        if wide(ui, ic::FLIP_HORIZONTAL, "Flip horizontally", Kind::Solid) {
            edit = Some((Transform::Mirror, "Flip horizontally"));
        }
        if wide(ui, ic::FLIP_VERTICAL, "Flip vertically", Kind::Solid) {
            edit = Some((Transform::Flip, "Flip vertically"));
        }
        if let Some((op, name)) = edit {
            let mut stack = self.doc.stack().clone();
            stack.transform(op, true);
            self.doc.commit(stack, name, false);
            self.geometry_changed();
        }
        divider(ui);
        if wide(ui, ic::CHECK, "Apply crop", Kind::Accent) {
            self.apply_crop();
        }
        hint(
            ui,
            "Drag a corner to resize the crop. Drag inside to reposition it. Rotations and flips apply immediately.",
        );
    }

    pub fn apply_crop(&mut self) {
        let base = &*self.doc.current().pixels;
        let (x, y, w, h) = self.crop.selection(base.dimensions());
        if (w, h) != base.dimensions() {
            let mut stack = self.doc.stack().clone();
            stack.transform(Transform::Crop(x, y, w, h), true);
            self.doc.commit(stack, "Crop", false);
            self.geometry_changed();
        }
        self.choose_tool(Tool::Adjust);
        self.view = Default::default();
    }

    fn marks(&mut self, ui: &mut Ui) {
        let is_text = self.tool == Tool::Text;
        if is_text {
            if self.inline.is_none() {
                hint(
                    ui,
                    "Click on the image to type, or click an existing text layer to edit it.",
                );
            } else {
                hint(
                    ui,
                    "Drag the dotted border to move text. Drag a handle to resize it.",
                );
            }
            ui.add_space(4.);
            self.font_picker(ui);
            slider(ui, "Text size (px)", &mut self.text_size, 6, 256, 80);
        } else {
            if matches!(self.tool, Tool::Clone | Tool::Heal) {
                hint(
                    ui,
                    "Click to set a source, then paint on the target. Alt-click to resample.",
                );
                if self.studio.sample.is_some()
                    && wide(ui, ic::EYEDROPPER, "Pick another source", Kind::Solid)
                {
                    self.studio.sample = None;
                }
            }
            if self.studio.mask {
                hint(
                    ui,
                    "Editing mask. Brush hides pixels and eraser restores them.",
                );
                if wide(ui, "", "Edit layer pixels", Kind::Solid) {
                    self.studio.mask = false;
                }
            }
            if self.tool == Tool::Shape {
                self.shape_options(ui);
            }
            if self.tool == Tool::Fill {
                slider(ui, "Tolerance", &mut self.studio.tolerance, 0, 255, 28);
            }
            if matches!(
                self.tool,
                Tool::Clone | Tool::Heal | Tool::Draw | Tool::Erase
            ) {
                slider(ui, "Diameter (px)", &mut self.brush_size, 1, 512, 24);
                slider(ui, "Hardness", &mut self.studio.hardness, 0, 100, 85);
                ui.checkbox(&mut self.studio.use_force, "Pressure controls size");
            }
            slider(ui, "Opacity", &mut self.studio.opacity, 1, 100, 100);
        }
        divider(ui);
        if !matches!(self.tool, Tool::Erase | Tool::Clone | Tool::Heal) && !self.studio.mask {
            if self.tool == Tool::Gradient {
                ui.horizontal(|ui| {
                    ui.label("End color");
                    ui.color_edit_button_srgb(&mut self.studio.secondary);
                });
                hint(ui, "Drag across the canvas to set the gradient direction.");
            }
            heading(ui, ic::PALETTE, "Color");
            let colors = [
                [255, 255, 255],
                [12, 15, 22],
                [255, 101, 98],
                [255, 181, 73],
                [255, 235, 99],
                [119, 231, 196],
                [101, 168, 255],
                [203, 144, 255],
            ];
            let (id, r) = ui.allocate_space(vec2(ui.available_width(), 32.));
            for (i, c) in colors.into_iter().enumerate() {
                let pos = r.left_center() + vec2((i as f32 + 0.5) * r.width() / 8., 0.);
                let res = ui
                    .interact(
                        Rect::from_center_size(pos, Vec2::splat(26.)),
                        id.with(i),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if res.clicked() {
                    self.color = c;
                }
                ui.painter().circle_filled(pos, 9.5, rgb(c[0], c[1], c[2]));
                if c == self.color || res.hovered() {
                    ui.painter()
                        .circle_stroke(pos, 12., Stroke::new(1.5_f32, GREEN));
                }
            }
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut self.color);
                ui.label(format!(
                    "#{:02X}{:02X}{:02X}",
                    self.color[0], self.color[1], self.color[2]
                ));
            });
            divider(ui);
        }
        if is_text {
            if self.inline.is_some() {
                if wide(ui, ic::CHECK, "Apply text", Kind::Accent) {
                    self.commit_text();
                }
                if wide(ui, ic::X, "Cancel", Kind::Ghost) {
                    self.choose_tool(Tool::Move);
                }
                hint(ui, "Enter applies the text. Esc cancels.");
            }
        } else if self.studio.mask {
            return;
        } else if self.tool == Tool::Erase {
            hint(
                ui,
                "Drag to erase pixels. The checkerboard marks transparent areas. Export as PNG or WebP to keep them.",
            );
        } else {
            hint(
                ui,
                "Edits affect the active layer inside the current selection.",
            );
        }
        if self.tool != Tool::Erase && self.doc.current().grade != Grade::default() {
            ui.add_space(4.);
            hint(ui, "Color adjustments also affect new marks.");
        }
    }
}

impl Editor {
    fn transform_options(&mut self, ui: &mut Ui) {
        if self.arrange.free.is_some() {
            self.free_options(ui);
            return;
        }
        if let Some(index) = self.studio.effects_tab {
            self.effect_options(ui, index);
            return;
        }
        self.move_settings(ui);
        let single = self.doc.stack().extra.is_empty();
        let mut transform = false;
        ui.columns(2, |cols| {
            transform = wide(&mut cols[0], ic::BOUNDING_BOX, "Transform", Kind::Solid);
            if wide(
                &mut cols[1],
                ic::SPARKLE,
                "Effects",
                if single { Kind::Solid } else { Kind::Disabled },
            ) && self.writable()
            {
                self.studio.effects_tab = Some(0);
            }
        });
        if transform {
            self.begin_free();
            return;
        }
        let layer = self.doc.stack().selected();
        let [x, y] = layer.props.offset;
        if self.doc.stack().extra.is_empty()
            && layer.props.lettering.is_some()
            && wide(ui, ic::TEXT_T, "Edit text", Kind::Solid)
        {
            self.edit_existing(self.doc.stack().active, None);
            return;
        }
        heading(ui, ic::BOUNDING_BOX, "Layer geometry");
        ui.horizontal(|ui| {
            let mut next = [x, y];
            for (i, name) in ["X", "Y"].iter().enumerate() {
                ui.label(*name);
                ui.add_sized(
                    [77., 28.],
                    DragValue::new(&mut next[i])
                        .range(-16384..=16384)
                        .suffix(" px"),
                );
            }
            if next != [x, y] && self.can_move() {
                let mut stack = self.doc.stack().clone();
                stack.translate([next[0] - x, next[1] - y]);
                self.doc.commit(stack, "Position", false);
            }
        });
        let mut transform = None;
        ui.columns(2, |cols| {
            if wide(&mut cols[0], ic::FLIP_HORIZONTAL, "Flip X", Kind::Solid) {
                transform = Some(Transform::Mirror);
            }
            if wide(&mut cols[1], ic::FLIP_VERTICAL, "Flip Y", Kind::Solid) {
                transform = Some(Transform::Flip);
            }
        });
        if let Some(op) = transform
            && self.can_move()
        {
            let mut stack = self.doc.stack().clone();
            stack.transform(op, false);
            self.doc.commit(stack, "Flip layers", false);
        }
        hint(
            ui,
            "Arrow keys move 1 px. Shift moves 10 px or constrains a drag. Hold Alt to bypass snapping.",
        );
        divider(ui);
        if self.arrange.options.rulers
            && !self.doc.stack().guides.is_empty()
            && wide(ui, ic::RULER, "Clear guides", Kind::Solid)
        {
            let mut stack = self.doc.stack().clone();
            stack.guides.clear();
            self.doc.commit(stack, "Clear guides", false);
        }
        if wide(ui, ic::FILE_IMAGE, "Place image as layer", Kind::Solid) {
            self.import_layer(ui.ctx());
        }
        if wide(ui, ic::PENCIL_SIMPLE, "Rename layer", Kind::Solid) {
            self.studio.name = self.doc.stack().selected().props.name.clone();
            self.dialog = Some(Dialog::Rename);
        }
    }
    fn shape_options(&mut self, ui: &mut Ui) {
        ui.columns(2, |cols| {
            for (i, (label, glyph)) in [("Rectangle", ic::RECTANGLE), ("Ellipse", ic::CIRCLE)]
                .iter()
                .enumerate()
            {
                if wide(
                    &mut cols[i],
                    glyph,
                    label,
                    if self.studio.ellipse == (i == 1) {
                        Kind::Selected
                    } else {
                        Kind::Solid
                    },
                ) {
                    self.studio.ellipse = i == 1;
                }
            }
        });
    }
    fn selection_options(&mut self, ui: &mut Ui) {
        use selection::Mode::*;
        let choices = [
            (Replace, ic::SELECTION, "New"),
            (Add, ic::SELECTION_PLUS, "Add"),
            (Subtract, ic::MINUS, "Subtract"),
            (Intersect, ic::INTERSECT_SQUARE, "Intersect"),
        ];
        ui.columns(2, |cols| {
            for (i, (mode, icon, name)) in choices.into_iter().enumerate() {
                if wide(
                    &mut cols[i % 2],
                    icon,
                    name,
                    if self.studio.mode == mode {
                        Kind::Selected
                    } else {
                        Kind::Solid
                    },
                ) {
                    self.studio.mode = mode;
                }
            }
        });
        let previous = (self.studio.wand_tolerance, self.studio.feather);
        let mut refine = false;
        match self.tool {
            Tool::Select => self.shape_options(ui),
            Tool::Lasso => hint(ui, "Draw a freehand outline around the region."),
            _ => {
                let tolerance = slider(
                    ui,
                    "Color tolerance",
                    &mut self.studio.wand_tolerance,
                    0,
                    128,
                    8,
                );
                refine |= tolerance.drag_stopped()
                    || tolerance.clicked()
                    || (previous.0 != self.studio.wand_tolerance
                        && !tolerance.is_pointer_button_down_on());
                refine |= ui
                    .checkbox(&mut self.studio.contiguous, "Contiguous pixels only")
                    .changed();
            }
        }
        let feather = slider(ui, "Feather (px)", &mut self.studio.feather, 0, 32, 0);
        refine |= feather.drag_stopped()
            || feather.clicked()
            || (previous.1 != self.studio.feather && !feather.is_pointer_button_down_on());
        if self.tool == Tool::Wand
            && refine
            && let Some(seed) = self.doc.current().wand
        {
            self.wand(seed, true);
        }
        divider(ui);
        if self.doc.current().selection.is_some() {
            if wide(
                ui,
                ic::SELECTION_SLASH,
                "Deselect   ·   Ctrl+D",
                Kind::Accent,
            ) {
                self.doc.select_pixels(None, "Deselect");
            }
            if wide(ui, ic::SELECTION_INVERSE, "Invert selection", Kind::Solid) {
                self.invert_selection();
            }
            if wide(ui, ic::CIRCLE_HALF, "Create layer mask", Kind::Solid) {
                self.layer_action(studio::Command::Mask);
            }
            if wide(ui, ic::COPY, "Copy to new layer", Kind::Solid) {
                self.copy_selection(false);
                self.paste_selection();
            }
            if wide(ui, ic::TRASH, "Clear selected pixels", Kind::Solid) {
                self.clear_selection();
            }
        } else if self.tool == Tool::Wand {
            hint(
                ui,
                "Click a color. Lower the tolerance to separate similar shades. Shift adds and Alt subtracts.",
            );
        } else {
            hint(
                ui,
                "Shift adds to the selection. Alt subtracts. Press Esc to deselect.",
            );
        }
    }
}
