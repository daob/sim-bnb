//! Applying card effects to the world. GDD: "Event cards" (choices with fixed effects and a
//! seeded risk).
//!
//! Every write to another feature's state here is one that `docs/work-breakdown.md`
//! ("Who writes what") gives to EVT-1: ledger lines, stay notes, host energy and stress,
//! member harmony, `Room::closed_until`, system condition, goodwill, municipality attitude,
//! complaints and `events.demand_mods`. Values are clamped to 0–100 and non-finite inputs
//! are ignored, so state never holds NaN.

use sim_core::domain::events::{Deck, Effect, EventCard, EventsEvent};
use sim_core::domain::house::RoomRole;
use sim_core::domain::rules::{Complaint, RulesEvent};
use sim_core::event::SimEventKind;
use sim_core::ids::BookingId;
use sim_core::money::{Account, Cents};
use sim_core::{Ctx, World};

/// Severity of a complaint opened by a card (1–3; cards open the mildest kind).
const CARD_COMPLAINT_SEVERITY: u8 = 1;

/// Add `delta` to a 0–100 value, ignoring non-finite deltas.
fn bump(value: &mut f64, delta: f64) {
    if delta.is_finite() {
        *value = (*value + delta).clamp(0.0, 100.0);
    }
}

/// The ledger account for a card's plain cash effect: house repairs go to maintenance,
/// everything else to `Other`.
pub fn cash_account(card: &EventCard, amount: Cents) -> Account {
    if card.deck == Deck::House && amount.0 < 0 {
        Account::Maintenance
    } else {
        Account::Other
    }
}

/// A fine scaled by the difficulty's fine multiplier (Cosy ×0.5), rounded to the cent.
pub fn scaled_fine(amount: Cents, fine_mult: f64) -> Cents {
    let bp = if fine_mult.is_finite() {
        (fine_mult.max(0.0) * 10_000.0).round() as i64
    } else {
        10_000
    };
    amount.mul_bp(bp)
}

/// Apply one effect of `card`. `booking` is the affected stay, if the card has one.
pub fn apply(
    world: &mut World,
    ctx: &mut Ctx,
    card: &EventCard,
    booking: Option<BookingId>,
    effect: &Effect,
) {
    let today = world.today();
    match effect {
        Effect::Cash(amount) => {
            if amount.0 != 0 {
                world.post(cash_account(card, *amount), *amount, card.key.clone());
            }
        }
        Effect::Fine(amount) => {
            let d = world.events.difficulty as usize;
            let mult = ctx.tuning.events.difficulty.get(d).map_or(1.0, |t| t.2);
            let fine = scaled_fine(*amount, mult);
            if fine.0 != 0 {
                world.post(Account::Fines, fine, card.key.clone());
            }
        }
        Effect::Harmony(role, delta) => {
            for m in world
                .household
                .members
                .iter_mut()
                .filter(|m| role.is_none_or(|r| m.role == r))
            {
                bump(&mut m.harmony, *delta);
            }
        }
        Effect::Stress(delta) => {
            if let Some(h) = world.household.host.as_mut() {
                bump(&mut h.stress, *delta);
            }
        }
        Effect::Energy(delta) => {
            if let Some(h) = world.household.host.as_mut() {
                bump(&mut h.energy, *delta);
            }
        }
        Effect::Goodwill(delta) => bump(&mut world.rules.goodwill, *delta),
        Effect::Attitude(delta) => bump(&mut world.rules.municipality, *delta),
        Effect::StayDelta(delta, tag) => {
            if let Some(b) = booking
                && delta.is_finite()
            {
                world.stay.note(b, *tag, *delta);
            }
        }
        Effect::CloseRoom(days) => {
            if *days == 0 {
                return;
            }
            let room = booking
                .and_then(|b| world.demand.bookings.get(&b))
                .map(|b| b.room)
                .or_else(|| {
                    world
                        .house
                        .rooms
                        .iter()
                        .filter(|r| r.role == RoomRole::Guest)
                        .map(|r| r.id)
                        .min()
                });
            if let Some(r) = room.and_then(|id| world.house.room_mut(id)) {
                let until = today.plus(*days);
                r.closed_until = Some(r.closed_until.map_or(until, |d| d.max(until)));
            }
        }
        Effect::Demand(mult, days) => {
            if *days > 0 && mult.is_finite() && *mult > 0.0 {
                world.events.demand_mods.push((*mult, today.plus(days - 1)));
            }
        }
        Effect::System(system, delta) => {
            if let Some(s) = world.house.systems.get_mut(system) {
                bump(&mut s.condition, *delta);
            }
        }
        Effect::Complaint(kind) => {
            let id = world.ids.complaint();
            world.rules.complaints.push(Complaint {
                id,
                kind: kind.clone(),
                severity: CARD_COMPLAINT_SEVERITY,
                opened: today,
                resolved: None,
            });
            ctx.emit(SimEventKind::Rules(RulesEvent::ComplaintOpened(id)));
        }
        Effect::Inspection(days) => {
            let due = today.plus(*days);
            let due = world.events.inspection_due.map_or(due, |d| d.min(due));
            world.events.inspection_due = Some(due);
            ctx.emit(SimEventKind::Events(EventsEvent::InspectionTriggered(due)));
        }
    }
}

/// Apply a list of effects in order.
pub fn apply_all(
    world: &mut World,
    ctx: &mut Ctx,
    card: &EventCard,
    booking: Option<BookingId>,
    effects: &[Effect],
) {
    for e in effects {
        apply(world, ctx, card, booking, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::tests::{guest_world, notification};
    use sim_core::domain::house::HouseSystem;
    use sim_core::domain::household::MemberRole;
    use sim_core::domain::stay::FactTag;
    use sim_core::time::Day;
    use sim_core::{SimEvent, Tuning};

    fn run(world: &mut World, card: &EventCard, booking: Option<BookingId>, e: Effect) {
        let tuning = Tuning::default();
        let mut events: Vec<SimEvent> = Vec::new();
        let mut ctx = Ctx::new(&tuning, world.now(), &mut events);
        apply(world, &mut ctx, card, booking, &e);
    }

    #[test]
    fn cash_posts_to_ledger_by_deck() {
        let (mut w, b) = guest_world(1);
        let mut card = notification("x", Deck::House, vec![]);
        let before = w.cash();
        run(&mut w, &card, Some(b), Effect::Cash(Cents::euros(-150)));
        assert_eq!(w.cash(), before - Cents::euros(150));
        assert_eq!(cash_account(&card, Cents(-1)), Account::Maintenance);
        card.deck = Deck::Temptations;
        assert_eq!(cash_account(&card, Cents(-1)), Account::Other);
    }

    #[test]
    fn fines_scale_with_difficulty() {
        let (mut w, _) = guest_world(1);
        let card = notification("x", Deck::Regulatory, vec![]);
        w.events.difficulty = sim_core::domain::events::Difficulty::Cosy;
        let before = w.cash();
        run(&mut w, &card, None, Effect::Fine(Cents::euros(-1500)));
        assert_eq!(w.cash(), before - Cents::euros(750));
        assert_eq!(scaled_fine(Cents::euros(-1500), 1.0), Cents::euros(-1500));
    }

    #[test]
    fn harmony_stress_energy_clamp() {
        let (mut w, _) = guest_world(1);
        let card = notification("x", Deck::Family, vec![]);
        run(
            &mut w,
            &card,
            None,
            Effect::Harmony(Some(MemberRole::Teen), -500.0),
        );
        for m in &w.household.members {
            let expect = if m.role == MemberRole::Teen {
                0.0
            } else {
                70.0
            };
            assert_eq!(m.harmony, expect);
        }
        run(&mut w, &card, None, Effect::Harmony(None, 50.0));
        assert!(w.household.members.iter().all(|m| m.harmony <= 100.0));
        run(&mut w, &card, None, Effect::Stress(f64::NAN));
        run(&mut w, &card, None, Effect::Stress(200.0));
        run(&mut w, &card, None, Effect::Energy(-200.0));
        let h = w.household.host.as_ref().unwrap();
        assert_eq!((h.stress, h.energy), (100.0, 0.0));
    }

    #[test]
    fn community_and_rules_writes() {
        let (mut w, _) = guest_world(1);
        let card = notification("x", Deck::Community, vec![]);
        run(&mut w, &card, None, Effect::Goodwill(-80.0));
        run(&mut w, &card, None, Effect::Attitude(55.0));
        assert_eq!(w.rules.goodwill, 0.0);
        assert_eq!(w.rules.municipality, 100.0);
        run(&mut w, &card, None, Effect::Complaint("parking".into()));
        assert_eq!(w.rules.complaints.len(), 1);
        assert_eq!(w.rules.complaints[0].kind, "parking");
        run(&mut w, &card, None, Effect::Inspection(14));
        run(&mut w, &card, None, Effect::Inspection(7));
        run(&mut w, &card, None, Effect::Inspection(30));
        assert_eq!(w.events.inspection_due, Some(Day(7)));
    }

    #[test]
    fn stay_room_demand_system() {
        let (mut w, b) = guest_world(1);
        let card = notification("x", Deck::House, vec![]);
        run(
            &mut w,
            &card,
            Some(b),
            Effect::StayDelta(-2.0, FactTag::Leak),
        );
        let notes = &w.stay.open[&b].notes;
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].tag, notes[0].delta), (FactTag::Leak, -2.0));

        run(&mut w, &card, Some(b), Effect::CloseRoom(3));
        run(&mut w, &card, Some(b), Effect::CloseRoom(1));
        let room = w.demand.bookings[&b].room;
        assert_eq!(w.house.room(room).unwrap().closed_until, Some(Day(3)));
        // Without a booking, the first guest room closes.
        let mut w2 = guest_world(1).0;
        run(&mut w2, &card, None, Effect::CloseRoom(2));
        assert!(
            w2.house
                .rooms
                .iter()
                .any(|r| r.closed_until == Some(Day(2)))
        );

        run(&mut w, &card, None, Effect::Demand(1.8, 7));
        run(&mut w, &card, None, Effect::Demand(0.5, 0));
        assert_eq!(w.events.demand_mods, vec![(1.8, Day(6))]);
        assert_eq!(w.events.demand_mult(Day(6)), 1.8);
        assert_eq!(w.events.demand_mult(Day(7)), 1.0);

        run(
            &mut w,
            &card,
            None,
            Effect::System(HouseSystem::Boiler, -500.0),
        );
        assert_eq!(w.house.systems[&HouseSystem::Boiler].condition, 0.0);
        run(
            &mut w,
            &card,
            None,
            Effect::System(HouseSystem::Boiler, 30.0),
        );
        assert_eq!(w.house.systems[&HouseSystem::Boiler].condition, 30.0);
    }
}
