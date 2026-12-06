use super::super::*;

impl eframe::App for Harness {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        #[cfg(not(target_arch = "wasm32"))]
        self.window_controls.reconcile_input(raw);
        self.capture_terminal_context_click(raw);
    }

    #[cfg(all(test, target_arch = "wasm32"))]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        // The window clear color follows the theme's paper so rounded corners and
        // the borderless frame never flash a different neutral.
        let paper = self.palette().paper;
        [
            paper.r() as f32 / 255.,
            paper.g() as f32 / 255.,
            paper.b() as f32 / 255.,
            1.,
        ]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.poll_image_job();
        let ctx = ui.ctx().clone();
        let bounds = ctx.viewport_rect();
        let scale = layout_scale(&ctx);
        self.update_pane_resizing(&ctx, scale);
        self.tree_context_click = if ctx.input(|input| input.pointer.secondary_clicked()) {
            ctx.input(|input| input.pointer.interact_pos())
        } else {
            None
        };
        clipboard::drain(&ctx);
        self.poll_attachment_pick();
        self.poll_skill_pick();
        self.poll_sessions(&ctx);
        self.poll_approvals(&ctx);
        self.sync_slash();
        self.poll_pane_control();
        self.poll_voice(&ctx);
        self.math.pump(&ctx);
        self.mermaid.pump(&ctx);
        self.favicons.pump(&ctx);
        let shortcuts = self.keymap.resolve(&ctx);
        self.handle_shortcuts(shortcuts, &ctx);
        if self.textures.is_empty() {
            self.textures = load_art(&ctx, self.effective_dark());
        }
        let size = bounds.size() / scale;
        let origin = bounds.min;
        let previous = self.effective_dark();
        let textures = std::mem::take(&mut self.textures);
        let art = Art {
            origin,
            scale,
            font_scale: self.font_scale(),
            colors: self.palette(),
            textures: &textures,
        };
        ui.painter().rect_filled(bounds, 0, art.colors.paper);
        self.warm_math(&ctx, &art);
        self.favicons.begin_frame(
            !self.controls.show_more
                && self.controls.dialog.is_none()
                && self.terminal_settings.is_none()
                && !egui::Popup::is_any_open(&ctx)
                && self.toasts.is_empty(),
        );
        if self.controls.show_more {
            self.more_screen(ui, &art, bounds);
        } else {
            self.show_workspace(ui, &art, bounds, size);
        }
        // The dock is hidden while 「更多」 is open, so a deferred layout write
        // from a separator drag must be flushed here rather than in paint_panes.
        self.flush_layout(&ctx);
        // eframe's web backend does not implement AccessKit; mirror the dock
        // into a hidden ARIA tree so the browser can expose the panes/tabs.
        #[cfg(target_arch = "wasm32")]
        crate::a11y_web::sync(self, !self.controls.show_more);
        self.session_dialog(ui, &art);
        self.approval_dialog(ui, &art);

        paint_header_marks(&ctx, &art);
        self.terminal_settings_modal(ui, &art);
        #[cfg(not(target_arch = "wasm32"))]
        self.window_controls.show(&ctx, &art);
        #[cfg(not(target_arch = "wasm32"))]
        resize_window(ui, bounds);
        if self.math.has_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        if self.math_warmup.enabled && self.math_warmup.phase != WarmupPhase::Done {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.flush_status(&ctx);
        if let Some(action) = self.toast_textures.show(&ctx, &mut self.toasts) {
            self.handle_toast_action(action, &ctx);
        }
        self.favicons.flush_overlays(&ctx);
        self.textures = if previous != self.effective_dark() {
            ctx.set_theme(if self.effective_dark() {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
            load_art(&ctx, self.effective_dark())
        } else {
            textures
        };
    }
}

impl Harness {
    pub(crate) fn show_workspace(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        bounds: Rect,
        size: Vec2,
    ) {
        let ctx = ui.ctx().clone();
        let scale = art.scale;
        self.advance_archive(&ctx, scale);
        let sidebar_id = Id::unique("sidebar-overlay");
        let sidebar_rect = art.rect([0., 0., SIDEBAR_WIDTH, size.y]);
        let tracking_rect = if self.sidebar_hovered || self.sidebar_pinned {
            sidebar_rect
        } else {
            art.rect([
                0.,
                0.,
                SIDEBAR_WIDTH * self.sidebar_motion.progress(),
                size.y,
            ])
        };
        let (now, pointer) = ctx.input(|input| (input.time, input.pointer.hover_pos()));
        #[cfg(target_arch = "wasm32")]
        let pointer = if self.web_sidebar_dismissed {
            // Clicking the Web toggle to close must win over hovering the same area.
            self.web_sidebar_dismissed = self.sidebar_motion.progress() > 0.
                && pointer.is_some_and(|pos| sidebar_rect.contains(pos));
            pointer.filter(|_| !self.web_sidebar_dismissed)
        } else {
            pointer
        };
        let held_open = self.sidebar_pinned
            || (self.sidebar_motion.progress() > 0. && egui::Popup::is_any_open(&ctx))
            || self.archive_swipe.is_some();
        self.sidebar_hovered = sidebar_hover_target(bounds, tracking_rect, pointer);
        if let Some(delay) = self
            .sidebar_motion
            .update(now, self.sidebar_hovered, held_open)
        {
            ctx.request_repaint_after(delay);
        }
        let slide = self.sidebar_motion.progress();
        let layout = WindowLayout::new(size, slide, 0.);
        let pane_bounds = Rect::from_min_max(art.at(layout.left, HEADER), art.at(size.x, size.y));
        if slide == 0. {
            paint_edge_gradient(
                ui.painter(),
                sidebar_trigger_rect(bounds),
                Color32::from_rgba_unmultiplied(90, 190, 250, 160),
            );
            // The native sidebar normally opens on hover. Screen-reader users
            // and external agents cannot hover, so expose the same strip as a
            // focusable, invisible button; activating it pins the sidebar open.
            let trigger = ui.interact(
                sidebar_trigger_rect(bounds),
                Id::unique("sidebar-open-a11y"),
                Sense::click(),
            );
            let lang = self.book.language;
            trigger.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    i18n::t(lang, Key::A11yShowSidebar),
                )
            });
            crate::a11y::describe(
                &trigger,
                &format!("Ctrl+B · {}", i18n::t(lang, Key::ShortcutToggleSidebar)),
            );
            if trigger.clicked() {
                self.sidebar_pinned = true;
                self.sidebar_hovered = true;
                ui.ctx().request_repaint();
            }
        }

        self.paint_panes(ui, art, pane_bounds);
        // Draw the floating actions in the foreground layer: the dock owns the
        // pane hit-test, and a same-layer overlay could lose a click that lands
        // on the boundary between the toolbar and the top-right pane. Position
        // the Area exactly over the toolbar so `layer_id_at` (which egui_dock
        // consults before focusing a pane) reports this foreground layer there.
        let toolbar = art.rect(split_toolbar_bounds(size));
        egui::Area::new(egui::Id::unique("main-view-actions"))
            .order(egui::Order::Foreground)
            .fixed_pos(toolbar.min)
            .show(&ctx, |ui| self.main_view_actions(ui, art, size));
        // Measure the area on its first frame even when closed, then keep its layout fixed
        // while the layer transform slides both its paint and hit targets together.
        if slide > 0. || egui::AreaState::load(&ctx, sidebar_id).is_none() {
            let order = egui::Order::Middle;
            let translation = Vec2::new((layout.left - SIDEBAR_WIDTH) * scale, 0.);
            ctx.set_transform_layer(
                egui::LayerId::new(order, sidebar_id),
                egui::emath::TSTransform::from_translation(translation),
            );
            egui::Area::new(sidebar_id)
                .order(order)
                .fixed_pos(sidebar_rect.min)
                .default_size(sidebar_rect.size())
                .constrain(false)
                .interactable(slide > 0.)
                .fade_in(false)
                .show(&ctx, |ui| {
                    ui.set_min_size(sidebar_rect.size());
                    ui.set_clip_rect(bounds.translate(-translation));
                    let opacity = 1. - (1. - slide).powi(2);
                    paint_edge_gradient(
                        ui.painter(),
                        art.rect([SIDEBAR_WIDTH, 0., SIDEBAR_SHADOW, size.y]),
                        Color32::from_black_alpha((90. * opacity).round() as u8),
                    );
                    ui.shrink_clip_rect(sidebar_rect);
                    ui.multiply_opacity(opacity);
                    art.round(ui, [0., 0., SIDEBAR_WIDTH, size.y], 0., art.colors.sidebar);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar_rect), |ui| {
                        self.sidebar(ui, art)
                    });
                });
        }
        #[cfg(target_arch = "wasm32")]
        egui::Area::new(Id::unique("web-sidebar-control"))
            .order(egui::Order::Foreground)
            .fixed_pos(art.at(12., 14.))
            .fade_in(false)
            .show(&ctx, |ui| {
                let sidebar =
                    art.flow_button(ui, "web-sidebar", "columns", 24., "展开或收起侧边栏");
                crate::a11y::toggle(&sidebar, "展开或收起侧边栏", self.sidebar_pinned);
                if sidebar.clicked() {
                    self.sidebar_pinned = !self.sidebar_pinned;
                    self.web_sidebar_dismissed = !self.sidebar_pinned;
                    if self.web_sidebar_dismissed {
                        self.sidebar_hovered = false;
                    }
                    ctx.request_repaint();
                }
            });
    }
}
