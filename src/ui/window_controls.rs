use eframe::egui::{
    self, CursorIcon, Event, Id, PointerButton, Pos2, Sense, Vec2, ViewportCommand,
};

use crate::Art;

#[derive(Default)]
pub(crate) struct WindowControls {
    handed_off_press: Option<Pos2>,
}

/// Icon and tooltip for the maximize/restore button. Kept separate so the
/// state switch is testable without a real viewport; the icon changes to the
/// overlapping-squares restore glyph once the window is maximized.
fn maximize_control(maximized: bool) -> (&'static str, &'static str) {
    if maximized {
        ("window-restore", "还原窗口")
    } else {
        ("window", "最大化")
    }
}

impl WindowControls {
    pub(crate) fn show(&mut self, ctx: &egui::Context, art: &Art<'_>) {
        egui::Area::new(Id::unique("window-controls"))
            .order(egui::Order::Foreground)
            .fixed_pos(art.at(12., 14.))
            .sense(Sense::hover())
            .fade_in(false)
            .show(ctx, |ui| self.row(ui, art));
    }

    fn row(&mut self, ui: &mut egui::Ui, art: &Art<'_>) {
        const SIZE: f32 = 24.;
        ui.horizontal(|ui| {
            let ctx = ui.ctx().clone();
            ui.spacing_mut().item_spacing.x = 12. * art.scale;
            if art
                .flow_button(ui, "min", "minus", SIZE, "最小化")
                .clicked()
            {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
            let (icon, tip) = maximize_control(maximized);
            if art.flow_button(ui, "max", icon, SIZE, tip).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            }
            if art
                .flow_button(ui, "close", "x", SIZE, "关闭窗口")
                .clicked()
            {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            let tip = "按住鼠标左键拖动窗口";
            let (rect, handle) = ui
                .push_id("window-move", |ui| {
                    ui.allocate_exact_size(Vec2::splat(SIZE * art.scale), Sense::drag())
                })
                .inner;
            art.icon_feedback(ui.painter(), &handle, rect);
            art.paint_icon(ui.painter(), "window-move", rect);
            handle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            if handle.drag_started_by(PointerButton::Primary)
                && let Some(press) = ctx.input(|input| input.pointer.press_origin())
                && rect.contains(press)
            {
                self.handed_off_press = Some(press);
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                // Native window managers may consume the release, so stop egui's drag now
                // and release its pointer state before it handles any subsequent input.
                ctx.stop_dragging();
                ctx.request_repaint();
            }
            handle.on_hover_cursor(CursorIcon::Grab).on_hover_text(tip);
        });
    }

    pub(crate) fn reconcile_input(&mut self, raw: &mut egui::RawInput) {
        let Some(pos) = self.handed_off_press.take() else {
            return;
        };
        let first_primary = raw.events.iter().find_map(|event| match event {
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed,
                ..
            } => Some(*pressed),
            _ => None,
        });
        if first_primary != Some(false) {
            raw.events.insert(
                0,
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Palette, load_art};
    use egui::{Modifiers, Rect, ViewportId, pos2, vec2};

    fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn maximize_control_switches_to_a_restore_icon_when_maximized() {
        assert_eq!(maximize_control(false).0, "window");
        assert_eq!(maximize_control(true).0, "window-restore");
    }

    #[test]
    fn native_handoff_keeps_an_existing_release_and_precedes_a_new_press() {
        let pos = pos2(132., 25.);
        let mut controls = WindowControls {
            handed_off_press: Some(pos),
        };
        let mut input = egui::RawInput {
            events: vec![button(pos, PointerButton::Primary, false)],
            ..Default::default()
        };
        controls.reconcile_input(&mut input);
        assert_eq!(input.events, [button(pos, PointerButton::Primary, false)]);
        controls.reconcile_input(&mut input);
        assert_eq!(input.events.len(), 1);

        controls.handed_off_press = Some(pos);
        let next = pos2(50., 26.);
        input.events = vec![button(next, PointerButton::Primary, true)];
        controls.reconcile_input(&mut input);
        assert_eq!(
            input.events,
            [
                button(pos, PointerButton::Primary, false),
                button(next, PointerButton::Primary, true)
            ]
        );
    }

    #[test]
    fn only_the_handle_starts_a_window_drag_and_a_swallowed_release_cannot_block_the_next_button() {
        let ctx = egui::Context::default();
        let textures = load_art(&ctx, false);
        let art = Art {
            origin: Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut controls = WindowControls::default();
        let mut frame = |events| {
            let mut raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(650., 435.))),
                events,
                ..Default::default()
            };
            controls.reconcile_input(&mut raw);
            let mut output = ctx.run_ui(raw, |ui| controls.show(ui.ctx(), &art));
            output.textures_delta.clear();
            let maximize_highlighted = output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(outline)
                    if outline.rect.center().distance(pos2(60., 26.)) < 1.
                        && outline.stroke.color == art.colors.ink)
            });
            (
                output
                    .viewport_output
                    .remove(&ViewportId::ROOT)
                    .unwrap()
                    .commands,
                maximize_highlighted,
            )
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        let blank = pos2(220., 22.);
        let handle = pos2(132., 26.);
        assert!(
            !frame(vec![
                Event::PointerMoved(blank),
                button(blank, PointerButton::Primary, true)
            ])
            .0
            .contains(&ViewportCommand::StartDrag)
        );
        frame(vec![button(blank, PointerButton::Primary, false)]);
        assert!(
            !frame(vec![
                Event::PointerMoved(handle),
                button(handle, PointerButton::Secondary, true)
            ])
            .0
            .contains(&ViewportCommand::StartDrag)
        );
        frame(vec![button(handle, PointerButton::Secondary, false)]);
        let drag = frame(vec![button(handle, PointerButton::Primary, true)]);
        assert_eq!(
            drag.0
                .iter()
                .filter(|command| **command == ViewportCommand::StartDrag)
                .count(),
            1
        );

        // The host takes the release; no release event reaches the application.
        let maximize = pos2(60., 26.);
        let (after_drag, maximize_highlighted) = frame(vec![Event::PointerMoved(maximize)]);
        assert!(maximize_highlighted);
        assert!(!ctx.input(|input| input.pointer.primary_down()));
        assert!(ctx.dragged_id().is_none());
        assert!(!after_drag.contains(&ViewportCommand::Maximized(true)));
        frame(vec![button(maximize, PointerButton::Primary, true)]);
        assert!(
            frame(vec![button(maximize, PointerButton::Primary, false)])
                .0
                .contains(&ViewportCommand::Maximized(true))
        );
    }
}
