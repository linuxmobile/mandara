//! Gesture state belongs to one scrubber view, including its latest layout
//! and its seek glide spring.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use gpui::{Bounds, Pixels};
use mandara_core::{FrameClock, SpringConfig, SpringValue, spring::MotionProfile};

/// Stiffness of the seek glide (the house glide progress bars use, see
/// `components::progress::glided`): critically damped, so the wave
/// extends to each new position without overshoot.
const GLIDE_STIFFNESS: f32 = 140.0;

/// One scrubber's glide spring, its frame clock and whether the target
/// has been seen (the first sight snaps, like a bar opening).
struct GlideState {
    spring: SpringValue<f32>,
    clock: FrameClock,
    seen: bool,
}

impl Default for GlideState {
    fn default() -> Self {
        Self { spring: SpringValue::new(0.0, SpringConfig::critical(GLIDE_STIFFNESS)), clock: FrameClock::new(), seen: false }
    }
}

/// Shared by a view's current and previous event handlers across redraws.
/// Panel and sidebar instances keep separate geometry and drag previews.
#[derive(Default)]
pub(super) struct ScrubState {
    pub drag: Cell<Option<f32>>,
    pub bounds: Cell<Bounds<Pixels>>,
    glide: RefCell<GlideState>,
}

impl ScrubState {
    /// Maps pointer input through the latest painted track, clamped at its ends.
    pub fn fraction(&self, x: Pixels) -> f32 {
        let bounds = self.bounds.get();
        ((f32::from(x) - f32::from(bounds.origin.x)) / f32::from(bounds.size.width).max(1.0))
            .clamp(0.0, 1.0)
    }

    /// The seek position to draw for `target`, gliding toward it on
    /// frames (`profile` the motion profile: reduced motion is instant):
    /// the shown fraction and whether it still moves, so the caller
    /// keeps frames coming only while the glide runs.
    pub fn glide(&self, target: f32, now: Instant, profile: &MotionProfile) -> (f32, bool) {
        let target = if target.is_finite() { target.clamp(0.0, 1.0) } else { 0.0 };
        let mut g = self.glide.borrow_mut();
        if !g.seen {
            g.spring.snap_to(target);
            g.seen = true;
        }
        g.spring.set_target(target);
        let dt = g.clock.tick(now);
        let moving = g.spring.step_in(dt, profile);
        if !moving {
            g.clock.idle();
        }
        (g.spring.value().clamp(0.0, 1.0), moving)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::time::Duration;

    use gpui::{point, px, size};

    use super::*;

    #[test]
    fn handlers_follow_relayout_without_sharing_other_surfaces() {
        let panel = Rc::new(ScrubState::default());
        let handler = panel.clone();
        let sidebar = ScrubState::default();
        panel.bounds.set(Bounds {
            origin: point(px(10.0), px(0.0)),
            size: size(px(100.0), px(10.0)),
        });
        assert_eq!(handler.fraction(px(35.0)), 0.25);
        handler.drag.set(Some(0.25));
        panel.bounds.set(Bounds {
            origin: point(px(20.0), px(0.0)),
            size: size(px(50.0), px(10.0)),
        });
        assert_eq!(handler.fraction(px(35.0)), 0.3);
        assert_eq!(handler.fraction(px(-10.0)), 0.0);
        assert_eq!(handler.fraction(px(100.0)), 1.0);
        assert_eq!(panel.drag.take(), Some(0.25));
        assert!(handler.drag.get().is_none());
        assert!(sidebar.drag.get().is_none());
        assert_eq!(sidebar.bounds.get(), Bounds::default());
        panel.bounds.set(Bounds::default());
        assert_eq!(
            handler.fraction(px(0.5)),
            0.5,
            "an unpainted track cannot divide by zero"
        );
    }

    /// The seek snaps on first sight, glides to each new target on
    /// frames, and is instant under reduced motion.
    #[test]
    fn the_seek_glides_snaps_first_and_is_instant_when_reduced() {
        let state = ScrubState::default();
        let profile = MotionProfile::default();
        let t0 = Instant::now();
        assert_eq!(state.glide(0.3, t0, &profile), (0.3, false), "first sight: the target itself");
        let (shown, moving) = state.glide(0.9, t0, &profile);
        assert!(moving && (shown - 0.3).abs() < 0.02, "gliding from where it was: {shown}");
        let reduced = MotionProfile { reduce: true, ..Default::default() };
        assert_eq!(state.glide(0.2, t0, &reduced), (0.2, false), "reduced motion: instant");
        let mut at = t0;
        let mut shown = 0.0;
        for _ in 0..120 {
            at += Duration::from_millis(16);
            let (s, m) = state.glide(0.9, at, &profile);
            shown = s;
            if !m {
                break;
            }
        }
        assert!((shown - 0.9).abs() < 0.01, "settles on the target: {shown}");
    }
}
