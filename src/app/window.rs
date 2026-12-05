use super::super::*;

impl WindowLayout {
    pub(crate) fn new(size: Vec2, sidebar_progress: f32, split_width: f32) -> Self {
        let left = SIDEBAR_WIDTH * sidebar_progress;
        Self {
            size,
            left,
            chat_right: size.x - split_width,
            top: 0.,
        }
    }

    pub(crate) fn in_pane(size: Vec2, left: f32, chat_right: f32, top: f32) -> Self {
        Self {
            size,
            left,
            chat_right,
            top,
        }
    }

    pub(crate) fn chat_width(self) -> f32 {
        self.chat_right - self.left
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resize_window(ui: &egui::Ui, bounds: Rect) {
    use egui::{CursorIcon, ResizeDirection as Edge};
    const GRIP: f32 = 5.;
    let ctx = ui.ctx();
    let Some((position, pressed)) = ctx.input(|i| {
        if i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false) {
            return None;
        }
        i.pointer
            .hover_pos()
            .map(|position| (position, i.pointer.primary_pressed()))
    }) else {
        return;
    };
    if !bounds.contains(position) {
        return;
    }
    let x = if position.x - bounds.left() < GRIP {
        -1
    } else if bounds.right() - position.x < GRIP {
        1
    } else {
        0
    };
    let y = if position.y - bounds.top() < GRIP {
        -1
    } else if bounds.bottom() - position.y < GRIP {
        1
    } else {
        0
    };
    let (direction, cursor) = match (x, y) {
        (-1, -1) => (Edge::NorthWest, CursorIcon::ResizeNwSe),
        (1, -1) => (Edge::NorthEast, CursorIcon::ResizeNeSw),
        (-1, 1) => (Edge::SouthWest, CursorIcon::ResizeNeSw),
        (1, 1) => (Edge::SouthEast, CursorIcon::ResizeNwSe),
        (-1, _) => (Edge::West, CursorIcon::ResizeHorizontal),
        (1, _) => (Edge::East, CursorIcon::ResizeHorizontal),
        (_, -1) => (Edge::North, CursorIcon::ResizeVertical),
        (_, 1) => (Edge::South, CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if pressed {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
    }
}

pub(crate) fn paint_focus_glow(painter: &egui::Painter, rect: Rect, depth: f32, color: Color32) {
    let depth = depth.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let band = |near: [Pos2; 2], far: [Pos2; 2]| {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(near[0], color);
        mesh.colored_vertex(far[0], Color32::TRANSPARENT);
        mesh.colored_vertex(far[1], Color32::TRANSPARENT);
        mesh.colored_vertex(near[1], color);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));
    };
    let h = Vec2::new(depth, 0.);
    let v = Vec2::new(0., depth);
    band(
        [rect.left_top(), rect.left_bottom()],
        [rect.left_top() + h, rect.left_bottom() + h],
    );
    band(
        [rect.right_top(), rect.right_bottom()],
        [rect.right_top() - h, rect.right_bottom() - h],
    );
    band(
        [rect.left_top(), rect.right_top()],
        [rect.left_top() + v, rect.right_top() + v],
    );
    band(
        [rect.left_bottom(), rect.right_bottom()],
        [rect.left_bottom() - v, rect.right_bottom() - v],
    );
}

pub(crate) fn paint_edge_gradient(painter: &egui::Painter, edge: Rect, near: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(edge.left_top(), near);
    mesh.colored_vertex(edge.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(edge.right_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(edge.left_bottom(), near);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
