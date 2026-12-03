//! PRG-1 acceptance with the full engine: the idle Life score is stable, and fail states
//! reached through the real subsystems are always warned at least 14 days ahead.

use sim_core::domain::household::{MemberRole, Need};
use sim_core::domain::progress::{FailState, ProgressEvent};
use sim_core::{NewGameConfig, SimEventKind, Tuning};
use sim_engine::Engine;

fn new_game(seed: u64) -> Engine {
    Engine::new_game(
        NewGameConfig {
            seed,
            ..NewGameConfig::default()
        },
        Tuning::default(),
    )
}

/// Run one day and return its progression events with their day.
fn run_day(e: &mut Engine) -> Vec<(u32, ProgressEvent)> {
    let target = e.world().today().plus(1).start();
    let mut out = Vec::new();
    while e.world().now() < target {
        let day = e.world().today().0;
        for ev in e.step() {
            if let SimEventKind::Progress(p) = ev.kind {
                out.push((day, p));
            }
        }
    }
    out
}

#[test]
fn idle_life_score_is_stable() {
    for seed in [1, 2, 3] {
        let mut e = new_game(seed);
        let start = e.world().progress.life_score();
        let mut lo = f64::MAX;
        let mut hi = f64::MIN;
        let mut events = Vec::new();
        for _ in 0..365 {
            events.extend(run_day(&mut e));
            let l = e.world().progress.life_score();
            lo = lo.min(l);
            hi = hi.max(l);
        }
        let p = &e.world().progress;
        println!("seed {seed}: life {lo:.2}–{hi:.2}, parts {:?}", p.life);
        // Only household events move it: no drift, no B&B effects.
        assert!(hi - lo < 5.0, "seed {seed}: {lo:.2}–{hi:.2}");
        assert!((p.life_score() - start).abs() < 3.0, "seed {seed}");
        assert!(p.warnings.is_empty() && !p.game_over(), "{events:?}");
        assert_eq!(p.year_scores.len(), 1);
    }
}

/// Push the family and the host to breaking point every morning from day 20 and check
/// what the real household rules turn that into.
#[test]
fn fail_states_from_the_engine_are_warned_two_weeks_ahead() {
    for seed in 1..=4 {
        let mut e = new_game(seed);
        let mut warned: Vec<(FailState, u32)> = Vec::new();
        let mut failed = Vec::new();
        for day in 0..200u32 {
            if day >= 20 {
                let w = e.world_mut_for_tests();
                for m in &mut w.household.members {
                    if m.role != MemberRole::Host {
                        for need in Need::ALL {
                            m.needs.insert(need, 0.0);
                        }
                        m.harmony = m.harmony.min(15.0);
                    }
                }
                if let Some(h) = w.household.host.as_mut() {
                    h.stress = 100.0;
                }
            }
            for (d, ev) in run_day(&mut e) {
                match ev {
                    ProgressEvent::Warning { fail, .. } => warned.push((fail, d)),
                    ProgressEvent::WarningLifted(fail) => warned.retain(|(f, _)| *f != fail),
                    ProgressEvent::Failed(fail) => {
                        let since = warned.iter().find(|(f, _)| *f == fail).map(|(_, s)| *s);
                        assert!(
                            since.is_some_and(|s| s + 14 <= d),
                            "seed {seed}: {fail:?} on day {d}, warned {since:?}"
                        );
                        warned.retain(|(f, _)| *f != fail);
                        failed.push((fail, d));
                    }
                    _ => {}
                }
            }
            if e.world().progress.game_over() {
                break;
            }
        }
        println!("seed {seed}: {failed:?}");
        assert_eq!(
            e.world().progress.ended,
            Some(FailState::FamilyClosed),
            "seed {seed}"
        );
    }
}
