//! Nightly factor samples (GDD "Stay score", factor table).
//!
//! At the end of each day every open stay that sleeps in the house tonight gets one sample
//! each for Comfort, Quiet, Amenities, Location and Value, plus a Cleanliness sample from the
//! room state the next morning (the house has already worn the room for tonight when this
//! runs). Breakfast, Host and the check-in Cleanliness sample come from `sim-ops`.

use sim_core::domain::calendar::Weather;
use sim_core::domain::guests::{Booking, BookingStatus, Segment};
use sim_core::domain::house::{HouseState, HouseSystem, Room, Upgrade};
use sim_core::domain::household::{MemberRole, MemberTrait};
use sim_core::domain::stay::{FactTag, StayFactor, StayRecord, StayTuning};
use sim_core::ids::BookingId;
use sim_core::{Cents, Ctx, World};

/// Comfort 0–10: bed tier, decor, bed wear, and temperature against the weather.
/// Returns the value and a temperature fact (`TooHot`/`TooCold`) if one applied.
pub fn comfort(
    t: &StayTuning,
    room: &Room,
    weather: Option<&Weather>,
    heating_broken: bool,
) -> (f64, Option<FactTag>) {
    let mut v = match room.bed_tier {
        Some(tier) => t.comfort_bed[tier.level() as usize],
        None => t.comfort_no_bed,
    };
    v += room
        .decor_tier
        .map_or(0.0, |d| t.comfort_decor[d.level() as usize]);
    if room.bed_tier.is_some() && room.bed_condition < t.bed_worn_below && t.bed_worn_below > 0.0 {
        let worn = (t.bed_worn_below - room.bed_condition.max(0.0)) / t.bed_worn_below;
        v -= t.bed_worn_max_penalty * worn;
    }
    let mut fact = None;
    if let Some(w) = weather {
        if w.temp_max_c >= t.hot_temp_c && !room.ac {
            v -= if w.heatwave {
                t.heatwave_no_ac_penalty
            } else {
                t.hot_no_ac_penalty
            };
            fact = Some(FactTag::TooHot);
        } else if w.temp_max_c <= t.cold_temp_c && heating_broken {
            v -= t.cold_no_heating_penalty;
            fact = Some(FactTag::TooCold);
        }
    }
    (v.clamp(0.0, 10.0), fact)
}

/// Noise sources for one guest on one night.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoiseInputs {
    /// Insulation condition 0–100.
    pub insulation: f64,
    /// The guest's room is soundproofed.
    pub soundproofed: bool,
    /// Noise traits (0–1) of the other guest parties sleeping in the house.
    pub other_guests: Vec<f64>,
    /// Children in the household.
    pub children: u32,
    /// Children with the early-riser trait.
    pub early_risers: u32,
    /// Event multiplier E tonight (street noise).
    pub event_mult: f64,
}

/// Quiet 0–10 and the noise facts (`ThinWalls`, `NoisyKids`) that cost at least
/// `quiet_noise_fact_at`.
pub fn quiet(t: &StayTuning, n: &NoiseInputs) -> (f64, Vec<FactTag>) {
    let ins = 1.0 - n.insulation.clamp(0.0, 100.0) / 100.0;
    let others: f64 = n
        .other_guests
        .iter()
        .map(|x| x.clamp(0.0, 1.0))
        .sum::<f64>()
        * t.quiet_other_guest_noise;
    let kids =
        n.children as f64 * t.quiet_child_noise + n.early_risers as f64 * t.quiet_early_riser_noise;
    let street = (n.event_mult - 1.0).max(0.0) * t.quiet_event_noise;
    let bonus = if n.soundproofed {
        t.quiet_soundproof_bonus
    } else {
        0.0
    };
    let v = t.quiet_base - ins * t.quiet_insulation_slope - others - kids - street + bonus;
    let mut facts = Vec::new();
    if others >= t.quiet_noise_fact_at {
        facts.push(FactTag::ThinWalls);
    }
    if kids >= t.quiet_noise_fact_at {
        facts.push(FactTag::NoisyKids);
    }
    (v.clamp(0.0, 10.0), facts)
}

/// Amenities 0–10: desk, bikes, en-suite vs shared bathroom, plumbing.
///
/// Wi-Fi is scored once only, by the house's `WeakWifi` note (weak attic signal −0.5, broken
/// Wi-Fi −0.5 or −2 for business guests). Here a weak or broken signal is recorded as a
/// `WeakWifi` fact for review tags, with no score effect. Floors at or above
/// `weak_floor` (the house's `weak_wifi_floor`) are weak without mesh. Also returns
/// `SharedBathroom` as a fact when the room has no en-suite.
pub fn amenities(
    t: &StayTuning,
    room: &Room,
    house: &HouseState,
    weak_floor: u8,
) -> (f64, Vec<FactTag>) {
    let mut v = t.amen_base;
    if room.en_suite {
        v += t.amen_en_suite;
    }
    if room.desk {
        v += t.amen_desk;
    }
    if house.bikes > 0 {
        v += t.amen_bikes;
    }
    if house.is_broken(HouseSystem::Plumbing) {
        v -= t.amen_plumbing_broken;
    }
    let mut facts = Vec::new();
    if house.is_broken(HouseSystem::Wifi)
        || (room.floor >= weak_floor && !house.has_upgrade(Upgrade::MeshWifi))
    {
        facts.push(FactTag::WeakWifi);
    }
    if !room.en_suite {
        facts.push(FactTag::SharedBathroom);
    }
    (v.clamp(0.0, 10.0), facts)
}

/// Tags that count as a good local tip for the Location factor.
pub const TIP_TAGS: [FactTag; 4] = [
    FactTag::GreatTip,
    FactTag::KeukenhofTip,
    FactTag::TicketTip,
    FactTag::EasyTransit,
];

/// Location 0–10: the house's base (Diemen-Noord 7.5) plus good local tips so far.
pub fn location(t: &StayTuning, rec: &StayRecord) -> f64 {
    let tips = rec
        .notes
        .iter()
        .filter(|n| TIP_TAGS.contains(&n.tag))
        .count() as f64;
    (t.location_base + (tips * t.location_tip_bonus).min(t.location_tip_max)).clamp(0.0, 10.0)
}

/// Fair price per night `P_fair = P_ref,seg · q · √E`: the median willingness to pay of the
/// guest's segment at a neutral rating of 8 (GDD "Will they book?"). `sim-demand` has no
/// fair-price helper yet, so it lives here.
pub fn fair_price(p_ref: Cents, quality: f64, event_mult: f64) -> Cents {
    let p = p_ref.0 as f64 * quality.max(0.0) * event_mult.max(0.0).sqrt();
    if p.is_finite() {
        Cents(p.round().max(1.0) as i64)
    } else {
        p_ref
    }
}

/// Value 0–10: `clamp(8 + 6 (P_fair − P) / P_fair, 0, 10)` (GDD "Stay score").
pub fn value(t: &StayTuning, price: Cents, fair: Cents) -> f64 {
    let (base, slope) = t.value_base_slope;
    if fair.0 <= 0 {
        return base.clamp(0.0, 10.0);
    }
    let f = fair.0 as f64;
    (base + slope * (f - price.0 as f64) / f).clamp(0.0, 10.0)
}

/// One night's samples and facts for one stay.
struct NightSamples {
    booking: BookingId,
    samples: Vec<(StayFactor, f64, f64)>,
    facts: Vec<FactTag>,
}

fn night_for(world: &World, ctx: &Ctx, b: &Booking, rec: &StayRecord) -> Option<NightSamples> {
    let tuning = ctx.tuning;
    let t = &tuning.stay;
    let today = world.today();
    let room = world.house.room(b.room)?;
    let guest = world.demand.guests.get(&b.guest);
    let mut samples = Vec::with_capacity(6);
    let mut facts = Vec::new();

    let heating_broken = world.house.is_broken(HouseSystem::Heating);
    let (c, f) = comfort(t, room, world.calendar.weather_on(today), heating_broken);
    samples.push((StayFactor::Comfort, c, 1.0));
    facts.extend(f);

    let e = world.calendar.event_mult(today);
    let noise = NoiseInputs {
        insulation: world
            .house
            .systems
            .get(&HouseSystem::Insulation)
            .map_or(100.0, |s| s.condition),
        soundproofed: room.soundproofed,
        other_guests: world
            .demand
            .bookings
            .values()
            .filter(|o| {
                o.id != b.id
                    && o.room != b.room
                    && o.status == BookingStatus::CheckedIn
                    && o.covers_night(today)
            })
            .map(|o| {
                world
                    .demand
                    .guests
                    .get(&o.guest)
                    .map_or(0.0, |g| g.traits.noise)
            })
            .collect(),
        children: world
            .household
            .members
            .iter()
            .filter(|m| m.role == MemberRole::Child)
            .count() as u32,
        early_risers: world
            .household
            .members
            .iter()
            .filter(|m| m.role == MemberRole::Child && m.traits.contains(&MemberTrait::EarlyRiser))
            .count() as u32,
        event_mult: e,
    };
    let (q, fs) = quiet(t, &noise);
    samples.push((StayFactor::Quiet, q, 1.0));
    facts.extend(fs);

    let (a, fs) = amenities(t, room, &world.house, tuning.house.weak_wifi_floor);
    samples.push((StayFactor::Amenities, a, 1.0));
    facts.extend(fs);

    samples.push((StayFactor::Location, location(t, rec), 1.0));

    let seg = guest.map_or(Segment::Standard, |g| g.segment);
    let p_ref = ctx
        .tuning
        .demand
        .p_ref
        .get(seg.index())
        .copied()
        .unwrap_or(Cents::euros(105));
    let fair = fair_price(p_ref, room.quality(), e);
    let price = b.price_on(today).unwrap_or_else(|| b.average_nightly());
    samples.push((StayFactor::Value, value(t, price, fair), 1.0));

    samples.push((
        StayFactor::Cleanliness,
        room.cleanliness.clamp(0.0, 10.0),
        t.cleanliness_morning_weight,
    ));

    Some(NightSamples {
        booking: b.id,
        samples,
        facts,
    })
}

/// Day-end hook: sample every open stay that sleeps in the house tonight, in booking order.
pub fn nightly(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    let nights: Vec<NightSamples> = world
        .stay
        .open
        .iter()
        .filter_map(|(id, rec)| {
            let b = world.demand.bookings.get(id)?;
            if b.status != BookingStatus::CheckedIn || !b.covers_night(today) {
                return None;
            }
            night_for(world, ctx, b, rec)
        })
        .collect();
    for n in nights {
        if let Some(rec) = world.stay.open.get_mut(&n.booking) {
            for (f, v, w) in n.samples {
                rec.sample(f, v, w);
            }
            for tag in n.facts {
                rec.fact(tag);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::house::{RoomRole, Tier};
    use sim_core::ids::RoomId;

    fn room() -> Room {
        Room {
            id: RoomId(1),
            key: "attic".into(),
            name: "Attic".into(),
            floor: 2,
            area_m2: 15.0,
            role: RoomRole::Guest,
            en_suite: false,
            bed_tier: Some(Tier::Good),
            decor_tier: Some(Tier::Good),
            desk: false,
            ac: false,
            soundproofed: false,
            bed_condition: 100.0,
            cleanliness: 8.0,
            closed_until: None,
            nights_since_turnover: 0,
        }
    }

    fn weather(temp: f64, heatwave: bool) -> Weather {
        Weather {
            temp_max_c: temp,
            heatwave,
            ..Weather::default()
        }
    }

    #[test]
    fn comfort_by_tier_and_wear() {
        let t = StayTuning::default();
        let r = room();
        assert!((comfort(&t, &r, None, false).0 - 8.3).abs() < 1e-9);
        let mut basic = room();
        basic.bed_tier = Some(Tier::Basic);
        basic.decor_tier = Some(Tier::Basic);
        assert!((comfort(&t, &basic, None, false).0 - 7.0).abs() < 1e-9);
        let mut worn = room();
        worn.bed_condition = 25.0; // halfway below 50: −1
        assert!((comfort(&t, &worn, None, false).0 - 7.3).abs() < 1e-9);
    }

    #[test]
    fn heatwave_without_ac_costs_two() {
        let t = StayTuning::default();
        let mut r = room();
        let (v, f) = comfort(&t, &r, Some(&weather(31.0, true)), false);
        assert!((v - 6.3).abs() < 1e-9);
        assert_eq!(f, Some(FactTag::TooHot));
        let (v, f) = comfort(&t, &r, Some(&weather(28.0, false)), false);
        assert!((v - 7.3).abs() < 1e-9);
        assert_eq!(f, Some(FactTag::TooHot));
        r.ac = true;
        let (v, f) = comfort(&t, &r, Some(&weather(31.0, true)), false);
        assert!((v - 8.3).abs() < 1e-9);
        assert_eq!(f, None);
    }

    #[test]
    fn cold_only_hurts_with_broken_heating() {
        let t = StayTuning::default();
        let r = room();
        assert_eq!(comfort(&t, &r, Some(&weather(2.0, false)), false).1, None);
        let (v, f) = comfort(&t, &r, Some(&weather(2.0, false)), true);
        assert!((v - 5.3).abs() < 1e-9);
        assert_eq!(f, Some(FactTag::TooCold));
    }

    #[test]
    fn quiet_sources_and_soundproofing() {
        let t = StayTuning::default();
        let calm = NoiseInputs {
            insulation: 100.0,
            event_mult: 1.0,
            ..NoiseInputs::default()
        };
        assert_eq!(quiet(&t, &calm), (9.0, vec![]));
        let busy = NoiseInputs {
            insulation: 50.0,        // −1
            other_guests: vec![0.8], // −2
            children: 1,             // −0.3
            early_risers: 1,         // −1
            event_mult: 2.0,         // −0.5
            ..NoiseInputs::default()
        };
        let (v, f) = quiet(&t, &busy);
        assert!((v - 4.2).abs() < 1e-9);
        assert_eq!(f, vec![FactTag::ThinWalls, FactTag::NoisyKids]);
        let proofed = NoiseInputs {
            soundproofed: true,
            ..busy
        };
        assert!((quiet(&t, &proofed).0 - 6.2).abs() < 1e-9);
    }

    #[test]
    fn amenities_wifi_and_bathroom() {
        let t = StayTuning::default();
        let mut h = HouseState::default();
        let r = room();
        let w = FactTag::WeakWifi;
        let sb = FactTag::SharedBathroom;
        // Attic without mesh: same Amenities as a lower room (the house's note scores the
        // weak signal), but tagged WeakWifi.
        assert_eq!(amenities(&t, &r, &h, 2), (7.0, vec![w, sb]));
        let mut low = room();
        low.floor = 1;
        assert_eq!(amenities(&t, &low, &h, 2), (7.0, vec![sb]));
        h.systems.insert(
            HouseSystem::Wifi,
            sim_core::domain::house::SystemState {
                broken_since: Some(sim_core::Day(0)),
                ..Default::default()
            },
        );
        assert_eq!(amenities(&t, &low, &h, 2), (7.0, vec![w, sb]));
        h.systems.clear();
        h.upgrades.insert(Upgrade::MeshWifi);
        h.bikes = 1;
        let mut nice = room();
        nice.en_suite = true;
        nice.desk = true;
        assert_eq!(amenities(&t, &nice, &h, 2), (9.5, vec![]));
    }

    #[test]
    fn location_counts_tips_up_to_cap() {
        let t = StayTuning::default();
        let mut rec = StayRecord::default();
        assert_eq!(location(&t, &rec), 7.5);
        let note = |tag| sim_core::domain::stay::StayNote {
            tag,
            delta: 0.3,
            handled: false,
        };
        rec.notes.push(note(FactTag::GreatTip));
        rec.notes.push(note(FactTag::Cat));
        assert_eq!(location(&t, &rec), 8.0);
        for _ in 0..5 {
            rec.notes.push(note(FactTag::KeukenhofTip));
        }
        assert_eq!(location(&t, &rec), 9.0);
    }

    #[test]
    fn value_formula_matches_gdd() {
        let t = StayTuning::default();
        let fair = Cents::euros(100);
        assert_eq!(value(&t, Cents::euros(100), fair), 8.0);
        assert!((value(&t, Cents::euros(120), fair) - 6.8).abs() < 1e-9);
        assert!((value(&t, Cents::euros(80), fair) - 9.2).abs() < 1e-9);
        assert_eq!(value(&t, Cents::euros(300), fair), 0.0);
        assert_eq!(value(&t, Cents::euros(10), fair), 10.0);
    }

    #[test]
    fn fair_price_is_median_wtp_at_rating_8() {
        assert_eq!(fair_price(Cents::euros(105), 1.0, 1.0), Cents::euros(105));
        assert_eq!(fair_price(Cents::euros(100), 1.2, 1.0), Cents::euros(120));
        // ×2.5 concert night supports about +58%.
        assert_eq!(fair_price(Cents::euros(100), 1.0, 2.5), Cents(15_811));
    }
}
