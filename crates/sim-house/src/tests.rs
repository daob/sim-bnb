//! Subsystem tests for sim-house: rules, GDD numbers and the HOU-1 acceptance checks.

use super::*;
use sim_core::domain::guests::{
    Archetype, Booking, BookingStatus, CancellationPolicy, Channel, Guest, GuestTraits, Lang,
    Segment,
};
use sim_core::domain::house::{FurnishItem, HouseEvent, HouseSystem, RoomRole, Tier, Upgrade};
use sim_core::domain::stay::{FactTag, StayRecord};
use sim_core::ids::{BookingId, GuestId, RequestId, RoomId};
use sim_core::{Account, Cents, Day, NewGameConfig, SimEvent, SimEventKind, Tuning};

fn new_world(seed: u64, tuning: &Tuning) -> World {
    let mut w = World::new(
        NewGameConfig {
            seed,
            ..NewGameConfig::default()
        },
        tuning,
    );
    let mut ev = Vec::new();
    let now = w.now();
    HouseSystemRules.on_new_game(&mut w, &mut Ctx::new(tuning, now, &mut ev));
    w
}

fn room_id(w: &World, key: &str) -> RoomId {
    w.house.rooms.iter().find(|r| r.key == key).expect(key).id
}

fn cmd(w: &mut World, t: &Tuning, c: HouseCommand) -> (CommandOutcome, Vec<SimEvent>) {
    let mut ev = Vec::new();
    let now = w.now();
    let out = HouseSystemRules.handle_command(
        w,
        &PlayerCommand::House(c),
        &mut Ctx::new(t, now, &mut ev),
    );
    (out, ev)
}

fn set_role(w: &mut World, t: &Tuning, key: &str, role: RoomRole) -> CommandOutcome {
    let room = room_id(w, key);
    cmd(w, t, HouseCommand::SetRole { room, role }).0
}

fn has_event(ev: &[SimEvent], e: &HouseEvent) -> bool {
    ev.iter()
        .any(|x| matches!(&x.kind, SimEventKind::House(h) if h == e))
}

/// Run day start (systems) for `day`.
fn day_start(w: &mut World, t: &Tuning, day: u32) -> Vec<SimEvent> {
    w.clock.now = Day(day).start();
    let mut ev = Vec::new();
    let now = w.now();
    HouseSystemRules.on_day_start(w, &mut Ctx::new(t, now, &mut ev));
    ev
}

fn day_end(w: &mut World, t: &Tuning, day: u32) {
    w.clock.now = Day(day).start();
    let mut ev = Vec::new();
    let now = w.now();
    HouseSystemRules.on_day_end(w, &mut Ctx::new(t, now, &mut ev));
}

fn rich(w: &mut World) {
    w.finance.ledger = sim_core::Ledger::new(Cents::euros(10_000_000));
}

// ---- Floor-area budget -------------------------------------------------------------

#[test]
fn acceptance_area_cap_two_rooms_and_shared_bathroom_fit() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    assert!((w.house.area_cap(&t.house) - 37.2).abs() < 1e-9);
    assert_eq!(w.house.area_used(&t.house), 0.0);
    assert_eq!(
        set_role(&mut w, &t, "attic", RoomRole::Guest),
        CommandOutcome::Applied
    );
    assert_eq!(
        set_role(&mut w, &t, "small_bedroom", RoomRole::Guest),
        CommandOutcome::Applied
    );
    assert_eq!(
        set_role(&mut w, &t, "family_bathroom", RoomRole::Shared),
        CommandOutcome::Applied
    );
    assert!((w.house.area_used(&t.house) - 29.0).abs() < 1e-9);
    // A third room that would take the budget over 37.2 m² does not fit: the living room
    // as a shared breakfast corner (21 m²), or the study once the attic has an en-suite.
    let living = room_id(&w, "living_kitchen");
    let (out, ev) = cmd(
        &mut w,
        &t,
        HouseCommand::SetRole {
            room: living,
            role: RoomRole::Shared,
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("area_cap_exceeded".into()));
    assert!(has_event(&ev, &HouseEvent::AreaCapExceeded));
    w.house.room_mut(room_id(&w, "attic")).unwrap().en_suite = true;
    assert_eq!(
        set_role(&mut w, &t, "study", RoomRole::Guest),
        CommandOutcome::Rejected("area_cap_exceeded".into())
    );
    assert!((w.house.area_used(&t.house) - 33.0).abs() < 1e-9);
}

#[test]
fn study_as_third_room_squeezes_in_at_37_m2() {
    // Documented edge: 15 + 11 + 3 + 8 = 37.0 m² ≤ 37.2 m², so a plain study fits.
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    for (k, r) in [
        ("attic", RoomRole::Guest),
        ("small_bedroom", RoomRole::Guest),
        ("family_bathroom", RoomRole::Shared),
        ("study", RoomRole::Guest),
    ] {
        assert_eq!(set_role(&mut w, &t, k, r), CommandOutcome::Applied);
    }
    assert!((w.house.area_used(&t.house) - 37.0).abs() < 1e-9);
}

#[test]
fn risky_build_allows_over_cap_and_still_flags_it() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    set_role(&mut w, &t, "attic", RoomRole::Guest);
    set_role(&mut w, &t, "small_bedroom", RoomRole::Guest);
    cmd(&mut w, &t, HouseCommand::SetRiskyBuild(true));
    assert!(w.house.risky_build);
    let living = room_id(&w, "living_kitchen");
    let (out, ev) = cmd(
        &mut w,
        &t,
        HouseCommand::SetRole {
            room: living,
            role: RoomRole::Shared,
        },
    );
    assert_eq!(out, CommandOutcome::Applied);
    assert!(has_event(&ev, &HouseEvent::AreaCapExceeded));
    assert!(has_event(
        &ev,
        &HouseEvent::RoleChanged {
            room: living,
            role: RoomRole::Shared
        }
    ));
    // Going back down while over the cap is always allowed.
    cmd(&mut w, &t, HouseCommand::SetRiskyBuild(false));
    assert_eq!(
        set_role(&mut w, &t, "living_kitchen", RoomRole::Family),
        CommandOutcome::Applied
    );
}

#[test]
fn set_role_refuses_unknown_room_and_rooms_with_bookings() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let (out, _) = cmd(
        &mut w,
        &t,
        HouseCommand::SetRole {
            room: RoomId(9999),
            role: RoomRole::Guest,
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("unknown_room".into()));
    set_role(&mut w, &t, "attic", RoomRole::Guest);
    let attic = room_id(&w, "attic");
    add_booking(
        &mut w,
        attic,
        3,
        2,
        BookingStatus::Confirmed,
        0.5,
        Archetype::Romantic,
    );
    assert_eq!(
        set_role(&mut w, &t, "attic", RoomRole::Storage),
        CommandOutcome::Rejected("room_has_bookings".into())
    );
}

// ---- Furnishing and upgrades -------------------------------------------------------

#[test]
fn furnishing_posts_cost_and_sets_tiers() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let attic = room_id(&w, "attic");
    let cash0 = w.cash();
    let (out, ev) = cmd(
        &mut w,
        &t,
        HouseCommand::Furnish {
            room: attic,
            item: FurnishItem::Bed,
            tier: Tier::Good,
        },
    );
    assert_eq!(out, CommandOutcome::Applied);
    assert_eq!(w.cash(), cash0 - Cents::euros(1400));
    let r = w.house.room(attic).unwrap();
    assert_eq!(r.bed_tier, Some(Tier::Good));
    assert!(has_event(
        &ev,
        &HouseEvent::Furnished {
            room: Some(attic),
            item: FurnishItem::Bed,
            tier: Tier::Good
        }
    ));
    let e = w.finance.ledger.entries().last().unwrap();
    assert_eq!(e.account, Account::Upgrades);
    cmd(
        &mut w,
        &t,
        HouseCommand::Furnish {
            room: attic,
            item: FurnishItem::Decor,
            tier: Tier::Premium,
        },
    );
    cmd(
        &mut w,
        &t,
        HouseCommand::Furnish {
            room: attic,
            item: FurnishItem::BreakfastSetup,
            tier: Tier::Basic,
        },
    );
    assert_eq!(w.house.room(attic).unwrap().decor_tier, Some(Tier::Premium));
    assert_eq!(w.house.breakfast_setup, Some(Tier::Basic));
    assert_eq!(
        w.cash(),
        cash0 - Cents::euros(1400 + 2400 + 300),
        "breakfast set-up is house-wide"
    );
}

#[test]
fn spending_stops_at_the_overdraft_limit() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let attic = room_id(&w, "attic");
    // €9,000 cash, overdraft to −€2,500: €12,000 en-suite is refused, nothing is posted.
    let (out, _) = cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::EnSuite,
            room: Some(attic),
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("insufficient_funds".into()));
    assert_eq!(w.cash(), Cents::euros(9000));
    assert!(!w.house.room(attic).unwrap().en_suite);
    // Exactly to the limit is fine: €11,500 of spending.
    w.finance.ledger = sim_core::Ledger::new(Cents::euros(12_000 - 2_500));
    let (out, _) = cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::EnSuite,
            room: Some(attic),
        },
    );
    assert_eq!(out, CommandOutcome::Applied);
    assert_eq!(w.cash(), Cents::euros(-2500));
}

#[test]
fn per_room_upgrades_set_flags_and_en_suite_counts_area() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    rich(&mut w);
    let attic = room_id(&w, "attic");
    set_role(&mut w, &t, "attic", RoomRole::Guest);
    for u in [
        Upgrade::EnSuite,
        Upgrade::Soundproofing,
        Upgrade::AirConditioning,
        Upgrade::Desk,
    ] {
        let (out, ev) = cmd(
            &mut w,
            &t,
            HouseCommand::BuyUpgrade {
                upgrade: u,
                room: Some(attic),
            },
        );
        assert_eq!(out, CommandOutcome::Applied, "{u:?}");
        assert!(has_event(&ev, &HouseEvent::UpgradeBought(u)));
        assert!(w.house.has_upgrade(u));
    }
    let r = w.house.room(attic).unwrap();
    assert!(r.en_suite && r.soundproofed && r.ac && r.desk);
    assert!((w.house.area_used(&t.house) - 19.0).abs() < 1e-9);
    let (out, _) = cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::Desk,
            room: Some(attic),
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("already_owned".into()));
    let (out, _) = cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::Desk,
            room: None,
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("room_required".into()));
}

#[test]
fn en_suite_respects_the_area_cap() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    rich(&mut w);
    for (k, r) in [
        ("attic", RoomRole::Guest),
        ("small_bedroom", RoomRole::Guest),
        ("family_bathroom", RoomRole::Shared),
        ("study", RoomRole::Guest),
    ] {
        set_role(&mut w, &t, k, r);
    }
    let attic = room_id(&w, "attic");
    let (out, ev) = cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::EnSuite,
            room: Some(attic),
        },
    );
    assert_eq!(out, CommandOutcome::Rejected("area_cap_exceeded".into()));
    assert!(has_event(&ev, &HouseEvent::AreaCapExceeded));
}

#[test]
fn house_wide_upgrades_bikes_and_fire_kit() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    rich(&mut w);
    let bike = HouseCommand::BuyUpgrade {
        upgrade: Upgrade::GuestBike,
        room: None,
    };
    assert_eq!(
        cmd(&mut w, &t, bike.clone()).0,
        CommandOutcome::Rejected("needs_bike_shed".into())
    );
    let shed = HouseCommand::BuyUpgrade {
        upgrade: Upgrade::BikeShed,
        room: None,
    };
    assert_eq!(cmd(&mut w, &t, shed.clone()).0, CommandOutcome::Applied);
    assert_eq!(
        cmd(&mut w, &t, shed).0,
        CommandOutcome::Rejected("already_owned".into())
    );
    cmd(&mut w, &t, bike.clone());
    cmd(&mut w, &t, bike);
    assert_eq!(w.house.bikes, 2);
    let smoke = w
        .house
        .systems
        .get_mut(&HouseSystem::SmokeDetectors)
        .unwrap();
    smoke.condition = 20.0;
    smoke.broken_since = Some(Day(0));
    cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::FireSafetyKit,
            room: None,
        },
    );
    let smoke = &w.house.systems[&HouseSystem::SmokeDetectors];
    assert_eq!(smoke.condition, 100.0);
    assert!(smoke.broken_since.is_none());
}

// ---- Systems -----------------------------------------------------------------------

fn always_fail(system: HouseSystem) -> Tuning {
    let mut t = Tuning::default();
    for s in &mut t.house.systems {
        s.p0 = if s.system == system { 1.0 } else { 0.0 };
    }
    t
}

#[test]
fn systems_wear_daily() {
    let mut t = Tuning::default();
    for s in &mut t.house.systems {
        s.p0 = 0.0;
    }
    let mut w = new_world(1, &t);
    for d in 0..10 {
        day_start(&mut w, &t, d);
    }
    let c = w.house.systems[&HouseSystem::Boiler].condition;
    assert!((c - (80.0 - 10.0 * 0.2)).abs() < 1e-9, "{c}");
    assert_eq!(w.house.systems[&HouseSystem::Insulation].condition, 80.0);
}

#[test]
fn worn_warning_once_when_crossing_threshold() {
    let mut t = Tuning::default();
    for s in &mut t.house.systems {
        s.p0 = 0.0;
    }
    let mut w = new_world(1, &t);
    w.house
        .systems
        .get_mut(&HouseSystem::Boiler)
        .unwrap()
        .condition = 30.1;
    let ev = day_start(&mut w, &t, 0);
    assert!(has_event(&ev, &HouseEvent::SystemWorn(HouseSystem::Boiler)));
    let ev = day_start(&mut w, &t, 1);
    assert!(!has_event(
        &ev,
        &HouseEvent::SystemWorn(HouseSystem::Boiler)
    ));
}

#[test]
fn failure_sets_broken_and_repair_restores() {
    let t = always_fail(HouseSystem::Boiler);
    let mut w = new_world(1, &t);
    let ev = day_start(&mut w, &t, 5);
    assert!(has_event(
        &ev,
        &HouseEvent::SystemFailed(HouseSystem::Boiler)
    ));
    assert_eq!(
        w.house.systems[&HouseSystem::Boiler].broken_since,
        Some(Day(5))
    );
    // A broken system neither wears nor fails again.
    let c = w.house.systems[&HouseSystem::Boiler].condition;
    let ev = day_start(&mut w, &t, 6);
    assert!(!has_event(
        &ev,
        &HouseEvent::SystemFailed(HouseSystem::Boiler)
    ));
    assert_eq!(w.house.systems[&HouseSystem::Boiler].condition, c);
    assert_eq!(
        cmd(&mut w, &t, HouseCommand::Maintain(HouseSystem::Boiler)).0,
        CommandOutcome::Rejected("system_broken".into())
    );
    let cash0 = w.cash();
    let (out, ev) = cmd(
        &mut w,
        &t,
        HouseCommand::Repair {
            system: HouseSystem::Boiler,
            replace: false,
        },
    );
    assert_eq!(out, CommandOutcome::Applied);
    assert!(has_event(
        &ev,
        &HouseEvent::SystemRepaired(HouseSystem::Boiler)
    ));
    assert_eq!(w.cash(), cash0 - Cents::euros(350));
    let b = &w.house.systems[&HouseSystem::Boiler];
    assert!(b.broken_since.is_none());
    assert!(b.condition >= 60.0);
    assert_eq!(
        cmd(
            &mut w,
            &t,
            HouseCommand::Repair {
                system: HouseSystem::Boiler,
                replace: false
            }
        )
        .0,
        CommandOutcome::Rejected("not_broken".into())
    );
    // Replace any time: €2,800, condition 100.
    let cash1 = w.cash();
    cmd(
        &mut w,
        &t,
        HouseCommand::Repair {
            system: HouseSystem::Boiler,
            replace: true,
        },
    );
    assert_eq!(w.cash(), cash1 - Cents::euros(2800));
    assert_eq!(w.house.systems[&HouseSystem::Boiler].condition, 100.0);
    assert_eq!(
        w.finance.ledger.entries().last().unwrap().account,
        Account::Maintenance
    );
}

#[test]
fn maintenance_restores_condition() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    w.clock.now = Day(12).start();
    let cash0 = w.cash();
    let (out, ev) = cmd(&mut w, &t, HouseCommand::Maintain(HouseSystem::Boiler));
    assert_eq!(out, CommandOutcome::Applied);
    assert!(has_event(
        &ev,
        &HouseEvent::SystemMaintained(HouseSystem::Boiler)
    ));
    let b = &w.house.systems[&HouseSystem::Boiler];
    assert_eq!(b.condition, 100.0);
    assert_eq!(b.last_maintained, Some(Day(12)));
    assert_eq!(w.cash(), cash0 - Cents::euros(90));
}

#[test]
fn plumbing_leak_closes_a_guest_room_for_one_to_three_days() {
    let t = always_fail(HouseSystem::Plumbing);
    let mut seen = [false; 4];
    for seed in 0..40 {
        let mut w = new_world(seed, &t);
        set_role(&mut w, &t, "attic", RoomRole::Guest);
        let attic = room_id(&w, "attic");
        let b = add_booking(
            &mut w,
            attic,
            9,
            3,
            BookingStatus::CheckedIn,
            0.5,
            Archetype::Romantic,
        );
        let ev = day_start(&mut w, &t, 10);
        assert!(has_event(
            &ev,
            &HouseEvent::SystemFailed(HouseSystem::Plumbing)
        ));
        let until = w.house.room(attic).unwrap().closed_until.expect("closed");
        let days = Day(10).days_until(until);
        assert!((1..=3).contains(&days), "{days}");
        seen[days as usize] = true;
        assert!(has_event(
            &ev,
            &HouseEvent::RoomClosed { room: attic, until }
        ));
        assert!(!w.house.room(attic).unwrap().bookable_on(Day(10)));
        assert!(note_tags(&w, b).contains(&FactTag::Leak));
    }
    assert!(seen[1] && seen[2] && seen[3]);
}

#[test]
fn plumbing_failure_without_guest_rooms_closes_nothing() {
    let t = always_fail(HouseSystem::Plumbing);
    let mut w = new_world(1, &t);
    let ev = day_start(&mut w, &t, 0);
    assert!(has_event(
        &ev,
        &HouseEvent::SystemFailed(HouseSystem::Plumbing)
    ));
    assert!(w.house.rooms.iter().all(|r| r.closed_until.is_none()));
}

// ---- Nightly wear and stay notes ---------------------------------------------------

fn add_booking(
    w: &mut World,
    room: RoomId,
    arrival: u32,
    nights: u32,
    status: BookingStatus,
    tidiness: f64,
    archetype: Archetype,
) -> BookingId {
    let gid: GuestId = w.ids.guest();
    let bid: BookingId = w.ids.booking();
    w.demand.guests.insert(
        gid,
        Guest {
            id: gid,
            first_name: "Ada".into(),
            archetype,
            segment: Segment::Standard,
            lang: Lang::En,
            party: 2,
            traits: GuestTraits {
                tidiness,
                ..GuestTraits::default()
            },
            need: None,
            wishlist: vec![],
            wishlist_known: false,
            difficult: false,
            repeat_of: None,
        },
    );
    w.demand.bookings.insert(
        bid,
        Booking {
            id: bid,
            request: RequestId(0),
            guest: gid,
            room,
            arrival: Day(arrival),
            nights,
            party: 2,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(100); nights as usize],
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status,
            messages: vec![],
            ticket_warning: None,
            review_asked: false,
        },
    );
    if status == BookingStatus::CheckedIn {
        w.stay.open.insert(bid, StayRecord::default());
    }
    bid
}

fn note_tags(w: &World, b: BookingId) -> Vec<FactTag> {
    w.stay.open[&b].notes.iter().map(|n| n.tag).collect()
}

#[test]
fn occupied_nights_lower_cleanliness_and_wear_the_bed() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    rich(&mut w);
    set_role(&mut w, &t, "attic", RoomRole::Guest);
    let attic = room_id(&w, "attic");
    let small = room_id(&w, "small_bedroom");
    cmd(
        &mut w,
        &t,
        HouseCommand::Furnish {
            room: attic,
            item: FurnishItem::Bed,
            tier: Tier::Basic,
        },
    );
    add_booking(
        &mut w,
        attic,
        0,
        10,
        BookingStatus::CheckedIn,
        0.0,
        Archetype::Romantic,
    );
    for d in 0..10 {
        day_end(&mut w, &t, d);
    }
    let r = w.house.room(attic).unwrap();
    // −1 bed condition per 10 occupied nights.
    assert!((r.bed_condition - 99.0).abs() < 1e-9, "{}", r.bed_condition);
    assert_eq!(r.nights_since_turnover, 10);
    // An untidy guest takes 1.5 a night; cleanliness is floored at 0.
    assert_eq!(r.cleanliness, 0.0);
    // The booking's departure day is not an occupied night.
    day_end(&mut w, &t, 10);
    assert_eq!(w.house.room(attic).unwrap().nights_since_turnover, 10);
    // Unoccupied rooms do not change.
    assert_eq!(w.house.room(small).unwrap().cleanliness, 8.0);
}

#[test]
fn tidy_guests_dirty_rooms_slower() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let attic = room_id(&w, "attic");
    add_booking(
        &mut w,
        attic,
        0,
        2,
        BookingStatus::CheckedIn,
        1.0,
        Archetype::Romantic,
    );
    day_end(&mut w, &t, 0);
    assert!((w.house.room(attic).unwrap().cleanliness - 7.5).abs() < 1e-9);
}

#[test]
fn cold_shower_note_while_boiler_broken_once_per_stay() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let small = room_id(&w, "small_bedroom");
    let b = add_booking(
        &mut w,
        small,
        0,
        3,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Romantic,
    );
    day_end(&mut w, &t, 0);
    assert!(note_tags(&w, b).is_empty());
    w.house
        .systems
        .get_mut(&HouseSystem::Boiler)
        .unwrap()
        .broken_since = Some(Day(1));
    day_end(&mut w, &t, 1);
    day_end(&mut w, &t, 2);
    assert_eq!(note_tags(&w, b), vec![FactTag::ColdShower]);
    assert_eq!(w.stay.open[&b].notes[0].delta, -1.5);
}

#[test]
fn weak_wifi_in_attic_without_mesh() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    rich(&mut w);
    let attic = room_id(&w, "attic");
    let small = room_id(&w, "small_bedroom");
    let a = add_booking(
        &mut w,
        attic,
        0,
        2,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Romantic,
    );
    let s = add_booking(
        &mut w,
        small,
        0,
        2,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Romantic,
    );
    day_end(&mut w, &t, 0);
    assert_eq!(note_tags(&w, a), vec![FactTag::WeakWifi]);
    assert!(note_tags(&w, s).is_empty());
    // With mesh Wi-Fi a new attic guest is fine.
    cmd(
        &mut w,
        &t,
        HouseCommand::BuyUpgrade {
            upgrade: Upgrade::MeshWifi,
            room: None,
        },
    );
    let a2 = add_booking(
        &mut w,
        attic,
        1,
        2,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Romantic,
    );
    day_end(&mut w, &t, 1);
    assert!(note_tags(&w, a2).is_empty());
}

#[test]
fn broken_wifi_costs_business_guests_two_points() {
    let t = Tuning::default();
    let mut w = new_world(1, &t);
    let small = room_id(&w, "small_bedroom");
    let study = room_id(&w, "study");
    let biz = add_booking(
        &mut w,
        small,
        0,
        2,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Business,
    );
    let other = add_booking(
        &mut w,
        study,
        0,
        2,
        BookingStatus::CheckedIn,
        0.5,
        Archetype::Romantic,
    );
    w.house
        .systems
        .get_mut(&HouseSystem::Wifi)
        .unwrap()
        .broken_since = Some(Day(0));
    day_end(&mut w, &t, 0);
    assert_eq!(w.stay.open[&biz].notes[0].tag, FactTag::WeakWifi);
    assert_eq!(w.stay.open[&biz].notes[0].delta, -2.0);
    assert_eq!(w.stay.open[&other].notes[0].delta, -0.5);
}

// ---- Acceptance: boiler failure rates ----------------------------------------------

/// Boiler failures per year over `years` from game start, averaged over `seeds` seeds.
/// The player repairs a broken boiler the next morning; with `monthly` they also maintain
/// it on the first of every month.
fn boiler_failures_per_year(seeds: u64, years: u32, monthly: bool) -> f64 {
    let t = Tuning::default();
    let mut failures = 0u32;
    for seed in 0..seeds {
        let mut w = new_world(seed, &t);
        rich(&mut w);
        for d in 0..365 * years {
            w.clock.now = Day(d).start();
            if w.house.is_broken(HouseSystem::Boiler) {
                cmd(
                    &mut w,
                    &t,
                    HouseCommand::Repair {
                        system: HouseSystem::Boiler,
                        replace: false,
                    },
                );
            }
            if monthly && w.date().day == 1 {
                cmd(&mut w, &t, HouseCommand::Maintain(HouseSystem::Boiler));
            }
            let ev = day_start(&mut w, &t, d);
            if has_event(&ev, &HouseEvent::SystemFailed(HouseSystem::Boiler)) {
                failures += 1;
            }
        }
    }
    failures as f64 / (seeds as f64 * years as f64)
}

#[test]
fn acceptance_boiler_failures_with_monthly_maintenance() {
    // GDD: about one boiler failure in three years (±30%).
    let rate = boiler_failures_per_year(200, 3, true);
    eprintln!("boiler failures per year, monthly maintenance: {rate:.3}");
    assert!((rate - 1.0 / 3.0).abs() <= 0.3 / 3.0, "rate {rate}");
}

#[test]
fn acceptance_boiler_failures_without_maintenance() {
    // GDD: about one a year without (±30%).
    let rate = boiler_failures_per_year(200, 3, false);
    eprintln!("boiler failures per year, no maintenance: {rate:.3}");
    assert!((rate - 1.0).abs() <= 0.3, "rate {rate}");
}

// ---- Determinism and invariants ----------------------------------------------------

#[test]
fn same_seed_same_house() {
    let run = |seed| {
        let t = Tuning::default();
        let mut w = new_world(seed, &t);
        set_role(&mut w, &t, "attic", RoomRole::Guest);
        for d in 0..2000 {
            day_start(&mut w, &t, d);
        }
        w.house
    };
    assert_eq!(run(3), run(3));
    assert_ne!(run(3), run(4));
}

mod props {
    use super::*;
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    enum Op {
        Days(u32),
        Night,
        Maintain(usize),
        Repair(usize, bool),
        Role(usize, usize),
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (1u32..200).prop_map(Op::Days),
            Just(Op::Night),
            (0usize..6).prop_map(Op::Maintain),
            (0usize..6, any::<bool>()).prop_map(|(s, r)| Op::Repair(s, r)),
            (0usize..5, 0usize..4).prop_map(|(r, k)| Op::Role(r, k)),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn conditions_stay_in_range(seed in 0u64..1000, ops in prop::collection::vec(op(), 1..30)) {
            let mut t = Tuning::default();
            // Make failures common so repairs and leaks are exercised.
            for s in &mut t.house.systems { s.p0 *= 20.0; }
            let mut w = new_world(seed, &t);
            rich(&mut w);
            let attic = room_id(&w, "attic");
            add_booking(&mut w, attic, 0, 5000, BookingStatus::CheckedIn, 0.0, Archetype::Business);
            let roles = [RoomRole::Guest, RoomRole::Shared, RoomRole::Family, RoomRole::Storage];
            let mut day = 0u32;
            for o in ops {
                match o {
                    Op::Days(n) => for _ in 0..n { day_start(&mut w, &t, day); day_end(&mut w, &t, day); day += 1; },
                    Op::Night => day_end(&mut w, &t, day),
                    Op::Maintain(i) => { cmd(&mut w, &t, HouseCommand::Maintain(HouseSystem::ALL[i])); }
                    Op::Repair(i, r) => { cmd(&mut w, &t, HouseCommand::Repair { system: HouseSystem::ALL[i], replace: r }); }
                    Op::Role(r, k) => {
                        let room = w.house.rooms[r].id;
                        cmd(&mut w, &t, HouseCommand::SetRole { room, role: roles[k] });
                    }
                }
                for s in w.house.systems.values() {
                    prop_assert!((0.0..=100.0).contains(&s.condition));
                }
                for r in &w.house.rooms {
                    prop_assert!((0.0..=100.0).contains(&r.bed_condition));
                    prop_assert!((0.0..=10.0).contains(&r.cleanliness));
                }
                prop_assert!(w.house.area_used(&t.house) <= w.house.area_cap(&t.house) + 1e-9);
            }
        }
    }
}
