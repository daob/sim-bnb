//! EVT-1 harmony effects must outlast HHD-1's nightly pull of harmony toward the needs
//! (CLN-1). Runs the full engine: one game gets a −20 partner harmony card on day 0, a twin
//! game with the same seed does not, and the gap is measured over the following weeks.

use sim_core::domain::events::{CardOption, Deck, Effect, EventCard};
use sim_core::domain::household::MemberRole;
use sim_core::{Ctx, NewGameConfig, SimEvent, Tuning};
use sim_engine::Engine;

fn tuning() -> Tuning {
    let mut t = Tuning::default();
    // No random cards, so both games see exactly the same events.
    t.events.base_rate_per_day = 0.0;
    t
}

fn game() -> Engine {
    let config = NewGameConfig {
        seed: 11,
        ..NewGameConfig::default()
    };
    Engine::new_game(config, tuning())
}

fn partner_harmony(e: &Engine) -> f64 {
    e.world()
        .household
        .members
        .iter()
        .find(|m| m.role == MemberRole::Partner)
        .map(|m| m.harmony)
        .expect("partner")
}

#[test]
fn harmony_effect_persists_for_weeks() {
    let effect = Effect::Harmony(Some(MemberRole::Partner), -20.0);
    let card = EventCard {
        key: "test_card".into(),
        deck: Deck::Family,
        bad: true,
        weight: 1.0,
        season_mult: [1.0; 4],
        cooldown_days: 0,
        conditions: Vec::new(),
        options: vec![CardOption {
            label: "ok".into(),
            effects: vec![effect.clone()],
            risk: None,
        }],
    };
    let mut hit = game();
    let mut control = game();
    let t = tuning();
    let mut events: Vec<SimEvent> = Vec::new();
    let now = hit.world().now();
    let mut ctx = Ctx::new(&t, now, &mut events);
    sim_events::effects::apply(hit.world_mut_for_tests(), &mut ctx, &card, None, &effect);

    let gap = |a: &Engine, b: &Engine| partner_harmony(a) - partner_harmony(b);
    assert!((gap(&hit, &control) + 20.0).abs() < 1e-9);

    hit.run_days(7);
    control.run_days(7);
    let week1 = gap(&hit, &control);
    hit.run_days(7);
    control.run_days(7);
    let week2 = gap(&hit, &control);
    hit.run_days(28);
    control.run_days(28);
    let week6 = gap(&hit, &control);

    eprintln!("gap after 1, 2, 6 weeks: {week1:.2} {week2:.2} {week6:.2}");
    // Needs recover 5% of the gap a night, so about 70% is left after a week and half after
    // two. A direct harmony write alone kept under 5% after two weeks (0.8^14).
    assert!(week1 < -12.0, "after 1 week: {week1}");
    assert!(week2 < -8.0, "after 2 weeks: {week2}");
    // It still fades: the family gets over it.
    assert!(week6 > -5.0 && week6 < 0.0, "after 6 weeks: {week6}");
}
