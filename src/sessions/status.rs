use std::time::Duration;

use eframe::egui::{self, Color32, Rect, Stroke, Vec2};

use crate::Art;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failure,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TaskStatus {
    #[default]
    Idle,
    Queued,
    Working,
    WaitingForUser,
    Stopped,
    Completed {
        outcome: Outcome,
        seen: bool,
    },
}

impl TaskStatus {
    pub fn review(&mut self) {
        if let Self::Completed { seen, .. } = self {
            *seen = true;
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Idle => "无任务",
            Self::Queued => "排队中",
            Self::Working => "AI 正在工作",
            Self::WaitingForUser => "等待用户操作",
            Self::Stopped => "已停止",
            Self::Completed {
                outcome: Outcome::Success,
                seen: false,
            } => "成功 · 未查看",
            Self::Completed {
                outcome: Outcome::Success,
                seen: true,
            } => "成功 · 已查看",
            Self::Completed {
                outcome: Outcome::Failure,
                seen: false,
            } => "失败 · 未查看",
            Self::Completed {
                outcome: Outcome::Failure,
                seen: true,
            } => "失败 · 已查看",
        }
    }

    fn fill(self) -> Option<Color32> {
        Some(match self {
            Self::Idle | Self::Queued | Self::Stopped => return None,
            Self::Working => Color32::WHITE,
            Self::WaitingForUser => Color32::from_rgb(255, 182, 53),
            Self::Completed {
                outcome: Outcome::Success,
                seen: false,
            } => Color32::from_rgb(97, 255, 0),
            Self::Completed {
                outcome: Outcome::Success,
                seen: true,
            } => Color32::from_rgb(55, 146, 0),
            Self::Completed {
                outcome: Outcome::Failure,
                seen: false,
            } => Color32::from_rgb(255, 77, 77),
            Self::Completed {
                outcome: Outcome::Failure,
                seen: true,
            } => Color32::from_rgb(182, 0, 0),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LlmConnection {
    Disconnected,
    Reconnecting,
}

impl LlmConnection {
    fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "该会话未连接 LLM",
            Self::Reconnecting => "正在重连 LLM",
        }
    }
}

pub(crate) fn paint_task(painter: &egui::Painter, art: &Art<'_>, rect: Rect, status: TaskStatus) {
    match status {
        TaskStatus::Idle => {}
        TaskStatus::Queued => {
            painter.circle_stroke(
                rect.center(),
                8. * art.scale,
                Stroke::new(2. * art.scale, art.colors.muted),
            );
        }
        TaskStatus::Stopped => {
            painter.rect_filled(
                Rect::from_center_size(rect.center(), Vec2::splat(14. * art.scale)),
                art.radius(2.),
                art.colors.muted,
            );
        }
        _ => {
            if let Some(fill) = status.fill() {
                painter.circle(
                    rect.center(),
                    10. * art.scale,
                    fill,
                    Stroke::new(2. * art.scale, art.colors.ink),
                );
            }
        }
    }
}

pub(crate) fn paint_connection(
    painter: &egui::Painter,
    art: &Art<'_>,
    rect: Rect,
    status: LlmConnection,
) {
    if !rect.intersects(painter.clip_rect()) {
        return;
    }
    match status {
        LlmConnection::Disconnected => art.paint_icon(painter, "wifi-off", rect),
        LlmConnection::Reconnecting => {
            let ctx = painter.ctx();
            let angle = ctx.input(|i| (i.time.rem_euclid(1.) * std::f64::consts::TAU) as f32);
            let size = rect.size().min_elem() * crate::ICON_GLYPH_RATIO;
            let mut mesh = egui::Mesh::with_texture(art.textures["loader-circle"].id());
            mesh.add_rect_with_uv(
                Rect::from_center_size(rect.center(), Vec2::splat(size)),
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
            mesh.rotate(egui::emath::Rot2::from_angle(angle), rect.center());
            painter.add(egui::Shape::mesh(mesh));
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

pub(crate) fn tooltip(task: TaskStatus, connection: Option<LlmConnection>) -> String {
    match connection {
        Some(connection) => format!("{} · {}（本地演示）", task.label(), connection.label()),
        None => format!("{}（本地演示）", task.label()),
    }
}

pub(crate) fn demo_menu(
    ui: &mut egui::Ui,
    task: &mut TaskStatus,
    connection: &mut Option<LlmConnection>,
) {
    ui.label("仅预览，不调用模型或联网");
    ui.separator();
    for status in [
        TaskStatus::Idle,
        TaskStatus::Queued,
        TaskStatus::Working,
        TaskStatus::WaitingForUser,
        TaskStatus::Stopped,
        TaskStatus::Completed {
            outcome: Outcome::Success,
            seen: false,
        },
        TaskStatus::Completed {
            outcome: Outcome::Success,
            seen: true,
        },
        TaskStatus::Completed {
            outcome: Outcome::Failure,
            seen: false,
        },
        TaskStatus::Completed {
            outcome: Outcome::Failure,
            seen: true,
        },
    ] {
        if ui.selectable_value(task, status, status.label()).clicked() {
            ui.close();
        }
    }
    ui.separator();
    for status in [
        None,
        Some(LlmConnection::Disconnected),
        Some(LlmConnection::Reconnecting),
    ] {
        let label = status.map_or("不显示连接标记", LlmConnection::label);
        if ui.selectable_value(connection, status, label).clicked() {
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn task_shapes_and_connection_animation_are_independent() {
        let ctx = egui::Context::default();
        let textures = crate::load_art(&ctx, false);
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: crate::Palette::new(false),
            textures: &textures,
        };
        let rect = Rect::from_min_size(egui::pos2(20., 20.), Vec2::splat(24.));
        let connection_rect = rect.translate(Vec2::new(24., 0.));
        let render = |task, connection, time| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    paint_task(ui.painter(), &art, rect, task);
                    paint_connection(ui.painter(), &art, connection_rect, connection);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        let waiting = render(TaskStatus::WaitingForUser, LlmConnection::Disconnected, 0.);
        assert!(
            waiting
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Circle(dot)
            if dot.center == rect.center() && dot.fill == Color32::from_rgb(255, 182, 53)))
        );
        assert!(
            waiting
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Mesh(mesh)
            if mesh.texture_id == textures["wifi-off"].id()))
        );
        let stopped = render(TaskStatus::Stopped, LlmConnection::Disconnected, 0.1);
        assert!(
            stopped
                .iter()
                .any(|shape| matches!(&shape.shape, egui::Shape::Rect(square)
            if square.rect.center() == rect.center() && square.rect.size() == Vec2::splat(14.)
                && square.fill == art.colors.muted))
        );
        let queued =
            |time| {
                let shapes = render(TaskStatus::Queued, LlmConnection::Reconnecting, time);
                assert!(shapes.iter().any(
                    |shape| matches!(&shape.shape, egui::Shape::Circle(ring)
                if ring.center == rect.center() && ring.fill == Color32::TRANSPARENT
                    && ring.stroke.color == art.colors.muted)
                ));
                let mesh = shapes
                    .into_iter()
                    .find_map(|shape| match shape.shape {
                        egui::Shape::Mesh(mesh)
                            if mesh.texture_id == textures["loader-circle"].id() =>
                        {
                            Some(mesh)
                        }
                        _ => None,
                    })
                    .expect("reconnecting should render the Lucide loader");
                mesh.vertices[0].pos
            };
        assert_ne!(queued(0.25), queued(0.5));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn review_changes_only_unseen_results() {
        for outcome in [Outcome::Success, Outcome::Failure] {
            let mut task = TaskStatus::Completed {
                outcome,
                seen: false,
            };
            let unread = task.fill().unwrap();
            task.review();
            let seen = TaskStatus::Completed {
                outcome,
                seen: true,
            };
            assert_eq!(task, seen);
            assert!(task.fill().unwrap().g() < unread.g());
            task.review();
            assert_eq!(task, seen);
        }
        for status in [
            TaskStatus::Idle,
            TaskStatus::Queued,
            TaskStatus::Working,
            TaskStatus::WaitingForUser,
            TaskStatus::Stopped,
        ] {
            let mut task = status;
            task.review();
            assert_eq!(task, status);
        }
    }
}
