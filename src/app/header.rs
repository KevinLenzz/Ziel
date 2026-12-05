use super::super::*;

/// Logical bounds of the rounded background that hosts the two split buttons in
/// the top-right of the main view. The foreground Area's hit rect and the painted
/// background both come from here so they cannot drift apart.
pub(crate) fn split_toolbar_bounds(size: Vec2) -> [f32; 4] {
    [size.x - 61., 13., 47., 77.]
}

/// Bauhaus mark for the header band: a red circle, a blue square and a yellow
/// triangle followed by a short ink rule. Purely decorative, so it is painted
/// on its own non-interactive foreground layer: it never registers a widget and
/// never participates in hit testing.
pub(crate) fn paint_header_marks(ctx: &egui::Context, art: &Art<'_>) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("header-marks"),
    ));
    let scale = art.scale;
    let size = 16. * scale;
    let center_y = art.at(0., 21.).y;
    // Clear of the window controls, which occupy the left of the band.
    let x = art.at(168., 0.).x;
    let gap = 26. * scale;
    painter.circle_filled(Pos2::new(x, center_y), size / 2., art.colors.accent);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(x + gap, center_y), Vec2::splat(size * 0.86)),
        0,
        art.colors.accent_secondary,
    );
    let apex = Pos2::new(x + gap * 2., center_y - size / 2.);
    let base_left = Pos2::new(x + gap * 2. - size / 2., center_y + size / 2.);
    let base_right = Pos2::new(x + gap * 2. + size / 2., center_y + size / 2.);
    painter.add(egui::Shape::convex_polygon(
        vec![apex, base_right, base_left],
        art.colors.accent_tertiary,
        Stroke::NONE,
    ));
    let rule_left = x + gap * 2. + 22. * scale;
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(rule_left, center_y - scale),
            Pos2::new(rule_left + 64. * scale, center_y + scale),
        ),
        0,
        art.colors.ink,
    );
}

/// Display title for a pane view. Shared by the dock tab bar and the browser's
/// lightweight ARIA tree so both name a tab identically.
pub(crate) fn pane_content_title(harness: &Harness, content: &PaneContent) -> String {
    let lang = harness.book.language;
    match content {
        PaneContent::Markdown(path) | PaneContent::Editor(path) => {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                return name.to_owned();
            }
        }
        PaneContent::AdapterScript(script) => {
            if let Some(name) = script.title(&harness.book) {
                return name;
            }
        }
        PaneContent::PromptEditor(prompt) => return prompt.title(lang).to_owned(),
        _ => {}
    }
    let key = match content {
        PaneContent::Conversation => Key::ViewConversation,
        PaneContent::Diff => Key::ViewDiff,
        PaneContent::Usage => Key::ViewUsage,
        PaneContent::Terminal => Key::ViewTerminal,
        PaneContent::Files => Key::ViewFiles,
        PaneContent::Browser => Key::ViewBrowser,
        PaneContent::Markdown(_) => Key::ViewMarkdown,
        PaneContent::Editor(_) | PaneContent::AdapterScript(_) | PaneContent::PromptEditor(_) => {
            Key::ViewEditor
        }
        PaneContent::WebGuide => Key::WebAdapterGuide,
        PaneContent::VoiceGuide => Key::VoiceAdapterGuide,
        PaneContent::ImageGuide => Key::ImageAdapterGuide,
        PaneContent::DocGuide => Key::DocAdapterGuide,
    };
    i18n::t(lang, key).to_owned()
}

/// App palette mapped onto egui_dock's tab bar, separator and body styling.
pub(crate) fn dock_style(ui: &egui::Ui, art: &Art<'_>) -> DockStyle {
    let mut style = DockStyle::from_egui(ui.style().as_ref());
    style.dock_area_padding = Some(egui::Margin::same(0));
    style.main_surface_border_stroke = Stroke::NONE;
    style.separator.width = 6. * art.scale;
    // Keep a pane from being dragged below the same minimum the split check uses.
    style.separator.extra = panes::MIN_PANE * art.scale;
    style.separator.color_idle = art.colors.divider;
    style.separator.color_hovered = art.colors.ink;
    style.separator.color_dragged = art.colors.ink;
    style.tab_bar.height = art.tab_bar_height();
    // A separate overflow scrollbar shifts the pane body down as soon as a
    // title stops fitting. Scrolling over the tab row still reveals hidden tabs.
    style.tab_bar.show_scroll_bar_on_overflow = false;
    // Keep the leftmost tab's rounded stroke off the window edge; the pane body
    // itself stays full-bleed.
    style.tab_bar.inner_margin = egui::Margin::symmetric((4. * art.scale).round() as i8, 0);
    style.tab_bar.bg_fill = art.colors.paper;
    style.tab.tab_body.bg_fill = art.colors.paper;
    style.tab.tab_body.inner_margin = egui::Margin::same(0);
    style.tab.active.bg_fill = art.colors.paper;
    style.tab.hovered.bg_fill = art.colors.sidebar;
    style.tab.inactive.bg_fill = Color32::TRANSPARENT;
    style.tab.active.text_color = art.colors.ink;
    style.tab.hovered.text_color = art.colors.ink;
    style.tab.inactive.text_color = art.colors.muted;
    style.buttons.close_tab_color = art.colors.muted;
    style.buttons.close_tab_active_color = art.colors.ink;
    style.buttons.close_tab_bg_fill = Color32::TRANSPARENT;
    style
}
