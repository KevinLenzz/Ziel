use eframe::egui::{self, Align, Color32, Rect, Vec2};

use super::{MessageStarts, PendingView};
use crate::{
    Art,
    i18n::{self, Key, Lang},
    icons,
    markdown::{self, MarkdownCaches},
    reasoning,
};

pub(crate) fn jump_icons(
    ctx: &egui::Context,
    dark: bool,
) -> [(&'static str, egui::TextureHandle); 3] {
    let [user, assistant, bottom] = if dark {
        [(110, 177, 255), (208, 165, 255), (91, 218, 167)]
    } else {
        [(21, 91, 186), (126, 48, 176), (11, 114, 79)]
    }
    .map(|(r, g, b)| Color32::from_rgb(r, g, b));
    [
        (
            "jump-question",
            icons::arrow_to(ctx, "jump-question", icons::Icon::UserRound, user),
        ),
        (
            "jump-answer",
            icons::arrow_to(ctx, "jump-answer", icons::Icon::Bot, assistant),
        ),
        (
            "jump-bottom",
            icons::texture(ctx, icons::Icon::ArrowDownToLine, bottom),
        ),
    ]
}

pub(crate) fn show_notices(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    lang: Lang,
    notices: &[crate::attachment_flow::ReplyNotice],
) {
    ui.add_space(4.);
    ui.vertical(|ui| {
        for notice in notices {
            ui.label(
                egui::RichText::new(format!("! {}", i18n::reply_notice(lang, notice)))
                    .font(egui::FontId::proportional(
                        crate::theme::Typography::default().small * art.font_scale,
                    ))
                    .color(ui.visuals().warn_fg_color),
            );
        }
    });
}

/// Paint the in-flight turn and return its actual message anchors plus the stop action.
/// The reply target is not available until there is text above the loader.
pub(super) fn show_pending(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    lang: Lang,
    pending: PendingView<'_>,
    caches: &mut MarkdownCaches<'_>,
) -> (MessageStarts, bool) {
    let mut starts = MessageStarts::default();
    let colors = art.colors;
    let font = egui::FontId::proportional(18. * art.font_scale);
    if pending.regenerates.is_none()
        && (!pending.question.is_empty() || !pending.attachments.is_empty())
    {
        starts.question = Some(ui.cursor().top());
        ui.with_layout(egui::Layout::right_to_left(Align::Min), |ui| {
            egui::Frame::NONE
                .fill(colors.sidebar)
                .stroke(egui::Stroke::new(2., colors.ink))
                .corner_radius(0)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() * 0.8);
                    ui.vertical(|ui| {
                        if !pending.question.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(pending.question)
                                        .font(font.clone())
                                        .color(colors.ink),
                                )
                                .wrap(),
                            );
                        }
                        if !pending.attachments.is_empty() {
                            ui.label(
                                egui::RichText::new(i18n::attachment_summary(
                                    lang,
                                    pending.attachments,
                                ))
                                .font(egui::FontId::proportional(
                                    crate::theme::Typography::default().small * art.font_scale,
                                ))
                                .color(colors.muted),
                            );
                        }
                    });
                });
        });
    }
    ui.add_space(12.);
    if let Some(reasoning) = pending.reasoning {
        reasoning::show(ui, art, lang, &reasoning.output, reasoning.active);
    }
    starts.answer = (!pending.progress.is_empty()).then(|| ui.cursor().top());
    let stop = ui
        .horizontal_top(|ui| {
            ui.add(art.widget_icon("message-circle"));
            ui.vertical(|ui| {
                if !pending.progress.is_empty() {
                    ui.scope(|ui| {
                        crate::roomy_style(ui.style_mut(), art.scale);
                        markdown::show_streaming(ui, art, lang, caches, pending.progress);
                    });
                }
                if !pending.notices.is_empty() {
                    show_notices(ui, art, lang, pending.notices);
                }
                let mut stop = false;
                ui.horizontal(|ui| {
                    let (rect, spinner) =
                        ui.allocate_exact_size(Vec2::splat(24. * art.scale), egui::Sense::hover());
                    crate::a11y::progress(&spinner, i18n::t(lang, Key::A11yGenerating));
                    let ctx = ui.ctx().clone();
                    let angle =
                        ctx.input(|i| (i.time.rem_euclid(1.) * std::f64::consts::TAU) as f32);
                    let size = rect.size().min_elem() * crate::ICON_GLYPH_RATIO;
                    let mut mesh = egui::Mesh::with_texture(art.textures["loader-circle"].id());
                    mesh.add_rect_with_uv(
                        Rect::from_center_size(rect.center(), Vec2::splat(size)),
                        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    mesh.rotate(egui::emath::Rot2::from_angle(angle), rect.center());
                    ui.painter().add(mesh);
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                    stop = ui.button("停止接收").clicked();
                });
                stop
            })
            .inner
        })
        .inner;
    (starts, stop)
}
