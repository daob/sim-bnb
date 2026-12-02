//! Nightly room wear and house fact-tags for open stays.
//!
//! * Cleanliness drops each occupied night, faster with untidy guests.
//! * Beds lose 1 condition per 10 occupied nights (GDD "Furnishing tiers").
//! * Open stays get a `ColdShower` note while the boiler is broken and a `WeakWifi` note in
//!   a high room without mesh Wi-Fi, or while the Wi-Fi is broken (business guests −2).

use sim_core::domain::guests::{Archetype, BookingStatus};
use sim_core::domain::house::{HouseSystem, Upgrade};
use sim_core::domain::stay::FactTag;
use sim_core::ids::BookingId;
use sim_core::math::clamp_finite;
use sim_core::{Ctx, World};

/// A guest booking sleeping in the house tonight.
struct Sleeper {
    booking: BookingId,
    room: sim_core::ids::RoomId,
    tidiness: f64,
    business: bool,
}

fn sleepers(world: &World) -> Vec<Sleeper> {
    let today = world.today();
    world
        .demand
        .bookings
        .values()
        .filter(|b| b.status == BookingStatus::CheckedIn && b.covers_night(today))
        .map(|b| {
            let guest = world.demand.guests.get(&b.guest);
            Sleeper {
                booking: b.id,
                room: b.room,
                tidiness: guest.map_or(0.5, |g| g.traits.tidiness),
                business: guest.is_some_and(|g| g.archetype == Archetype::Business),
            }
        })
        .collect()
}

fn has_note(world: &World, booking: BookingId, tag: FactTag) -> bool {
    world
        .stay
        .open
        .get(&booking)
        .is_some_and(|r| r.notes.iter().any(|n| n.tag == tag))
}

/// Run at day end: wear rooms that were slept in and add fact-tag notes.
pub fn night(world: &mut World, ctx: &mut Ctx) {
    let t = &ctx.tuning.house;
    let boiler_broken = world.house.is_broken(HouseSystem::Boiler);
    let wifi_broken = world.house.is_broken(HouseSystem::Wifi);
    let mesh = world.house.has_upgrade(Upgrade::MeshWifi);
    for s in sleepers(world) {
        let mut high_floor = false;
        if let Some(r) = world.house.room_mut(s.room) {
            let decay = t.cleanliness_decay_base
                + t.cleanliness_decay_untidy * (1.0 - clamp_finite(s.tidiness, 0.0, 1.0, 1.0));
            r.cleanliness = clamp_finite(r.cleanliness - decay, 0.0, 10.0, r.cleanliness);
            r.nights_since_turnover = r.nights_since_turnover.saturating_add(1);
            if r.bed_tier.is_some() {
                r.bed_condition = clamp_finite(
                    r.bed_condition - t.bed_wear_per_night,
                    0.0,
                    100.0,
                    r.bed_condition,
                );
            }
            high_floor = r.floor >= t.weak_wifi_floor;
        }
        if boiler_broken && !has_note(world, s.booking, FactTag::ColdShower) {
            world
                .stay
                .note(s.booking, FactTag::ColdShower, t.cold_shower_delta);
        }
        let weak = wifi_broken || (high_floor && !mesh);
        if weak && !has_note(world, s.booking, FactTag::WeakWifi) {
            let delta = if wifi_broken && s.business {
                t.wifi_down_business_delta
            } else {
                t.weak_wifi_delta
            };
            world.stay.note(s.booking, FactTag::WeakWifi, delta);
        }
    }
}
