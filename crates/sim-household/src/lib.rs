//! # sim-household
//!
//! Family members, their five needs and harmony, the host's energy, stress, skills and
//! burnout, and the opening choice. Owns `World::household`
//! (`sim_core::domain::household`).
//!
//! When the rules run:
//!
//! * **07:00 every day** ([`host::wake`]): the host wakes. Sleep restores energy for the
//!   hours of the 23–07 window that were not cut ([`HouseholdState::cut_sleep`]).
//! * **Day end** ([`needs::nightly`], [`host::day_end`]): tonight's guests drain Privacy and
//!   Sleep, a room given up costs Space, published reviews move Pride, planned family time
//!   and days off happen, needs drift back, harmony follows the needs, bands and the crisis
//!   counter update, and the burnout rule runs.
//! * **Week end** ([`needs::weekly`]): Attention from host hours over 45, Space recovery,
//!   and `hours_week` resets. `hours_year` is reset by `sim-rules` at year end.
//!
//! [`HouseholdState::cut_sleep`]: sim_core::domain::household::HouseholdState::cut_sleep

pub mod commands;
pub mod host;
pub mod needs;

use sim_core::domain::house::RoomRole;
use sim_core::domain::household::{HostState, Skill, harmony_band};
use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, Tick, World};

/// The sim-household subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct HouseholdSystem;

impl Subsystem for HouseholdSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Household
    }
    /// Builds the default family and the host's starting stats, and records the rooms the
    /// family lives in (the house is built first, by `sim-house`).
    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        let tuning = ctx.tuning;
        let t = &tuning.household;
        let members = sim_content::presets::default_family(&mut world.ids, t.start_harmony);
        let host = members[0].id;
        world.household.members = members;
        world.household.cat = true;
        world.household.host = Some(HostState {
            member: host,
            energy: 100.0,
            stress: 10.0,
            skills: [
                Skill::Cooking,
                Skill::Cleaning,
                Skill::Hospitality,
                Skill::Admin,
                Skill::Diy,
            ]
            .into_iter()
            .map(|s| (s, (2, 0.0)))
            .collect(),
            hours_week: 0.0,
            hours_year: 0.0,
            high_stress_days: 0,
            burnout_until: None,
            burnouts: Vec::new(),
        });
        world.household.family_rooms = world
            .house
            .rooms
            .iter()
            .filter(|r| r.role == RoomRole::Family)
            .map(|r| r.id)
            .collect();
        let hh = &mut world.household;
        hh.bands = hh
            .members
            .iter()
            .map(|m| (m.id, harmony_band(m.harmony, &t.harmony_bands)))
            .collect();
        hh.household_band = harmony_band(hh.household_harmony(), &t.harmony_bands);
    }

    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {
        let wake = ctx.tuning.household.sleep_window.1;
        if ctx.now() == Tick::at(world.today(), wake, 0) {
            host::wake(world, ctx);
        }
    }

    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        needs::nightly(world, ctx);
        host::day_end(world, ctx);
    }

    fn on_week_end(&self, world: &mut World, ctx: &mut Ctx) {
        needs::weekly(world, ctx);
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Household(c) => commands::handle(world, c, ctx),
            _ => CommandOutcome::NotHandled,
        }
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    //! Shared test fixtures: a world with the Diemen house and the default family.
    use super::HouseholdSystem;
    use sim_core::domain::guests::{
        Archetype, Booking, BookingStatus, CancellationPolicy, Channel, Guest, GuestTraits, Lang,
        Segment,
    };
    use sim_core::domain::household::{MemberRole, Need};
    use sim_core::ids::{BookingId, GuestId, RequestId, RoomId};
    use sim_core::{Ctx, Day, NewGameConfig, SimEvent, Subsystem, Tuning, World};

    /// A new world with the house and the household set up.
    pub fn world(tuning: &Tuning) -> World {
        let mut w = World::new(NewGameConfig::default(), tuning);
        w.house = sim_content::presets::diemen_terraced(&mut w.ids);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(tuning, w.now(), &mut ev);
        HouseholdSystem.on_new_game(&mut w, &mut ctx);
        w
    }

    /// Room id by layout key.
    pub fn room(w: &World, key: &str) -> RoomId {
        w.house
            .rooms
            .iter()
            .find(|r| r.key == key)
            .expect("room")
            .id
    }

    /// Add a checked-in booking of `party` guests with `noise` in `room`.
    pub fn book(w: &mut World, room: RoomId, arrival: Day, nights: u32, party: u8, noise: f64) {
        let gid = GuestId(w.ids.next_raw());
        let bid = BookingId(w.ids.next_raw());
        w.demand.guests.insert(
            gid,
            Guest {
                id: gid,
                first_name: "Ada".into(),
                archetype: Archetype::CitySightseer,
                segment: Segment::Standard,
                lang: Lang::En,
                party,
                traits: GuestTraits {
                    noise,
                    ..GuestTraits::default()
                },
                need: None,
                wishlist: Vec::new(),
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
                arrival,
                nights,
                party,
                channel: Channel::PlatformA,
                prices: Vec::new(),
                extras: Default::default(),
                policy: CancellationPolicy::Moderate,
                status: BookingStatus::CheckedIn,
                messages: Vec::new(),
                ticket_warning: None,
                review_asked: false,
            },
        );
    }

    /// Run `f` with a fresh context at the world's current tick; return the events.
    pub fn run(
        w: &mut World,
        tuning: &Tuning,
        f: impl FnOnce(&mut World, &mut Ctx),
    ) -> Vec<SimEvent> {
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(tuning, w.now(), &mut ev);
        f(w, &mut ctx);
        ev
    }

    /// A need of the first member with `role`.
    pub fn need(w: &World, role: MemberRole, need: Need) -> f64 {
        w.household
            .members
            .iter()
            .find(|m| m.role == role)
            .expect("member")
            .needs[&need]
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;
    use proptest::prelude::*;
    use sim_core::domain::house::Upgrade;
    use sim_core::domain::household::{FamilyTime, HouseholdCommand, MemberRole, Need};
    use sim_core::{Day, Tuning};

    #[test]
    fn default_family_starts_at_harmony_70() {
        let t = Tuning::default();
        let w = world(&t);
        assert_eq!(w.household.members.len(), 4);
        for m in &w.household.members {
            assert_eq!(m.harmony, 70.0);
        }
        assert_eq!(w.household.household_harmony(), 70.0);
        assert_eq!(w.household.household_band, 70);
        // A quiet day with no guests keeps everyone at 70.
        let mut w2 = w.clone();
        run(&mut w2, &t, |w, c| HouseholdSystem.on_day_end(w, c));
        assert_eq!(w2.household.household_harmony(), 70.0);
    }

    #[test]
    fn household_harmony_weights_partner_04_children_03() {
        let t = Tuning::default();
        let mut w = world(&t);
        for m in &mut w.household.members {
            m.harmony = match m.role {
                MemberRole::Host => 0.0,
                MemberRole::Partner => 100.0,
                MemberRole::Teen => 50.0,
                MemberRole::Child => 0.0,
            };
        }
        // (0.4·100 + 0.3·50 + 0.3·0) / 1.0 = 55
        assert!((w.household.household_harmony() - 55.0).abs() < 1e-9);
    }

    #[test]
    fn engine_style_day_loop_is_stable_and_wakes_at_seven() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().energy = 20.0;
        for _ in 0..sim_core::time::TICKS_PER_DAY {
            run(&mut w, &t, |w, c| HouseholdSystem.on_tick(w, c));
            w.clock.now = w.clock.now.next();
        }
        // 8 hours × 9 = 72 → 92.
        assert!((w.household.host.as_ref().unwrap().energy - 92.0).abs() < 1e-9);
    }

    fn arb_cmd() -> impl Strategy<Value = HouseholdCommand> {
        prop_oneof![
            (0u32..10, 0usize..4).prop_map(|(d, k)| HouseholdCommand::PlanFamilyTime {
                kind: [
                    FamilyTime::Dinner,
                    FamilyTime::Day,
                    FamilyTime::Trip,
                    FamilyTime::Hobby
                ][k],
                day: Day(d),
            }),
            (0u32..10).prop_map(|d| HouseholdCommand::TakeDayOff(Day(d))),
            proptest::option::of(0i64..2000).prop_map(HouseholdCommand::SetTeenDeal),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]
        /// All needs and harmony stay in 0–100 whatever happens (GDD "Family and household").
        #[test]
        fn needs_and_harmony_stay_in_range(
            days in proptest::collection::vec(
                (0u8..5, 0.0f64..1.0, 0.0f64..90.0, 0.0f64..12.0, proptest::bool::ANY),
                1..40,
            ),
            cmds in proptest::collection::vec(arb_cmd(), 0..6),
            ext in -200.0f64..200.0,
        ) {
            let t = Tuning::default();
            let mut w = world(&t);
            let attic = room(&w, "attic");
            let small = room(&w, "small_bedroom");
            w.house.room_mut(attic).unwrap().role = sim_core::domain::house::RoomRole::Guest;
            w.house.upgrades.insert(Upgrade::TeenRoomMakeover);
            for c in &cmds {
                let pc = sim_core::PlayerCommand::Household(c.clone());
                run(&mut w, &t, |w, ctx| { HouseholdSystem.handle_command(w, &pc, ctx); });
            }
            for (i, (party, noise, hours, cut, give_up)) in days.iter().enumerate() {
                let today = Day(i as u32);
                w.clock.now = today.start();
                if *party > 0 {
                    book(&mut w, attic, today, 1, *party, *noise);
                }
                if *give_up {
                    w.house.room_mut(small).unwrap().role = sim_core::domain::house::RoomRole::Guest;
                }
                w.household.cut_sleep(*cut);
                w.household.adjust_need(None, Need::Pride, ext);
                w.household.host.as_mut().unwrap().hours_week = *hours;
                w.clock.now = sim_core::Tick::at(today, 7, 0);
                run(&mut w, &t, |w, c| HouseholdSystem.on_tick(w, c));
                w.clock.now = sim_core::Tick::at(today, 23, 50);
                run(&mut w, &t, |w, c| {
                    HouseholdSystem.on_day_end(w, c);
                    HouseholdSystem.on_week_end(w, c);
                });
                for m in &w.household.members {
                    prop_assert!((0.0..=100.0).contains(&m.harmony), "harmony {}", m.harmony);
                    for v in m.needs.values() {
                        prop_assert!((0.0..=100.0).contains(v), "need {v}");
                    }
                }
                let h = w.household.host.as_ref().unwrap();
                prop_assert!((0.0..=100.0).contains(&h.energy));
                prop_assert!((0.0..=100.0).contains(&h.stress));
            }
        }
    }
}
