//! Simple notifications library for egui.

#![warn(missing_docs)]

mod toast;
pub use toast::*;
mod anchor;
pub use anchor::*;

#[doc(hidden)]
pub use egui::__run_test_ctx;
use egui::text::TextWrapping;
use egui::{
    Align, Color32, Context, CornerRadius, CursorIcon, FontId, FontSelection, Id, LayerId, Order,
    Rect, Role, Sense, Shadow, Stroke, StrokeKind, TextWrapMode, TextureId, Ui, UiBuilder, Vec2,
    WidgetInfo, WidgetText, pos2, vec2,
};

pub(crate) const TOAST_WIDTH: f32 = 180.;
pub(crate) const TOAST_HEIGHT: f32 = 34.;

/// Image and tint supplied by the host instead of using the font's emoji fallback.
pub type ToastIcon = (TextureId, Color32);

/// Main notifications collector.
/// # Usage
/// Create [`Toasts`] once and call [`Toasts::show`] in every frame.
/// ```
/// # use std::time::Duration;
/// use egui_notify::{ToastIcon, Toasts};
///
/// fn draw(ctx: &egui::Context, toasts: &mut Toasts, close: ToastIcon) {
///     toasts.show(ctx, |_| None, close);
/// }
///
/// let mut toasts = Toasts::default();
/// toasts.info("Hello, World!").duration(Duration::from_secs(5));
/// ```
pub struct Toasts {
    toasts: Vec<Toast>,
    anchor: Anchor,
    margin: Vec2,
    spacing: f32,
    padding: Vec2,
    max_width: f32,
    reverse: bool,
    speed: f32,
    font: Option<FontId>,
    shadow: Option<Shadow>,
    next_id: u64,
}

impl Toasts {
    /// Creates new [`Toasts`] instance.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            anchor: Anchor::TopRight,
            margin: vec2(8., 8.),
            toasts: vec![],
            spacing: 8.,
            padding: vec2(10., 10.),
            max_width: f32::INFINITY,
            next_id: 0,
            speed: 4.,
            reverse: false,
            font: None,
            shadow: None,
        }
    }

    /// Adds new toast to the collection.
    /// By default adds toast at the end of the list, can be changed with `self.reverse`.
    #[allow(clippy::unwrap_used)] // We know that the index is valid
    pub fn add(&mut self, mut toast: Toast) -> &mut Toast {
        // A toast keeps its hit target even when earlier queue entries expire.
        toast.id = self.next_id;
        self.next_id += 1;
        if self.reverse {
            self.toasts.insert(0, toast);
            return self.toasts.get_mut(0).unwrap();
        }
        self.toasts.push(toast);
        let l = self.toasts.len() - 1;
        self.toasts.get_mut(l).unwrap()
    }

    /// Dismisses the oldest toast
    pub fn dismiss_oldest_toast(&mut self) {
        if let Some(toast) = self.toasts.get_mut(0) {
            toast.dismiss();
        }
    }

    /// Dismisses the most recent toast
    pub fn dismiss_latest_toast(&mut self) {
        if let Some(toast) = self.toasts.last_mut() {
            toast.dismiss();
        }
    }

    /// Dismisses all toasts
    pub fn dismiss_all_toasts(&mut self) {
        for toast in &mut self.toasts {
            toast.dismiss();
        }
    }

    /// Returns the number of toast items.
    pub fn len(&self) -> usize {
        self.toasts.len()
    }

    /// Returns `true` if there are no toast items.
    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    /// Shortcut for adding a toast with info `success`.
    pub fn success(&mut self, caption: impl Into<WidgetText>) -> &mut Toast {
        self.add(Toast::success(caption))
    }

    /// Shortcut for adding a toast with info `level`.
    pub fn info(&mut self, caption: impl Into<WidgetText>) -> &mut Toast {
        self.add(Toast::info(caption))
    }

    /// Shortcut for adding a toast with warning `level`.
    pub fn warning(&mut self, caption: impl Into<WidgetText>) -> &mut Toast {
        self.add(Toast::warning(caption))
    }

    /// Shortcut for adding a toast with error `level`.
    pub fn error(&mut self, caption: impl Into<WidgetText>) -> &mut Toast {
        self.add(Toast::error(caption))
    }

    /// Shortcut for adding a toast with no level.
    pub fn basic(&mut self, caption: impl Into<WidgetText>) -> &mut Toast {
        self.add(Toast::basic(caption))
    }

    /// Should toasts be added in reverse order?
    pub const fn reverse(mut self, reverse: bool) -> Self {
        self.reverse = reverse;
        self
    }

    /// Where toasts should appear.
    pub const fn with_anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Sets spacing between adjacent toasts.
    pub const fn with_spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// Margin or distance from screen to toasts' bounding boxes
    pub const fn with_margin(mut self, margin: Vec2) -> Self {
        self.margin = margin;
        self
    }

    /// Enables the use of a shadow for toasts.
    pub const fn with_shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = Some(shadow);
        self
    }

    /// Limits each toast's width in points. The viewport can constrain it further.
    pub const fn with_max_width(mut self, max_width: f32) -> Self {
        self.max_width = max_width;
        self
    }

    /// Padding or distance from toasts' bounding boxes to inner contents.
    pub const fn with_padding(mut self, padding: Vec2) -> Self {
        self.padding = padding;
        self
    }

    /// Changes the default font used for all toasts.
    pub fn with_default_font(mut self, font: FontId) -> Self {
        self.font = Some(font);
        self
    }
}

impl Toasts {
    /// Displays the queue using the host's theme-aware textures. The host owns
    /// the texture handles and supplies IDs on every frame, so themes can change
    /// without leaving stale textures in queued notifications.
    /// Returns the id of an action button clicked in this frame, if any.
    pub fn show(
        &mut self,
        ctx: &Context,
        level_icon: impl Fn(&ToastLevel) -> Option<ToastIcon>,
        close_icon: ToastIcon,
    ) -> Option<u32> {
        if self.toasts.is_empty() {
            return None;
        }
        let Self {
            anchor,
            margin,
            spacing,
            padding,
            max_width,
            toasts,
            speed,
            ..
        } = self;

        let viewport = ctx.content_rect();
        let mut pos =
            anchor.screen_corner(viewport.size().to_pos2(), *margin) + viewport.min.to_vec2();
        let layer = LayerId::new(Order::Foreground, Id::unique("egui-notify"));
        ctx.move_to_top(layer);
        // Paint and hit-test on the same layer. Register only the toast rectangles,
        // not one large interaction covering the gaps or the rest of the viewport.
        let ui = Ui::new(
            ctx.clone(),
            layer.id,
            UiBuilder::new().layer_id(layer).max_rect(viewport),
        );
        let p = ui.painter();
        let max_width = max_width.min(viewport.width() - 2. * margin.x);
        let style = ctx.global_style();
        let font = self
            .font
            .clone()
            .unwrap_or_else(|| FontSelection::Default.resolve(&style));
        let row_height =
            ctx.fonts_mut(|f| f.row_height(&font)) + style.spacing.extra_text_line_spacing;

        let visuals = ctx.global_style().visuals.widgets.noninteractive;
        let mut update = false;
        let mut clicked_action = None;

        toasts.retain_mut(|toast| {
            // Start disappearing expired toasts
            if let Some((_initial_d, current_d)) = toast.duration {
                if current_d <= 0. {
                    toast.state = ToastState::Disappear;
                }
            }

            let rounding = CornerRadius::same(4);

            let level_icon = level_icon(&toast.level);
            let icon_size = font.size;
            let icon_width_padded = level_icon.map_or(0., |_| icon_size + padding.x);
            let cross_width_padded = if toast.closable {
                icon_size + padding.x
            } else {
                0.
            };
            let icon_height = if level_icon.is_some() || toast.closable {
                icon_size
            } else {
                0.
            };

            let chrome_width = padding
                .x
                .mul_add(2., icon_width_padded + cross_width_padded);
            let mut wrap = TextWrapping::from_wrap_mode_and_width(
                TextWrapMode::Wrap,
                (max_width - chrome_width).max(1.),
            );
            // Service errors can contain whole HTTP bodies. Keep toasts transient
            // and bounded even on very short viewports; layout must update on resize.
            wrap.max_rows = (((viewport.height() - 2. * (margin.y + padding.y)) / row_height)
                .floor() as usize)
                .clamp(1, 5);
            let caption_galley = toast.caption.clone().into_galley_impl(
                ctx,
                &style,
                wrap,
                FontSelection::FontId(font.clone()),
                Align::LEFT,
            );
            let (caption_width, caption_height) =
                (caption_galley.rect.width(), caption_galley.rect.height());
            let action_galley = toast.action.as_ref().map(|action| {
                WidgetText::from(action.label.as_str()).into_galley_impl(
                    ctx,
                    &style,
                    TextWrapping::from_wrap_mode_and_width(TextWrapMode::Extend, f32::INFINITY),
                    FontSelection::FontId(font.clone()),
                    Align::LEFT,
                )
            });
            let action_padding = vec2(8., 4.);
            let action_button =
                action_galley.map(|galley| (galley.rect.size() + action_padding * 2., galley));
            let action_gap = if action_button.is_some() { 6. } else { 0. };
            let action_height = action_button.as_ref().map_or(0., |(size, _)| size.y);
            let first_row_height = icon_height.max(caption_height);
            toast.width = (chrome_width + caption_width).max(
                action_button
                    .as_ref()
                    .map_or(0., |(size, _)| padding.x * 2. + size.x),
            );
            toast.height = padding
                .y
                .mul_add(2., first_row_height + action_gap + action_height);

            // Measure before anchoring so wrapping never leaves one frame's geometry
            // (including the close target and following toast) in the old viewport.
            let anim_offset = toast.width * (1. - ease_in_cubic(toast.value));
            let rect =
                toast.calc_anchored_rect(pos + vec2(anim_offset * anchor.anim_side(), 0.), *anchor);
            if let Some((_, d)) = toast.duration.as_mut()
                && toast.state.idling()
                && ctx
                    .input(|i| i.pointer.hover_pos())
                    .is_none_or(|pos| !rect.contains(pos))
            {
                *d -= ctx.input(|i| i.stable_dt);
                update = true;
            }

            let id = layer.id.with(toast.id);
            if rect.intersect(viewport).is_positive() {
                ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
            }

            // Draw shadow
            if let Some(shadow) = self.shadow {
                let s = shadow.as_shape(rect, rounding);
                p.add(s);
            }

            // Draw background
            p.rect_filled(rect, rounding, visuals.bg_fill);

            let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
            let first_row_center = rect.top() + padding.y + first_row_height / 2.;
            let icon_rect = |left| {
                Rect::from_min_size(
                    pos2(left, first_row_center - icon_size / 2.),
                    Vec2::splat(icon_size),
                )
            };
            if let Some((texture, tint)) = level_icon {
                p.image(texture, icon_rect(rect.left() + padding.x), uv, tint);
            }

            p.galley(
                pos2(
                    rect.left() + padding.x + icon_width_padded,
                    first_row_center - caption_height / 2.,
                ),
                caption_galley,
                visuals.fg_stroke.color,
            );

            if let Some((size, galley)) = action_button {
                let action_rect = Rect::from_min_size(
                    pos2(
                        rect.left() + padding.x,
                        rect.top() + padding.y + first_row_height + action_gap,
                    ),
                    size,
                );
                let response = ui
                    .interact(action_rect, id.with("action"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let widgets = &style.visuals.widgets;
                let button_visuals = if response.is_pointer_button_down_on() {
                    &widgets.active
                } else if response.hovered() {
                    &widgets.hovered
                } else {
                    &widgets.inactive
                };
                p.rect_filled(action_rect, rounding, button_visuals.bg_fill);
                p.rect_stroke(
                    action_rect,
                    rounding,
                    button_visuals.bg_stroke,
                    StrokeKind::Inside,
                );
                p.galley(
                    action_rect.center() - galley.rect.size() / 2.,
                    galley,
                    button_visuals.fg_stroke.color,
                );
                if let Some(action) = &toast.action {
                    response.widget_info(|| {
                        WidgetInfo::labeled(Role::Button, response.enabled(), &action.label)
                    });
                    if response.clicked() {
                        clicked_action = Some(action.id);
                    }
                }
            }

            if toast.closable {
                let screen_cross = icon_rect(rect.right() - padding.x - icon_size);
                p.image(close_icon.0, screen_cross, uv, close_icon.1);
                let close_rect = screen_cross.expand(3.).intersect(rect);
                if close_rect.intersect(viewport).is_positive()
                    && ui
                        .interact(close_rect, id.with("close"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                {
                    toast.dismiss();
                }
            }

            // Draw duration
            if toast.show_progress_bar {
                if let Some((initial, current)) = toast.duration {
                    if !toast.state.disappearing() {
                        // Keep the progress strip inside the same hit rectangle
                        // as the notification, including its bottommost pixels.
                        let y = rect.bottom() - 2.;
                        let right = rect.right() - (1. - (current / initial)) * toast.width;
                        p.line_segment(
                            [pos2(rect.left(), y), pos2(right, y)],
                            Stroke::new(4., visuals.fg_stroke.color),
                        );
                    }
                }
            }

            toast.adjust_next_pos(&mut pos, *anchor, *spacing);

            // Animations
            if toast.state.appearing() {
                update = true;
                toast.value += ctx.input(|i| i.stable_dt) * (*speed);

                if toast.value >= 1. {
                    toast.value = 1.;
                    toast.state = ToastState::Idle;
                }
            } else if toast.state.disappearing() {
                update = true;
                toast.value -= ctx.input(|i| i.stable_dt) * (*speed);

                if toast.value <= 0. {
                    toast.state = ToastState::Disappeared;
                }
            }

            // Remove disappeared toasts
            !toast.state.disappeared()
        });

        if update {
            ctx.request_repaint();
        }
        clicked_action
    }
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new()
    }
}

fn ease_in_cubic(x: f32) -> f32 {
    1. - (1. - x).powi(3)
}
