//! Tests for the deck, the storyteller and the draw. Hand-built worlds stand in for the
//! other subsystems, which are still stubs.

use super::*;
use crate::EventsSystem;
use proptest::prelude::*;
use sim_core::domain::events::{CardOption, Difficulty, EventsCommand, Risk};
use sim_core::domain::guests::{
    Archetype, Booking, BookingStatus, CancellationPolicy, Channel, Guest, GuestTraits, Lang,
    Segment,
};
use sim_core::domain::house::HouseSystem;
use sim_core::domain::household::{HostState, MemberRole};
use sim_core::domain::stay::StayRecord;
use sim_core::money::Cents;
use sim_core::time::TICKS_PER_DAY;
use sim_core::{NewGameConfig, PlayerCommand, SimEvent, Subsystem, Tuning};
use std::collections::BTreeMap;

/// A world with the Diemen house, the default family, and one guest checked in for a
/// long stay in the first guest room. Returns the booking id.
pub(crate) fn guest_world(seed: u64) -> (World, BookingId) {
    let tuning = Tuning::default();
    let config = NewGameConfig {
        seed,
        ..NewGameConfig::default()
    };
    let mut w = World::new(config, &tuning);
    w.house = sim_content::presets::house("diemen_terraced", &mut w.ids);
    let members = sim_content::presets::default_family(&mut w.ids, 70.0);
    let host = members[0].id;
    w.household.members = members;
    w.household.host = Some(HostState {
        member: host,
        energy: 100.0,
        stress: 10.0,
        skills: BTreeMap::new(),
        hours_week: 0.0,
        hours_year: 0.0,
        high_stress_days: 0,
        burnout_until: None,
        burnouts: Vec::new(),
    });
    // The attic becomes the guest room (HOU-1's conversion, done by hand here).
    w.house.rooms[0].role = sim_core::domain::house::RoomRole::Guest;
    let room = w.house.rooms[0].id;
    let guest = w.ids.guest();
    w.demand.guests.insert(
        guest,
        Guest {
            id: guest,
            first_name: "Lena".into(),
            archetype: Archetype::LongStay,
            segment: Segment::Standard,
            lang: Lang::De,
            party: 1,
            traits: GuestTraits::default(),
            need: None,
            wishlist: Vec::new(),
            wishlist_known: false,
            difficult: false,
            repeat_of: None,
        },
    );
    let b = w.ids.booking();
    let request = w.ids.request();
    w.demand.bookings.insert(
        b,
        Booking {
            id: b,
            request,
            guest,
            room,
            arrival: Day(0),
            nights: 2000,
            party: 1,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(105); 2000],
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status: BookingStatus::CheckedIn,
            messages: Vec::new(),
            ticket_warning: None,
            review_asked: false,
        },
    );
    w.stay.open.insert(b, StayRecord::default());
    (w, b)
}

/// A one-option card with no conditions.
pub(crate) fn notification(key: &str, deck: Deck, effects: Vec<Effect>) -> EventCard {
    EventCard {
        key: key.into(),
        deck,
        bad: false,
        weight: 1.0,
        season_mult: [1.0; 4],
        cooldown_days: 0,
        conditions: Vec::new(),
        options: vec![CardOption {
            label: "ok".into(),
            effects,
            risk: None,
        }],
    }
}

fn decision(key: &str, bad: bool) -> EventCard {
    let mut c = notification(key, Deck::Guests, vec![]);
    c.bad = bad;
    c.conditions = vec![Condition::GuestsInHouse];
    c.options.push(CardOption {
        label: "other".into(),
        effects: vec![Effect::Stress(10.0)],
        risk: Some(Risk {
            p: 1.0,
            effects: vec![Effect::Goodwill(-10.0)],
        }),
    });
    c
}

/// Run `days` days through the event hooks the cheap way: day start, then the draw tick
/// (deadlines fall on the draw tick, 48 h after a draw). Returns all emitted events.
fn sim_days(world: &mut World, tuning: &Tuning, cards: &[EventCard], days: u32) -> Vec<SimEvent> {
    let mut events = Vec::new();
    let first = world.today().0;
    for d in first..first + days {
        let day = Day(d);
        world.clock.now = day.start();
        let mut ctx = Ctx::new(tuning, world.now(), &mut events);
        start_day(world, &mut ctx);
        world.clock.now = Tick::at(day, tuning.events.draw_hour, 0);
        let mut ctx = Ctx::new(tuning, world.now(), &mut events);
        auto_resolve(world, &mut ctx, cards);
        daily_draw(world, &mut ctx, cards);
    }
    events
}

fn drawn_days(world: &World) -> Vec<(String, Day)> {
    let mut v: Vec<(String, Day)> = world
        .events
        .history
        .iter()
        .chain(world.events.pending.iter())
        .map(|c| (c.card.clone(), c.drawn.day()))
        .collect();
    v.sort_by_key(|(_, d)| *d);
    v
}

// ---- content -------------------------------------------------------------------------

#[test]
fn embedded_deck_is_valid() {
    let cards = deck();
    assert!(cards.len() >= 20, "only {} cards", cards.len());
    for d in [
        Deck::Guests,
        Deck::House,
        Deck::Family,
        Deck::Community,
        Deck::Market,
        Deck::Regulatory,
        Deck::Temptations,
    ] {
        assert!(cards.iter().any(|c| c.deck == d), "no {d:?} card");
    }
    for c in cards {
        assert!((1..=4).contains(&c.options.len()), "{}", c.key);
        assert!(c.weight.is_finite() && c.weight > 0.0, "{}", c.key);
        assert!(
            c.season_mult.iter().all(|m| m.is_finite() && *m >= 0.0),
            "{}",
            c.key
        );
        for cond in &c.conditions {
            if let Condition::Months(a, b) = cond {
                assert!((1..=12).contains(a) && (1..=12).contains(b), "{}", c.key);
            }
        }
        for o in &c.options {
            if let Some(r) = &o.risk {
                assert!((0.0..=1.0).contains(&r.p), "{}", c.key);
            }
        }
    }
}

#[test]
fn every_option_of_every_card_applies() {
    let tuning = Tuning::default();
    for card in deck() {
        for (i, opt) in card.options.iter().enumerate() {
            for with_guest in [true, false] {
                let (mut w, b) = guest_world(3);
                if !with_guest {
                    w.demand.bookings.clear();
                    w.stay.open.clear();
                }
                let booking = with_guest.then_some(b);
                let mut events = Vec::new();
                let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
                effects::apply_all(&mut w, &mut ctx, card, booking, &opt.effects);
                if let Some(r) = &opt.risk {
                    effects::apply_all(&mut w, &mut ctx, card, booking, &r.effects);
                }
                assert_in_bounds(&w);
                // And through the normal resolve path.
                let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
                let id = draw_card(&mut w, &mut ctx, card);
                if card.is_decision() {
                    assert_eq!(
                        choose(&mut w, &mut ctx, deck(), id, i),
                        CommandOutcome::Applied
                    );
                }
                assert!(w.events.pending.is_empty(), "{}", card.key);
                assert_in_bounds(&w);
            }
        }
    }
}

fn assert_in_bounds(w: &World) {
    let ok = |x: f64| x.is_finite() && (0.0..=100.0).contains(&x);
    assert!(ok(w.rules.goodwill) && ok(w.rules.municipality));
    assert!(w.household.members.iter().all(|m| ok(m.harmony)));
    let h = w.household.host.as_ref().unwrap();
    assert!(ok(h.energy) && ok(h.stress));
    assert!(w.house.systems.values().all(|s| ok(s.condition)));
    assert!(
        w.events
            .demand_mods
            .iter()
            .all(|(m, _)| m.is_finite() && *m > 0.0)
    );
}

// ---- conditions ----------------------------------------------------------------------

#[test]
fn conditions() {
    let (mut w, _) = guest_world(1);
    assert!(condition_holds(&w, &Condition::GuestsInHouse));
    // 1 January: month 1.
    assert!(condition_holds(&w, &Condition::Months(1, 1)));
    assert!(condition_holds(&w, &Condition::Months(11, 2)), "wraps");
    assert!(!condition_holds(&w, &Condition::Months(3, 10)));
    assert!(condition_holds(
        &w,
        &Condition::CashBelow(Cents::euros(9001))
    ));
    assert!(!condition_holds(
        &w,
        &Condition::CashBelow(Cents::euros(9000))
    ));
    assert!(condition_holds(&w, &Condition::HarmonyBelow(70.1)));
    assert!(!condition_holds(&w, &Condition::HarmonyBelow(70.0)));
    assert!(condition_holds(
        &w,
        &Condition::SystemBelow(HouseSystem::Boiler, 81.0)
    ));
    assert!(condition_holds(&w, &Condition::RatingAtLeast(8.0)));
    assert!(!condition_holds(&w, &Condition::DayAtLeast(1)));
    w.clock.now = Day(40).start();
    assert!(condition_holds(&w, &Condition::DayAtLeast(40)));
    assert!(!condition_holds(&w, &Condition::Months(1, 1)), "9 February");
    w.demand.bookings.clear();
    assert!(!condition_holds(&w, &Condition::GuestsInHouse));
}

#[test]
fn cooldown_and_pending_block_a_card() {
    let (mut w, _) = guest_world(1);
    let card = decision("d", true);
    assert!(eligible(&w, &card));
    w.events.cooldowns.insert("d".into(), Day(5));
    assert!(!eligible(&w, &card));
    w.clock.now = Day(5).start();
    assert!(eligible(&w, &card));
    let tuning = Tuning::default();
    let mut events = Vec::new();
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    let mut card = card;
    card.cooldown_days = 0;
    draw_card(&mut w, &mut ctx, &card);
    assert!(!eligible(&w, &card), "already pending");
}

// ---- storyteller ---------------------------------------------------------------------

#[test]
fn bad_share_matches_difficulty() {
    let (mut w, _) = guest_world(1);
    let t = Tuning::default().events;
    w.events.last_drawn = Some(Day(0));
    let cards = vec![
        decision("b1", true),
        decision("b2", true),
        decision("b3", true),
        decision("g1", false),
    ];
    for (diff, share) in [
        (Difficulty::Cosy, 0.30),
        (Difficulty::Normal, 0.45),
        (Difficulty::Realistic, 0.55),
    ] {
        w.events.difficulty = diff;
        let x = weights(&w, &cards, &t);
        let bad: f64 = x[..3].iter().sum();
        let total: f64 = x.iter().sum();
        assert!((bad / total - share).abs() < 1e-12, "{diff:?}");
    }
}

#[test]
fn two_bad_events_in_a_week_halve_bad_cards_for_a_week() {
    let t = Tuning::default().events;
    let mut s = EventsState::default();
    assert!(!bad_damped(&s, Day(10), &t));
    s.recent_bad = vec![Day(10)];
    assert!(
        !bad_damped(&s, Day(10), &t),
        "one bad event is not a streak"
    );
    s.recent_bad = vec![Day(10), Day(16)];
    assert!(bad_damped(&s, Day(16), &t));
    assert!(bad_damped(&s, Day(22), &t));
    assert!(!bad_damped(&s, Day(23), &t), "a week later it ends");
    s.recent_bad = vec![Day(10), Day(17)];
    assert!(
        !bad_damped(&s, Day(17), &t),
        "7 days apart is not within 7 days"
    );

    let (mut w, _) = guest_world(1);
    w.clock.now = Day(16).start();
    w.events.last_drawn = Some(Day(16));
    let cards = vec![decision("b", true), decision("g", false)];
    let before = weights(&w, &cards, &t);
    w.events.recent_bad = vec![Day(10), Day(16)];
    let after = weights(&w, &cards, &t);
    assert!((after[0] - before[0] * 0.5).abs() < 1e-12);
    assert_eq!(after[1], before[1]);
}

#[test]
fn low_cash_makes_costly_house_failures_rarer() {
    let (mut w, _) = guest_world(1);
    let t = Tuning::default().events;
    w.events.last_drawn = Some(Day(0));
    let mut costly = notification("leak", Deck::House, vec![Effect::Cash(Cents::euros(-300))]);
    costly.bad = true;
    let mut cheap = notification("mice", Deck::House, vec![Effect::Stress(3.0)]);
    cheap.bad = true;
    assert!(is_costly_failure(&costly) && !is_costly_failure(&cheap));
    let cards = vec![costly, cheap, notification("g", Deck::Market, vec![])];
    let rich = weights(&w, &cards, &t);
    assert!((rich[0] - rich[1]).abs() < 1e-12);
    w.post(sim_core::money::Account::Other, Cents::euros(-8500), "test");
    let poor = weights(&w, &cards, &t);
    assert!((poor[0] / poor[1] - 0.7).abs() < 1e-12, "×0.7, never zero");
}

#[test]
fn quiet_stretch_raises_social_cards() {
    let (mut w, _) = guest_world(1);
    let t = Tuning::default().events;
    let cards = vec![
        notification("guest", Deck::Guests, vec![]),
        notification("market", Deck::Market, vec![]),
    ];
    w.clock.now = Day(10).start();
    w.events.last_drawn = Some(Day(9));
    assert!(!is_quiet(&w.events, Day(10), &t));
    let busy = weights(&w, &cards, &t);
    assert_eq!(busy[0], busy[1]);
    w.events.last_drawn = Some(Day(3));
    assert!(is_quiet(&w.events, Day(10), &t));
    let quiet = weights(&w, &cards, &t);
    assert!((quiet[0] / quiet[1] - 1.5).abs() < 1e-12);
}

#[test]
fn season_multiplier_applies() {
    let (mut w, _) = guest_world(1);
    let t = Tuning::default().events;
    w.events.last_drawn = Some(Day(0));
    let mut a = notification("a", Deck::Market, vec![]);
    a.season_mult = [2.0, 1.0, 0.0, 1.0];
    let cards = vec![a, notification("b", Deck::Market, vec![])];
    assert_eq!(weights(&w, &cards, &t), vec![2.0, 1.0], "January = winter");
    w.clock.now = Day(200).start(); // 20 July
    assert_eq!(weights(&w, &cards, &t), vec![0.0, 1.0]);
}

// ---- draw, choose, deadlines -----------------------------------------------------------

#[test]
fn decision_waits_and_auto_resolves_with_option_zero() {
    let (mut w, b) = guest_world(1);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    let card = decision("d", false);
    let cards = vec![card.clone()];
    w.clock.now = Tick::at(Day(0), 18, 0);
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    let id = draw_card(&mut w, &mut ctx, &card);
    assert_eq!(w.events.pending.len(), 1);
    assert_eq!(w.events.pending[0].booking, Some(b));
    assert_eq!(w.events.pending[0].deadline, Tick::at(Day(2), 18, 0));
    assert_eq!(w.narration.pending.len(), 1);
    assert!(matches!(
        &w.narration.pending[0].card,
        NarrationCard::EventFlavour { names, .. } if names == &vec!["Lena".to_string()]
    ));

    w.clock.now = Tick::at(Day(2), 17, 50);
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    auto_resolve(&mut w, &mut ctx, &cards);
    assert_eq!(w.events.pending.len(), 1, "not yet");
    w.clock.now = Tick::at(Day(2), 18, 0);
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    auto_resolve(&mut w, &mut ctx, &cards);
    assert!(w.events.pending.is_empty());
    assert_eq!(w.events.history[0].id, id);
    assert_eq!(w.events.history[0].chosen, Some(0));
    assert_eq!(
        w.household.host.as_ref().unwrap().stress,
        10.0,
        "option 0 has no effect"
    );
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Events(EventsEvent::CardResolved {
            option: 0,
            risk_hit: false,
            ..
        })
    )));
}

#[test]
fn choose_applies_effects_and_risk() {
    let (mut w, _) = guest_world(1);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    let card = decision("d", false);
    let cards = vec![card.clone()];
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    let id = draw_card(&mut w, &mut ctx, &card);
    assert_eq!(
        choose(&mut w, &mut ctx, &cards, id, 5),
        CommandOutcome::Rejected("invalid_option".into())
    );
    assert_eq!(
        choose(&mut w, &mut ctx, &cards, CardInstanceId(999), 0),
        CommandOutcome::Rejected("card_not_pending".into())
    );
    assert_eq!(
        choose(&mut w, &mut ctx, &cards, id, 1),
        CommandOutcome::Applied
    );
    assert_eq!(w.household.host.as_ref().unwrap().stress, 20.0);
    assert_eq!(w.rules.goodwill, 60.0, "risk p = 1 always hits");
    assert_eq!(w.events.history[0].chosen, Some(1));

    // The subsystem's command handler routes to the embedded deck.
    let lockout = find(deck(), "guest_lockout").unwrap();
    let id = draw_card(&mut w, &mut ctx, lockout);
    let cmd = PlayerCommand::Events(EventsCommand::Choose {
        card: id,
        option: 1,
    });
    assert_eq!(
        EventsSystem.handle_command(&mut w, &cmd, &mut ctx),
        CommandOutcome::Applied
    );
    assert_eq!(w.household.host.as_ref().unwrap().energy, 90.0);
    let other = PlayerCommand::Rules(sim_core::domain::rules::RulesCommand::ApplyForPermit);
    assert_eq!(
        EventsSystem.handle_command(&mut w, &other, &mut ctx),
        CommandOutcome::NotHandled
    );
}

#[test]
fn notification_resolves_at_once_and_regulatory_sends_a_letter() {
    let (mut w, _) = guest_world(1);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    let mut card = notification(
        "tax_letter",
        Deck::Regulatory,
        vec![Effect::Fine(Cents::euros(-1500)), Effect::Inspection(7)],
    );
    card.bad = true;
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    draw_card(&mut w, &mut ctx, &card);
    assert!(w.events.pending.is_empty());
    assert_eq!(w.events.history.len(), 1);
    assert_eq!(w.cash(), Cents::euros(7500));
    assert_eq!(w.events.inspection_due, Some(Day(7)));
    assert_eq!(w.events.recent_bad, vec![Day(0)]);
    assert!(matches!(
        &w.narration.pending[0].card,
        NarrationCard::Letter {
            fine_euros: Some(1500),
            ..
        }
    ));
}

#[test]
fn day_start_expires_modifiers_and_inspection() {
    let (mut w, _) = guest_world(1);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    w.events.demand_mods = vec![(1.8, Day(3)), (0.5, Day(5))];
    w.events.inspection_due = Some(Day(4));
    w.clock.now = Day(4).start();
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    start_day(&mut w, &mut ctx);
    assert_eq!(w.events.demand_mods, vec![(0.5, Day(5))]);
    assert_eq!(w.events.inspection_due, Some(Day(4)), "still due today");
    w.clock.now = Day(5).start();
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    start_day(&mut w, &mut ctx);
    assert_eq!(w.events.inspection_due, None);
}

#[test]
fn subsystem_hooks_draw_at_the_draw_hour_only() {
    let (mut w, _) = guest_world(9);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    for _ in 0..60 * TICKS_PER_DAY {
        let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
        if w.now().tick_of_day() == 0 {
            EventsSystem.on_day_start(&mut w, &mut ctx);
        }
        EventsSystem.on_tick(&mut w, &mut ctx);
        w.clock.now = w.now().next();
    }
    let drawn: Vec<Tick> = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::Events(EventsEvent::CardDrawn(_))))
        .map(|e| e.at)
        .collect();
    assert!(!drawn.is_empty());
    assert!(drawn.iter().all(|t| t.hour() == 18 && t.minute() == 0));
}

#[test]
fn same_seed_same_story_and_different_seeds_differ() {
    let tuning = Tuning::default();
    let run = |seed| {
        let (mut w, _) = guest_world(seed);
        sim_days(&mut w, &tuning, deck(), 200);
        w
    };
    assert_eq!(run(5), run(5));
    assert_ne!(drawn_days(&run(5)), drawn_days(&run(6)));
}

/// Acceptance: 5–7 notable events per game month on Normal over 100 seeds, never two
/// decision cards on one day. Prints the measured numbers for all difficulties.
#[test]
fn notable_events_per_month_on_normal() {
    let tuning = Tuning::default();
    let days = 365;
    for diff in [Difficulty::Cosy, Difficulty::Normal, Difficulty::Realistic] {
        let (mut total, mut bad, mut decisions) = (0usize, 0usize, 0usize);
        for seed in 0..100 {
            let (mut w, _) = guest_world(seed);
            w.events.difficulty = diff;
            sim_days(&mut w, &tuning, deck(), days);
            let drawn = drawn_days(&w);
            let mut per_day: BTreeMap<Day, usize> = BTreeMap::new();
            for (key, day) in &drawn {
                let card = find(deck(), key).unwrap();
                if card.is_decision() {
                    *per_day.entry(*day).or_default() += 1;
                    decisions += 1;
                }
                if card.bad {
                    bad += 1;
                }
            }
            assert!(
                per_day.values().all(|n| *n <= 1),
                "two decision cards on a day"
            );
            total += drawn.len();
        }
        let months = 100.0 * days as f64 / (365.25 / 12.0);
        let per_month = total as f64 / months;
        println!(
            "{diff:?}: {per_month:.2} events/month, bad share {:.2}, decisions {:.2}/month",
            bad as f64 / total as f64,
            decisions as f64 / months
        );
        if diff == Difficulty::Normal {
            assert!((5.0..=7.0).contains(&per_month), "{per_month}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Cooldowns are respected, at most one card a day, and state stays in bounds.
    #[test]
    fn cooldowns_respected(seed in any::<u64>(), diff in 0usize..3) {
        let tuning = Tuning::default();
        let (mut w, _) = guest_world(seed);
        w.events.difficulty = [Difficulty::Cosy, Difficulty::Normal, Difficulty::Realistic][diff];
        sim_days(&mut w, &tuning, deck(), 400);
        let drawn = drawn_days(&w);
        let mut last: BTreeMap<String, Day> = BTreeMap::new();
        let mut prev_day: Option<Day> = None;
        for (key, day) in drawn {
            prop_assert!(prev_day != Some(day), "two cards on {:?}", day);
            prev_day = Some(day);
            let cd = find(deck(), &key).unwrap().cooldown_days as i64;
            if let Some(l) = last.get(&key) {
                prop_assert!(l.days_until(day) >= cd, "{} drawn again after {} days", key, l.days_until(day));
            }
            last.insert(key, day);
        }
        assert_in_bounds(&w);
    }
}

#[test]
fn harmony_role_filter_only_hits_that_role() {
    let (mut w, _) = guest_world(1);
    let tuning = Tuning::default();
    let mut events = Vec::new();
    let card = notification(
        "x",
        Deck::Family,
        vec![Effect::Harmony(Some(MemberRole::Partner), 10.0)],
    );
    let mut ctx = Ctx::new(&tuning, w.now(), &mut events);
    draw_card(&mut w, &mut ctx, &card);
    for m in &w.household.members {
        assert_eq!(
            m.harmony,
            if m.role == MemberRole::Partner {
                80.0
            } else {
                70.0
            }
        );
    }
}
