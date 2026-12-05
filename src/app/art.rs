use super::super::*;

impl Art<'_> {
    pub(crate) fn at(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }
    pub(crate) fn rect(&self, [x, y, w, h]: Bounds) -> Rect {
        Rect::from_min_size(self.at(x, y), Vec2::new(w, h) * self.scale)
    }
    pub(crate) fn radius(&self, value: f32) -> u8 {
        (value * self.scale).round() as u8
    }
    /// Sidebar row height that keeps room for the fixed UI font when a narrow
    /// window shrinks the layout scale below the text's line height.
    pub(crate) fn sidebar_row_height(&self, design_height: f32) -> f32 {
        (design_height * self.scale)
            .max(theme::Typography::default().sidebar_title * self.font_scale * 1.45)
    }
    /// Dock tab height with the same font-aware minimum.
    pub(crate) fn tab_bar_height(&self) -> f32 {
        (26. * self.scale).max(theme::Typography::default().body * self.font_scale * 1.45)
    }
    /// Profile footer height that keeps the 36-point "User" label readable when
    /// a narrow window would otherwise shrink the footer below the text.
    pub(crate) fn profile_footer_height(&self) -> f32 {
        (79. * self.scale).max(36. * self.font_scale * 1.5)
    }
    pub(crate) fn round(&self, ui: &egui::Ui, b: Bounds, r: f32, color: Color32) {
        ui.painter()
            .rect_filled(self.rect(b), self.radius(r), color);
    }
    pub(crate) fn widget_image(&self, name: &str, size: f32) -> egui::Image<'_> {
        egui::Image::new((self.textures[name].id(), Vec2::splat(size * self.scale)))
    }
    pub(crate) fn widget_icon(&self, name: &str) -> egui::Image<'_> {
        self.widget_image(name, 24. * ICON_GLYPH_RATIO)
    }
    pub(crate) fn paint_icon(&self, painter: &egui::Painter, name: &str, rect: Rect) {
        let size = rect.size().min_elem().min(24. * self.scale) * ICON_GLYPH_RATIO;
        self.paint_image(
            painter,
            name,
            Rect::from_center_size(rect.center(), Vec2::splat(size)),
        );
    }
    pub(crate) fn icon_outline(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        painter.rect_stroke(
            rect,
            self.radius(5.),
            Stroke::new(self.scale.max(1.), color),
            StrokeKind::Inside,
        );
    }
    pub(crate) fn icon_feedback(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        rect: Rect,
    ) {
        let highlighted = response.hovered() || response.has_focus();
        self.relief_shadow(painter, response, rect, self.radius(5.), highlighted);
        if highlighted {
            self.icon_outline(painter, rect, self.colors.ink);
        }
    }
    pub(crate) fn relief_shadow(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        rect: Rect,
        radius: u8,
        highlighted: bool,
    ) {
        let relief =
            response
                .ctx
                .animate_bool_with_time(response.id.with("relief"), highlighted, 0.18);
        if relief > 0. {
            for (direction, color) in [
                (-1., Color32::from_white_alpha(144)),
                (1., Color32::from_black_alpha(110)),
            ] {
                let shadow = egui::epaint::RectShape::stroke(
                    rect.translate(Vec2::splat(1.5 * direction * self.scale)),
                    radius,
                    Stroke::new(2. * self.scale, color.gamma_multiply(relief)),
                    StrokeKind::Middle,
                )
                .with_blur_width(3. * self.scale);
                painter.add(shadow);
            }
        }
    }
    pub(crate) fn sidebar_row_frame(&self, mut row: Rect) -> Rect {
        // Keep the stroke clear of the window edge without shrinking the hover area.
        row.min.x += 5. * self.scale;
        row
    }
    pub(crate) fn sidebar_row_feedback(
        &self,
        painter: &egui::Painter,
        response: &egui::Response,
        frame: Rect,
        highlighted: bool,
        keep_outline: bool,
    ) {
        let radius = self.radius(5.);
        self.relief_shadow(painter, response, frame, radius, highlighted);
        if highlighted || keep_outline {
            painter.rect_stroke(
                frame,
                radius,
                Stroke::new(2. * self.scale, self.colors.ink),
                StrokeKind::Inside,
            );
        }
    }
    /// An overflowing hovered title scrolls left like an LED strip, looping
    /// through a gap so the full name becomes readable. The start time is keyed
    /// per row: every fresh hover restarts the strip at offset zero instead of
    /// resuming at an arbitrary global-clock position.
    pub(crate) fn sidebar_row_title_marquee(
        &self,
        painter: &egui::Painter,
        id: egui::Id,
        frame: Rect,
        title: &str,
        hovered: bool,
        time: f64,
    ) {
        let font =
            FontId::proportional(theme::Typography::default().sidebar_title * self.font_scale);
        let galley = painter.layout_no_wrap(title.to_owned(), font, self.colors.ink);
        let left = frame.left() + 34. * self.scale;
        let clip = painter.clip_rect();
        let avail = (clip.right() - left).max(0.);
        let y = frame.center().y - galley.size().y / 2.;
        if hovered && galley.size().x > avail && avail > 1. {
            // The offset is derived from wall-clock `time`, so the strip only
            // advances when a frame is drawn. Keep frames scheduled while the
            // marquee is visible; otherwise a stationary pointer produces no
            // input events and the text freezes until the mouse moves again.
            let ctx = painter.ctx();
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
            let start_id = id.with("marquee-start");
            let start = ctx
                .data(|data| data.get_temp::<f64>(start_id))
                .unwrap_or(time);
            ctx.data_mut(|data| data.insert_temp(start_id, start));
            let gap = 32. * self.scale;
            let span = avail + gap;
            let offset = ((time - start) * 42. * self.scale as f64) as f32 % span;
            painter.galley(Pos2::new(left - offset, y), galley.clone(), self.colors.ink);
            painter.galley(Pos2::new(left - offset + span, y), galley, self.colors.ink);
        } else {
            // Leaving the row clears the start so the next hover begins at zero.
            painter
                .ctx()
                .data_mut(|data| data.remove_temp::<f64>(id.with("marquee-start")));
            painter.galley(Pos2::new(left, y), galley, self.colors.ink);
        }
    }

    pub(crate) fn paint_image(&self, painter: &egui::Painter, name: &str, rect: Rect) {
        let Some(texture) = self.textures.get(name) else {
            return;
        };
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    pub(crate) fn button(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        icon: &str,
        b: Bounds,
        tip: &str,
    ) -> egui::Response {
        let rect = self.rect(b);
        let response = ui.interact(
            rect.expand(self.scale),
            ui.scope_id().with(id),
            Sense::click(),
        );
        self.icon_feedback(ui.painter(), &response, rect);
        self.paint_icon(ui.painter(), icon, rect);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip));
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
    }
    pub(crate) fn flow_button(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        icon: &str,
        size: f32,
        tip: &str,
    ) -> egui::Response {
        ui.push_id(id, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::splat(size * self.scale), Sense::click());
            self.icon_feedback(ui.painter(), &response, rect);
            self.paint_icon(ui.painter(), icon, rect);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip)
            });
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tip)
        })
        .inner
    }
}
