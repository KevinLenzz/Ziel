use eframe::egui::{self, Rect, Sense, Vec2, pos2};

use crate::Art;

const MAX_NEIGHBORS: usize = 5;
const STEP_SECONDS: f64 = 0.15;

#[derive(Default)]
pub(crate) struct MarkerRail {
    index: Option<usize>,
    from: f32,
    started_at: f64,
}

impl MarkerRail {
    fn sample(&self, now: f64) -> f32 {
        let remaining = (1. - (now - self.started_at) / STEP_SECONDS).clamp(0., 1.);
        self.from * remaining.powi(3) as f32
    }

    fn advance(&mut self, index: usize, now: f64) -> f32 {
        if self.index == Some(index) {
            return self.sample(now);
        }
        // Move at most one tooth on a large jump, rather than replaying skipped pairs.
        self.from = self.index.map_or(0., |previous| {
            let step = if index > previous { 1. } else { -1. };
            (self.sample(now) + step).clamp(-1., 1.)
        });
        self.index = Some(index);
        self.started_at = now;
        self.from
    }

    pub(crate) fn show(
        &mut self,
        ui: &mut egui::Ui,
        art: &Art<'_>,
        count: usize,
        active: usize,
    ) -> Option<usize> {
        let rect = ui.available_rect_before_wrap();
        let pitch = 14. * art.scale;
        let offset = self.advance(active, ui.input(|input| input.time));
        if offset.abs() > 0.001 {
            ui.ctx().request_repaint();
        }
        let radius = (((rect.height() / pitch - 1.) / 2.).floor() as usize).min(MAX_NEIGHBORS);
        let center = rect.center().y;
        let band = Rect::from_center_size(
            rect.center(),
            Vec2::new(rect.width(), (2 * radius + 1) as f32 * pitch),
        )
        .intersect(rect);
        let center_hit =
            slot(rect, center, if radius == 0 { pitch } else { pitch / 2. }).intersect(band);
        let mut pick = marker(ui, art, center_hit, center, active, 23., 1.);
        if radius == 0 {
            return pick;
        }

        let visible_slots = radius + 1;
        let first = active.saturating_sub(visible_slots);
        let last = (active + visible_slots).min(count - 1);
        for index in first..=last {
            if index == active {
                continue;
            }
            let relative = (index as isize - active as isize) as f32 + offset;
            let distance = relative.abs();
            // Accommodate the moving edge tooth, but keep the fixed center glyph clear.
            let alpha = 0.65
                * (1. - distance / (radius as f32 + 0.5)).max(0.)
                * ((distance - 0.25) / 0.75).clamp(0., 1.);
            if alpha <= 0. {
                continue;
            }
            let y = center + relative * pitch;
            let side = if relative < 0. {
                Rect::from_min_max(band.min, pos2(band.right(), center_hit.top()))
            } else {
                Rect::from_min_max(pos2(band.left(), center_hit.bottom()), band.max)
            };
            let hit = slot(rect, y, pitch).intersect(side);
            let pick_short = marker(ui, art, hit, y, index, 12., alpha);
            pick = pick_short.or(pick);
        }
        pick
    }
}

fn slot(rail: Rect, y: f32, pitch: f32) -> Rect {
    Rect::from_center_size(pos2(rail.center().x, y), Vec2::new(rail.width(), pitch))
}

fn marker(
    ui: &mut egui::Ui,
    art: &Art<'_>,
    hit: Rect,
    y: f32,
    index: usize,
    length: f32,
    alpha: f32,
) -> Option<usize> {
    let right = ui.max_rect().right() - 4. * art.scale;
    let width = length * art.scale;
    let glyph = Rect::from_center_size(
        pos2(right - width / 2., y),
        Vec2::new(width, 3. * art.scale),
    );
    ui.painter().with_clip_rect(ui.max_rect()).rect_filled(
        glyph,
        2,
        art.colors.ink.gamma_multiply(alpha),
    );
    if !hit.is_positive() {
        return None;
    }
    let response = ui.interact(
        hit,
        ui.scope_id().with(("pair-marker", index)),
        Sense::click(),
    );
    let label = format!("跳转到第 {} 对问答", index + 1);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if response.has_focus() {
        art.icon_outline(ui.painter(), hit, art.colors.ink);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
        .then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Palette;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ratchet_moves_one_slot_per_change_and_settles_in_both_directions() {
        let mut rail = MarkerRail::default();
        assert_eq!(rail.advance(10, 0.), 0.);
        assert_eq!(rail.advance(11, 1.), 1.);
        assert!((0. ..1.).contains(&rail.advance(11, 1. + STEP_SECONDS / 2.)));
        assert_eq!(rail.advance(11, 2.), 0.);
        assert_eq!(rail.advance(50_000, 3.), 1.);
        assert_eq!(rail.advance(10, 4.), -1.);
        assert!((-1. ..0.).contains(&rail.advance(10, 4. + STEP_SECONDS / 2.)));
        assert_eq!(rail.advance(10, 5.), 0.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn long_history_renders_only_centered_neighbors_with_fading_ends() {
        let ctx = egui::Context::default();
        let mut rail = MarkerRail::default();
        let textures = Default::default();
        let art = Art {
            origin: egui::Pos2::ZERO,
            scale: 1.,
            font_scale: 1.,
            colors: Palette::new(false),
            textures: &textures,
        };
        let mut render = |size, time, active| {
            let viewport = Rect::from_min_size(egui::Pos2::ZERO, size);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    rail.show(ui, &art, 100_000, active);
                },
            );
            output.textures_delta.clear();
            let mut bars: Vec<_> = output
                .shapes
                .into_iter()
                .filter_map(|shape| {
                    let egui::Shape::Rect(bar) = shape.shape else {
                        return None;
                    };
                    assert!(shape.clip_rect.contains_rect(bar.rect));
                    Some((bar.rect.center().y, bar.rect.width(), bar.fill.a()))
                })
                .collect();
            bars.sort_by(|a, b| a.0.total_cmp(&b.0));
            bars
        };
        let size = Vec2::new(34., 340.);
        let steady = render(size, 0., 40_000);
        assert_eq!(steady.len(), 11);
        assert_eq!(steady[5], (170., 23., 255));
        assert!(steady[..5].windows(2).all(|pair| pair[0].2 < pair[1].2));
        assert!(steady[6..].windows(2).all(|pair| pair[0].2 > pair[1].2));
        render(size, 1., 40_001);
        let moving = render(size, 1.04, 40_001);
        assert!(moving.len() <= 11);
        assert!(moving.contains(&(170., 23., 255)));
        assert!(
            moving
                .iter()
                .any(|&(y, width, _)| width == 12. && y > 184. && y < 198.)
        );
        assert_eq!(render(size, 2., 40_001), steady);
        let compact = render(Vec2::new(34., 100.), 3., 40_001);
        assert_eq!(compact.len(), 7);
        assert_eq!(compact[3], (50., 23., 255));
        render(size, 4., 99_999);
        assert!(render(size, 5., 99_999).iter().all(|bar| bar.0 <= 170.));
    }
}
