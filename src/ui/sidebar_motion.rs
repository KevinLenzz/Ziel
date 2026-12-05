use std::time::Duration;

const HOVER_GRACE: f64 = 0.075;
const FREQUENCY: f64 = 26.;

#[derive(Default)]
pub(crate) struct SidebarMotion {
    position: f64,
    velocity: f64,
    open: bool,
    last_frame: Option<f64>,
    was_hovered: bool,
    hover_until: f64,
}

impl SidebarMotion {
    pub(crate) fn progress(&self) -> f32 {
        self.position as f32
    }

    pub(crate) fn update(&mut self, now: f64, hovered: bool, held_open: bool) -> Option<Duration> {
        let elapsed = self
            .last_frame
            .replace(now)
            .map_or(0., |last| (now - last).max(0.));
        self.step(elapsed);

        if self.was_hovered && !hovered && !held_open {
            self.hover_until = now + HOVER_GRACE;
        } else if hovered || held_open {
            self.hover_until = 0.;
        }
        self.was_hovered = hovered;
        self.open = hovered || held_open || now < self.hover_until;
        if self.position != f64::from(self.open) || self.velocity != 0. {
            Some(Duration::ZERO)
        } else if now < self.hover_until {
            Some(Duration::from_secs_f64(self.hover_until - now))
        } else {
            None
        }
    }

    fn step(&mut self, elapsed: f64) {
        let target = f64::from(self.open);
        // Closed-form critically damped spring: direction changes preserve momentum.
        let distance = self.position - target;
        let decay = (-FREQUENCY * elapsed).exp();
        let drift = (self.velocity + FREQUENCY * distance) * elapsed;
        self.position = (target + (distance + drift) * decay).clamp(0., 1.);
        self.velocity = (self.velocity - FREQUENCY * drift) * decay;
        if ((self.position - target).abs() < 0.0005 && self.velocity.abs() < 0.015) || elapsed >= 1.
        {
            self.position = target;
            self.velocity = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn slide_accelerates_then_eases_into_place_without_idle_repaints() {
        let mut motion = SidebarMotion::default();
        assert_eq!(motion.update(0., false, false), None);
        assert_eq!(motion.update(4., true, false), Some(Duration::ZERO));
        assert_eq!(motion.progress(), 0.);
        motion.update(4.01, true, false);
        let start = motion.progress();
        motion.update(4.02, true, false);
        assert!(motion.progress() - start > start);
        motion.update(4.16, true, false);
        assert!(motion.progress() > 0.9 && motion.progress() < 1.);
        assert_eq!(motion.update(4.5, true, false), None);
        assert_eq!(motion.progress(), 1.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn crossing_the_edge_briefly_does_not_collapse_the_sidebar() {
        let mut motion = SidebarMotion::default();
        motion.update(0., true, false);
        motion.update(0.5, true, false);
        let delay = motion.update(1., false, false).unwrap();
        assert!((0.07..0.08).contains(&delay.as_secs_f64()));
        assert_eq!(motion.update(1.05, true, false), None);
        assert_eq!(motion.progress(), 1.);
        assert!(motion.update(2., false, false).is_some());
        assert_eq!(motion.update(2.08, false, false), Some(Duration::ZERO));
        motion.update(2.12, false, false);
        assert!((0. ..1.).contains(&motion.progress()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn reversing_in_flight_preserves_position_and_velocity() {
        let mut motion = SidebarMotion::default();
        motion.update(0., false, true);
        motion.update(0.05, false, false);
        let halfway = motion.progress();
        assert!((0. ..1.).contains(&halfway));
        motion.update(0.051, false, false);
        assert!(motion.progress() > halfway);
        motion.update(0.12, false, false);
        assert!(motion.progress() < halfway);
        assert_eq!(motion.update(0.6, false, false), None);
        assert_eq!(motion.progress(), 0.);
    }
}
