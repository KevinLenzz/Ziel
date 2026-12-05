use super::super::*;

/// Right-edge archive affordances shared by every swipeable sidebar row.
/// Returns `(handle, archive)` icon rectangles.
pub(crate) fn archive_slots(art: &Art<'_>, row: Rect) -> (Rect, Rect) {
    let icon_size = Vec2::splat(24. * art.scale);
    let archive = Rect::from_center_size(
        Pos2::new(row.right() - 17. * art.scale, row.center().y),
        icon_size,
    );
    let handle = Rect::from_center_size(
        Pos2::new(row.right() - 41. * art.scale, row.center().y),
        icon_size,
    );
    (handle, archive)
}

/// Detects a primary press inside `row` that has moved right far enough to
/// start an archive gesture. `can_start` prevents a second swipe while one is
/// already animating.
pub(crate) fn archive_drag_start(ui: &egui::Ui, row: Rect, can_start: bool) -> Option<Pos2> {
    if !can_start {
        return None;
    }
    let (origin, position, down) = ui.ctx().input(|input| {
        (
            input.pointer.press_origin(),
            input.pointer.interact_pos(),
            input.pointer.primary_down(),
        )
    });
    let (origin, position) = (origin?, position?);
    let delta = position - origin;
    (down && delta.x > 0. && delta.x >= delta.y.abs() && row.contains(origin)).then_some(origin)
}

/// Painter for a row during an archive swipe: extend the horizontal clip over
/// the conversation area and fade the row as it leaves the sidebar.
pub(crate) fn archive_row_painter(
    ui: &egui::Ui,
    row: Rect,
    offset: f32,
    opacity: f32,
    scale: f32,
) -> egui::Painter {
    let mut painter = ui.painter().with_clip_rect(row);
    if offset > 0. {
        let viewport = ui.ctx().viewport_rect();
        let viewport = ui
            .ctx()
            .layer_transform_from_global(ui.layer_id())
            .map_or(viewport, |transform| transform * viewport);
        let clip = painter.clip_rect();
        painter.set_clip_rect(Rect::from_min_max(
            clip.min,
            Pos2::new(
                row.translate(Vec2::new(offset * scale, 0.))
                    .right()
                    .min(viewport.right()),
                clip.bottom(),
            ),
        ));
    }
    painter.multiply_opacity(opacity);
    painter
}

pub(crate) fn workspace_session_row(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    session: &sessions::Session,
    conversation: &Conversation,
    active: bool,
    swipe: Option<&ArchiveSwipe>,
    can_start_swipe: bool,
) -> WorkspaceRowOutcome {
    let title = &session.title;
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(33.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let (handle_rect, archive_rect) = archive_slots(art, row);
    let response = ui
        .interact(
            frame,
            ui.scope_id()
                .with(("workspace-session", session.threads[0].id)),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::tree_item(
        &response,
        title,
        active,
        if session.node.is_some() { 3 } else { 2 },
        None,
        None,
    );
    let status_tip = session_status::tooltip(conversation.task_status, conversation.llm_connection);
    crate::a11y::describe(&response, &status_tip);
    let clicked = response.clicked();
    let response = response.on_hover_text(status_tip);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    let swipe_start = archive_drag_start(ui, row, can_start_swipe);
    let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let row_frame = frame.translate(shift);
    let hovered = response.hovered() || ui.rect_contains_pointer(row);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    if active {
        painter.rect_filled(row_frame, art.radius(5.), art.colors.paper);
    }
    art.sidebar_row_feedback(
        &painter,
        &response,
        row_frame,
        hovered || response.has_focus(),
        active || swiping,
    );
    if active || hovered || swiping {
        art.paint_icon(&painter, "chevrons-right", handle_rect.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }

    // The task dot stays in the same leading column as Chat rows so status circles
    // line up across groups; the connection icon moves ahead of the archive slots.
    session_status::paint_task(
        &painter,
        art,
        Rect::from_center_size(
            row_frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
            icon_size,
        ),
        conversation.task_status,
    );
    let mut title_frame = frame;
    title_frame.set_right(handle_rect.left());
    if session.worktree.is_some() {
        let badge = Rect::from_center_size(
            Pos2::new(title_frame.right() - icon_size.x / 2., frame.center().y),
            icon_size,
        );
        art.paint_icon(&painter, "git-branch", badge.translate(shift));
        title_frame.set_right(badge.left());
    }
    if let Some(connection) = conversation.llm_connection {
        let connection_rect = Rect::from_center_size(
            title_frame.right_center() - Vec2::new(14. * art.scale, 0.),
            icon_size,
        );
        title_frame.set_right(connection_rect.left());
        session_status::paint_connection(
            &painter,
            art,
            connection_rect.translate(shift),
            connection,
        );
    }
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_frame.translate(shift)),
        ui.make_persistent_id(("workspace-session-title", session.threads[0].id)),
        title_frame.translate(shift),
        title,
        hovered,
        time,
    );
    WorkspaceRowOutcome {
        clicked: clicked && !dragged,
        swipe_start,
    }
}

/// One structural node under a named workspace. Node rows share the session
/// rows' leading column and hover outline, but they are expandable group rows:
/// clicking the title toggles their sessions, the trailing plus creates a
/// session inside the node, and a Git badge marks repository nodes. A right
/// drag starts the same hierarchical archive gesture as workspace rows; child
/// sessions follow the node row's offset and fade.
pub(crate) fn node_row(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    node: &sessions::Node,
    open: &mut bool,
    lang: i18n::Lang,
    create_tip: &str,
    archive: NodeArchive<'_>,
) -> NodeRowOutcome {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(31.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let id = ui.scope_id().with(("sidebar-node", node.id));
    let (handle_rect, archive_rect) = archive_slots(art, row);
    // Keep the create button in the trailing control strip, left of the archive
    // handle so the two affordances never overlap.
    let create_rect = Rect::from_center_size(
        Pos2::new(handle_rect.left() - 14. * art.scale, row.center().y),
        icon_size,
    );
    let mut click_rect = frame;
    click_rect.set_right(create_rect.left());
    let response = ui
        .interact(click_rect, id.with("toggle"), Sense::click_and_drag())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::disclosure(ui, &response, &node.title, *open);
    crate::a11y::level(&response, 2);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    if (response.clicked() || crate::a11y::disclosure_toggle(ui, &response, *open)) && !dragged {
        *open = !*open;
    }
    let swipe_start = archive_drag_start(ui, row, archive.can_start);
    let (offset, opacity, swiping) = archive.swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let row_frame = frame.translate(shift);
    let hovered = response.hovered() || ui.rect_contains_pointer(row);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    art.sidebar_row_feedback(&painter, &response, row_frame, hovered, swiping);
    if hovered || swiping {
        art.paint_icon(&painter, "chevrons-right", handle_rect.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }
    art.paint_icon(
        &painter,
        if *open {
            "chevron-down"
        } else {
            "sidebar-collapsed-chevron"
        },
        Rect::from_center_size(
            row_frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.),
            icon_size,
        ),
    );
    let folder = node.folder.trim();
    let mut tip = format!("{}：{}", i18n::t(lang, Key::NodeFolder), folder);
    if node.repo {
        tip.push('\n');
        tip.push_str(i18n::t(lang, Key::NodeRepo));
    }
    let prompt = node.prompt.trim();
    if !prompt.is_empty() {
        tip.push_str("\n\n");
        tip.push_str(prompt);
    }
    crate::a11y::describe(&response, &tip);
    response.on_hover_text(tip);
    let create = ui
        .interact(create_rect, id.with("create"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(create_tip);
    create.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, create.enabled(), create_tip)
    });
    let mut right = create_rect.left() - 2. * art.scale;
    if node.repo {
        let badge = Rect::from_center_size(
            Pos2::new(right - icon_size.x / 2., frame.center().y),
            icon_size,
        );
        art.paint_icon(&painter, "git-branch", badge.translate(shift));
        right = badge.left();
    }
    let title = if folder.is_empty() || folder == "." {
        node.title.clone()
    } else {
        format!("{} · {folder}", node.title)
    };
    let mut title_frame = frame;
    title_frame.set_right(right);
    title_frame = title_frame.translate(shift);
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_frame),
        ui.make_persistent_id(("sidebar-node-title", node.id)),
        title_frame,
        &title,
        hovered,
        time,
    );
    art.icon_feedback(&painter, &create, create_rect.translate(shift));
    art.paint_icon(&painter, "plus-circle", create_rect.translate(shift));
    NodeRowOutcome {
        create: create.clicked() && !dragged,
        swipe_start,
    }
}

pub(crate) fn sidebar_header(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    name: &str,
    open: &mut bool,
    sort: Option<(&mut Sort, &str)>,
    tips: HeaderCreate<'_>,
    archive: Option<HeaderArchive<'_>>,
) -> HeaderAction {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), art.sidebar_row_height(29.)),
        Sense::hover(),
    );
    let frame = art.sidebar_row_frame(row);
    let icon_size = Vec2::splat(24. * art.scale);
    let slots = archive.as_ref().map(|_| archive_slots(art, row));
    let sort_rect = sort.as_ref().map(|_| {
        Rect::from_center_size(
            row.right_center() - Vec2::new(20. * art.scale, 0.),
            icon_size,
        )
    });
    let galley = ui.painter().layout_no_wrap(
        name.to_owned(),
        FontId::proportional(18. * art.font_scale),
        art.colors.ink,
    );
    let title_x = frame.left() + 34. * art.scale;
    let mut action_right = row.right() - 5. * art.scale;
    if let Some((handle, _)) = slots {
        action_right = handle.left() - 4. * art.scale;
    }
    if let Some(rect) = sort_rect {
        action_right = action_right.min(rect.left() - 4. * art.scale);
    }
    let node_rect = tips.node.map(|_| {
        Rect::from_min_size(
            Pos2::new(
                action_right - icon_size.x,
                row.center().y - icon_size.y / 2.,
            ),
            icon_size,
        )
    });
    let create_right = node_rect.map_or(action_right, |rect| rect.left() - 2. * art.scale);
    let create_left = (title_x + galley.size().x + 6. * art.scale).min(create_right - icon_size.x);
    let create_rect = Rect::from_min_size(
        Pos2::new(create_left, row.center().y - icon_size.y / 2.),
        icon_size,
    );
    let mut title_rect = row;
    title_rect.set_right(create_rect.left());
    let id = ui.scope_id().with(("sidebar-section", name));
    let toggle = ui
        .interact(title_rect, id.with("toggle"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::a11y::disclosure(ui, &toggle, name, *open);
    crate::a11y::level(&toggle, tips.level);
    let press_delta = ui.ctx().input(|input| {
        input
            .pointer
            .press_origin()
            .zip(input.pointer.interact_pos())
            .filter(|_| input.pointer.primary_down())
            .map(|(origin, position)| position - origin)
    });
    let dragged = press_delta.is_some_and(|delta| delta.x >= 1.);
    let swipe_start = archive
        .as_ref()
        .and_then(|archive| archive_drag_start(ui, row, archive.can_start));
    if (toggle.clicked() || crate::a11y::disclosure_toggle(ui, &toggle, *open)) && !dragged {
        *open = !*open;
    }
    let create = ui
        .interact(create_rect, id.with("create"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tips.session);
    create.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, create.enabled(), tips.session)
    });
    let node_create = tips.node.map(|tip| {
        let response = ui
            .interact(
                node_rect.unwrap_or(create_rect),
                id.with("create-node"),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), tip));
        response
    });
    let sort_button = if let (Some((sort, time)), Some(rect)) = (sort, sort_rect) {
        let response = ui
            .interact(rect, id.with("sort"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("排序");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "排序"));
        show_menu(&response, art.scale, |ui| {
            for (value, name) in [
                (Sort::Time, time),
                (Sort::Status, "状态"),
                (Sort::Language, "语言"),
            ] {
                if ui.selectable_value(sort, value, name).clicked() {
                    ui.close();
                }
            }
        });
        Some((rect, response))
    } else {
        None
    };
    let swipe = archive.as_ref().and_then(|archive| archive.swipe);
    let (offset, opacity, swiping) = swipe.map_or((0., 1., false), |swipe| {
        let (offset, opacity, _) = swipe.motion(ui.ctx().input(|input| input.time));
        (offset, opacity, true)
    });
    let shift = Vec2::new(offset * art.scale, 0.);
    let painter = archive_row_painter(ui, row, offset, opacity, art.scale);
    let hovered = ui.ctx().pointer_hover_pos().is_some() && ui.rect_contains_pointer(row);
    art.sidebar_row_feedback(
        &painter,
        &toggle,
        frame.translate(shift),
        hovered || toggle.has_focus(),
        swiping,
    );
    let icon = if *open {
        "chevron-down"
    } else {
        "sidebar-collapsed-chevron"
    };
    let leading_center =
        frame.left_center() + Vec2::new(SIDEBAR_ROW_LEADING_CENTER * art.scale, 0.) + shift;
    art.paint_icon(
        &painter,
        icon,
        Rect::from_center_size(leading_center, icon_size),
    );
    let time = ui.ctx().input(|input| input.time);
    art.sidebar_row_title_marquee(
        &painter.with_clip_rect(title_rect.translate(shift)),
        ui.make_persistent_id(("sidebar-header-title", name)),
        frame.translate(shift),
        name,
        hovered,
        time,
    );
    art.icon_feedback(&painter, &create, create_rect.translate(shift));
    art.paint_icon(&painter, "plus-circle", create_rect.translate(shift));
    if let (Some(rect), Some(response)) = (node_rect, &node_create) {
        art.icon_feedback(&painter, response, rect.translate(shift));
        art.paint_icon(&painter, "plus-circle", rect.translate(shift));
    }
    if let Some((rect, response)) = sort_button {
        art.icon_feedback(&painter, &response, rect.translate(shift));
        art.paint_icon(&painter, "sort", rect.translate(shift));
    }
    if let Some((handle, archive_rect)) = slots
        && (hovered || swiping)
    {
        art.paint_icon(&painter, "chevrons-right", handle.translate(shift));
        art.paint_icon(&painter, "archive", archive_rect.translate(shift));
    }
    HeaderAction {
        create: create.clicked() && !dragged,
        create_node: node_create.is_some_and(|response| response.clicked() && !dragged),
        swipe_start,
    }
}
