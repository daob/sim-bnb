//! GPU sharing (architecture §5.5): rendering and inference use the same GPU, so the narrator
//! stops starting new jobs while frame time is over budget, and takes bigger batches while
//! the game is paused.
//!
//! [`FrameGovernor`] is the pure decision (smoothed frame time with hysteresis and a cap on
//! how long it may hold the model back). [`GpuShare`] applies it once per frame to a
//! `Narrator<WebLlmBackend>`: it sets the harness's `max_inflight` and pauses the worker queue.

use crate::WebLlmBackend;
use narrator::Narrator;

/// Frame budget settings. Frame times are real seconds, not simulation time.
#[derive(Debug, Clone, PartialEq)]
pub struct GpuBudget {
    /// Pause when the smoothed frame time goes above this (seconds). 25 ms ≈ 40 fps.
    pub pause_above_s: f32,
    /// Resume when it falls below this (seconds). 20 ms = 50 fps.
    pub resume_below_s: f32,
    /// Smoothing factor for the frame-time average (weight of the newest frame).
    pub smoothing: f32,
    /// Never pause again sooner than this after resuming (seconds), so it does not flap.
    pub min_run_s: f32,
    /// Resume after this long anyway (seconds), so a slow device still gets some text.
    pub max_pause_s: f32,
    /// Jobs in flight while the game runs.
    pub inflight_running: usize,
    /// Jobs in flight while the game is paused (bigger batches).
    pub inflight_game_paused: usize,
}

impl Default for GpuBudget {
    fn default() -> Self {
        GpuBudget {
            pause_above_s: 0.025,
            resume_below_s: 0.020,
            smoothing: 0.1,
            min_run_s: 3.0,
            max_pause_s: 8.0,
            inflight_running: 2,
            inflight_game_paused: 4,
        }
    }
}

/// Decides from frame times whether inference should hold back.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameGovernor {
    /// Settings.
    pub budget: GpuBudget,
    avg_s: Option<f32>,
    paused: bool,
    in_state_s: f32,
}

impl FrameGovernor {
    /// A running (not paused) governor.
    pub fn new(budget: GpuBudget) -> Self {
        FrameGovernor {
            budget,
            avg_s: None,
            paused: false,
            in_state_s: 0.0,
        }
    }

    /// Feed one frame's duration; returns whether inference should be paused now.
    pub fn observe(&mut self, frame_s: f32) -> bool {
        // Ignore nonsense and huge gaps (tab in background): they are not GPU contention.
        if !frame_s.is_finite() || frame_s <= 0.0 || frame_s > 1.0 {
            return self.paused;
        }
        let b = &self.budget;
        let avg = match self.avg_s {
            None => frame_s,
            Some(a) => a + (frame_s - a) * b.smoothing,
        };
        self.avg_s = Some(avg);
        self.in_state_s += frame_s;
        let flip = if self.paused {
            avg < b.resume_below_s || self.in_state_s >= b.max_pause_s
        } else {
            avg > b.pause_above_s && self.in_state_s >= b.min_run_s
        };
        if flip {
            self.paused = !self.paused;
            self.in_state_s = 0.0;
        }
        self.paused
    }

    /// Paused right now.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Smoothed frame time in seconds (0 before the first frame).
    pub fn avg_frame_s(&self) -> f32 {
        self.avg_s.unwrap_or(0.0)
    }
}

impl Default for FrameGovernor {
    fn default() -> Self {
        FrameGovernor::new(GpuBudget::default())
    }
}

/// Applies a [`FrameGovernor`] to a narrator. Call [`GpuShare::update`] once per frame,
/// before `Narrator::poll`.
#[derive(Debug, Clone, Default)]
pub struct GpuShare {
    /// The decision logic.
    pub governor: FrameGovernor,
}

impl GpuShare {
    /// Feed this frame's time and set the narrator's job limits.
    pub fn update(
        &mut self,
        narrator: &mut Narrator<WebLlmBackend>,
        frame_s: f32,
        game_paused: bool,
    ) {
        let paused = self.governor.observe(frame_s);
        let b = &self.governor.budget;
        narrator.max_inflight = match (paused, game_paused) {
            (true, _) => 0,
            (false, true) => b.inflight_game_paused,
            (false, false) => b.inflight_running,
        };
        narrator.backend_mut().set_paused(paused);
    }

    /// Inference is held back for the frame budget.
    pub fn paused(&self) -> bool {
        self.governor.paused()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: f32 = 1.0 / 60.0;
    const SLOW: f32 = 1.0 / 25.0;

    fn run(g: &mut FrameGovernor, frame: f32, secs: f32) -> bool {
        let n = (secs / frame).ceil() as usize;
        let mut p = g.paused();
        for _ in 0..n {
            p = g.observe(frame);
        }
        p
    }

    #[test]
    fn smooth_frames_never_pause() {
        let mut g = FrameGovernor::default();
        assert!(!run(&mut g, FAST, 30.0));
    }

    #[test]
    fn slow_frames_pause_then_fast_frames_resume() {
        let mut g = FrameGovernor::default();
        assert!(!run(&mut g, FAST, 5.0));
        assert!(run(&mut g, SLOW, 1.0), "40 ms frames pause inference");
        assert!(!run(&mut g, FAST, 1.0), "60 fps again resumes");
    }

    #[test]
    fn does_not_flap_right_after_resume() {
        let mut g = FrameGovernor::default();
        run(&mut g, FAST, 5.0);
        run(&mut g, SLOW, 1.0);
        run(&mut g, FAST, 1.0);
        assert!(!g.paused());
        assert!(!run(&mut g, SLOW, 1.0), "min_run_s keeps it running");
        assert!(run(&mut g, SLOW, 3.0));
    }

    #[test]
    fn slow_device_still_gets_a_duty_cycle() {
        let mut g = FrameGovernor::default();
        // Always over budget: pauses, but resumes after max_pause_s.
        let mut running_frames = 0;
        let mut paused_frames = 0;
        for _ in 0..(60.0 / SLOW) as usize {
            if g.observe(SLOW) {
                paused_frames += 1;
            } else {
                running_frames += 1;
            }
        }
        assert!(running_frames > 0 && paused_frames > running_frames);
    }

    #[test]
    fn background_tab_gaps_are_ignored() {
        let mut g = FrameGovernor::default();
        run(&mut g, FAST, 5.0);
        assert!(!g.observe(5.0));
        assert!(!g.observe(f32::NAN));
        assert!((g.avg_frame_s() - FAST).abs() < 1e-4);
    }

    #[test]
    fn share_sets_inflight_limits() {
        let mut n = Narrator::new(WebLlmBackend::default());
        let mut s = GpuShare::default();
        s.update(&mut n, FAST, false);
        assert_eq!(n.max_inflight, 2);
        s.update(&mut n, FAST, true);
        assert_eq!(n.max_inflight, 4);
        for _ in 0..200 {
            s.update(&mut n, SLOW, false);
        }
        assert!(s.paused());
        assert_eq!(n.max_inflight, 0);
        assert!(n.backend().is_paused());
    }
}
