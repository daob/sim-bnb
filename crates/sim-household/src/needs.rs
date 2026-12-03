//! Family needs, harmony, bands and the crisis counter.
//! GDD: "Family and household" (Needs and what moves them, Thresholds, Traits).

use sim_core::domain::house::{RoomRole, Upgrade};
use sim_core::domain::household::{
    FamilyTime, HouseholdEvent, HouseholdTuning, Member, MemberRole, MemberTrait, Need,
    OpeningChoice, clamp_0_100, harmony_band,
};
use sim_core::{Ctx, Day, SimEventKind, World};

fn emit(ctx: &mut Ctx, e: HouseholdEvent) {
    ctx.emit(SimEventKind::Household(e));
}

/// Add `delta` to one need of a member, clamped to 0–100.
pub fn bump(m: &mut Member, need: Need, delta: f64) {
    let v = m.needs.entry(need).or_insert(70.0);
    *v = clamp_0_100(*v + delta);
}

/// Non-host members, in household order.
fn family(members: &mut [Member]) -> impl Iterator<Item = &mut Member> {
    members.iter_mut().filter(|m| m.role != MemberRole::Host)
}

/// What tonight's guests do to the family.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tonight {
    /// Guests sleeping in the house.
    pub guests: u32,
    /// A guest room without en-suite is occupied, so guests use the family bathroom.
    pub shared_bathroom: bool,
    /// Σ party × guest noise, with soundproofed rooms scaled down.
    pub noise: f64,
}

/// Guests sleeping in the house on the night of `day`, in booking-id order.
pub fn tonight(world: &World, day: Day, t: &HouseholdTuning) -> Tonight {
    let mut out = Tonight::default();
    for b in world.demand.in_house_on(day) {
        out.guests += b.party as u32;
        let room = world.house.room(b.room);
        if room.is_none_or(|r| !r.en_suite) {
            out.shared_bathroom = true;
        }
        let noise = world
            .demand
            .guests
            .get(&b.guest)
            .map_or(0.0, |g| g.traits.noise.clamp(0.0, 1.0));
        let mult = if room.is_some_and(|r| r.soundproofed) {
            t.soundproof_noise_mult
        } else {
            1.0
        };
        out.noise += b.party as f64 * noise * mult;
    }
    out
}

/// Share of Privacy loss left after the restorers (family doorbell, family lounge, quiet
/// hours). GDD "Needs": Privacy is restored by these.
pub fn privacy_mult(world: &World, t: &HouseholdTuning) -> f64 {
    let (door, lounge, quiet) = t.privacy_cuts;
    let mut m = 1.0;
    if world.house.upgrades.contains(&Upgrade::FamilyDoorbell) {
        m *= 1.0 - door;
    }
    if world.house.upgrades.contains(&Upgrade::FamilyLounge) {
        m *= 1.0 - lounge;
    }
    if world.household.quiet_hours.is_some() {
        m *= 1.0 - quiet;
    }
    m.max(0.0)
}

/// Trait multiplier on a member's Privacy loss from guests.
fn trait_privacy_mult(m: &Member, t: &HouseholdTuning) -> f64 {
    let mut k = 1.0;
    if m.traits.contains(&MemberTrait::Chatterbox) {
        k *= t.chatterbox_privacy_mult;
    }
    if m.traits.contains(&MemberTrait::Shy) {
        k *= t.shy_privacy_mult;
    }
    k
}

/// Space: a room the family lived in that now has another role costs −30 Space once for
/// every family member; a room that becomes Family again is tracked again. The teen room
/// makeover gives the teen Space once.
fn space_changes(world: &mut World, t: &HouseholdTuning) {
    let mut given_up = 0u32;
    let rooms = &world.house.rooms;
    let hh = &mut world.household;
    for r in rooms {
        let tracked = hh.family_rooms.contains(&r.id);
        if tracked && r.role != RoomRole::Family {
            hh.family_rooms.remove(&r.id);
            given_up += 1;
        } else if !tracked && r.role == RoomRole::Family {
            hh.family_rooms.insert(r.id);
        }
    }
    for m in family(&mut hh.members) {
        bump(m, Need::Space, -t.space_room_given_up * given_up as f64);
    }
    if !hh.makeover_applied && world.house.upgrades.contains(&Upgrade::TeenRoomMakeover) {
        hh.makeover_applied = true;
        for m in family(&mut hh.members).filter(|m| m.role == MemberRole::Teen) {
            bump(m, Need::Space, t.makeover_space);
        }
    }
}

/// Pride from reviews that go public today: +1 per 9+ review, a loss per bad review.
fn pride_from_reviews(world: &mut World, day: Day, t: &HouseholdTuning) {
    let mut delta = 0.0;
    for r in world.stay.reviews.iter().filter(|r| r.publish == day) {
        if r.score >= t.pride_good_review_min {
            delta += t.pride_good_review;
        } else if r.score < t.pride_bad_review_below {
            delta -= t.pride_bad_review;
        }
    }
    if delta != 0.0 {
        for m in family(&mut world.household.members) {
            bump(m, Need::Pride, delta);
        }
    }
}

/// Planned family time for `day` happens: Attention for each family member, stress relief
/// for the host (−5 per hour; hobby −8). A trip goes ahead even if guests booked in after it
/// was planned: with no resident at home that is the host's breach, which `sim-rules` sees
/// in tonight's checks (GDD "Resident present"). So today's plans stay in
/// `HouseholdState::planned` until the next day end, after the Rules day-end hook has run;
/// earlier plans are dropped.
fn family_time(world: &mut World, day: Day, t: &HouseholdTuning) {
    let hh = &mut world.household;
    let due: Vec<FamilyTime> = hh
        .planned
        .iter()
        .filter(|(d, _)| *d == day)
        .map(|(_, k)| *k)
        .collect();
    hh.planned.retain(|(d, _)| *d >= day);
    for kind in due {
        let (hours, attention, relief) = match kind {
            FamilyTime::Dinner => (t.family_time[0].0, t.family_time[0].1, None),
            FamilyTime::Day => (t.family_time[1].0, t.family_time[1].1, None),
            FamilyTime::Trip => (t.family_time[2].0, t.family_time[2].1, None),
            FamilyTime::Hobby => (0.0, 0.0, Some(t.stress_hobby)),
        };
        for m in family(&mut hh.members) {
            bump(m, Need::Attention, attention);
        }
        if let Some(host) = hh.host.as_mut() {
            host.add_stress(-relief.unwrap_or(t.stress_per_family_hour * hours));
        }
    }
}

/// Needs (except Space) drift back toward the baseline; harmony follows the mean of the
/// five needs. Emits [`HouseholdEvent::HarmonyBand`] when a member changes band.
fn harmony(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.household;
    let mut changed = Vec::new();
    let hh = &mut world.household;
    for m in family(&mut hh.members) {
        for need in Need::ALL {
            if need != Need::Space {
                let v = m.needs.entry(need).or_insert(t.need_baseline);
                *v = clamp_0_100(*v + t.need_recovery_rate * (t.need_baseline - *v));
            }
        }
        let target = Need::ALL
            .iter()
            .map(|n| m.needs.get(n).copied().unwrap_or(t.need_baseline))
            .sum::<f64>()
            / Need::ALL.len() as f64;
        m.harmony = clamp_0_100(m.harmony + t.harmony_follow_rate * (target - m.harmony));
        let band = harmony_band(m.harmony, &t.harmony_bands);
        if hh.bands.insert(m.id, band) != Some(band) {
            changed.push((m.id, band));
        }
    }
    for (member, band) in changed {
        emit(ctx, HouseholdEvent::HarmonyBand { member, band });
    }
}

/// Household-level thresholds: a drop under 25 draws the family crisis card once; each day
/// under 10 counts toward the family closing the B&B (`crisis_days`, read by PRG-1).
fn crisis(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.household;
    let hh = &mut world.household;
    let h = hh.household_harmony();
    let band = harmony_band(h, &t.harmony_bands);
    if band < t.crisis_band && hh.household_band >= t.crisis_band {
        emit(ctx, HouseholdEvent::FamilyCrisis);
    }
    hh.household_band = band;
    if h < t.crisis_harmony {
        hh.crisis_days += 1;
    } else {
        hh.crisis_days = 0;
    }
}

/// Day-end needs pass. Runs after the last tick, so `today`'s night is the one starting now.
pub fn nightly(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.household;
    let today = world.today();
    space_changes(world, t);

    let night = tonight(world, today, t);
    let privacy = t.privacy_per_guest_night * night.guests as f64 * privacy_mult(world, t);
    for m in family(&mut world.household.members) {
        bump(m, Need::Privacy, -privacy * trait_privacy_mult(m, t));
        if m.role == MemberRole::Teen && night.shared_bathroom {
            let k = if m.traits.contains(&MemberTrait::Private) {
                t.private_trait_mult
            } else {
                1.0
            };
            bump(m, Need::Privacy, -t.teen_shared_bathroom_night * k);
        }
        bump(m, Need::Sleep, -t.sleep_noise_per_guest_night * night.noise);
    }

    pride_from_reviews(world, today, t);
    family_time(world, today, t);
    harmony(world, ctx);
    crisis(world, ctx);
}

/// Week-end pass: Attention drops by 1 per host hour over 45 (−5 per extra 5 hours; a kept
/// part-time job counts), Space recovers +2 toward the baseline, and `hours_week` resets.
pub fn weekly(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.household;
    let hh = &mut world.household;
    let Some(host) = hh.host.as_mut() else {
        return;
    };
    let job = if hh.opening == Some(OpeningChoice::PartTimeJob) {
        t.part_time_job_hours
    } else {
        0.0
    };
    let over = (host.hours_week + job - t.attention_free_hours).max(0.0);
    host.hours_week = 0.0;
    for m in family(&mut hh.members) {
        bump(m, Need::Attention, -t.attention_per_extra_hour * over);
        let space = m
            .needs
            .get(&Need::Space)
            .copied()
            .unwrap_or(t.need_baseline);
        if space < t.need_baseline {
            bump(
                m,
                Need::Space,
                t.space_per_week.min(t.need_baseline - space),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use sim_core::domain::stay::Review;
    use sim_core::ids::{BookingId, GuestId, ReviewId};
    use sim_core::{Tuning, domain::guests::Channel};

    fn end_day(w: &mut World, t: &Tuning) -> Vec<sim_core::SimEvent> {
        run(w, t, nightly)
    }

    #[test]
    fn sixty_hour_week_drops_partner_attention() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().hours_week = 60.0;
        run(&mut w, &t, weekly);
        // 15 hours over 45 → −15 (−5 per extra 5 hours).
        assert_eq!(need(&w, MemberRole::Partner, Need::Attention), 55.0);
        assert_eq!(w.household.host.as_ref().unwrap().hours_week, 0.0);
        // A 45-hour week costs nothing.
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().hours_week = 45.0;
        run(&mut w, &t, weekly);
        assert_eq!(need(&w, MemberRole::Partner, Need::Attention), 70.0);
    }

    #[test]
    fn part_time_job_hours_count_for_attention() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.opening = Some(OpeningChoice::PartTimeJob);
        w.household.host.as_mut().unwrap().hours_week = 30.0;
        run(&mut w, &t, weekly);
        // 30 + 20 job hours = 50 → −5.
        assert_eq!(need(&w, MemberRole::Child, Need::Attention), 65.0);
    }

    #[test]
    fn hours_year_is_not_reset_weekly() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().hours_year = 100.0;
        run(&mut w, &t, weekly);
        assert_eq!(w.household.host.as_ref().unwrap().hours_year, 100.0);
    }

    #[test]
    fn guests_drain_privacy_and_teen_bathroom() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        let attic = room(&w, "attic");
        book(&mut w, attic, Day(0), 2, 2, 0.0);
        end_day(&mut w, &t);
        // Partner: −1 per guest night × 2 guests.
        assert_eq!(need(&w, MemberRole::Partner, Need::Privacy), 68.0);
        // Teen: −2 privacy, −2 shared bathroom.
        assert_eq!(need(&w, MemberRole::Teen, Need::Privacy), 66.0);
        // Chatterbox child: half the privacy loss.
        assert_eq!(need(&w, MemberRole::Child, Need::Privacy), 69.0);
        // En-suite removes the bathroom loss; the doorbell cuts privacy loss by 25%.
        let mut w = world(&t);
        w.house.room_mut(attic).unwrap().en_suite = true;
        w.house.upgrades.insert(Upgrade::FamilyDoorbell);
        book(&mut w, attic, Day(0), 1, 2, 0.0);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Teen, Need::Privacy), 68.5);
    }

    #[test]
    fn private_teen_hates_sharing_the_bathroom() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        for m in &mut w.household.members {
            if m.role == MemberRole::Teen {
                m.traits = vec![MemberTrait::Private];
            }
        }
        let attic = room(&w, "attic");
        book(&mut w, attic, Day(0), 1, 1, 0.0);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Teen, Need::Privacy), 65.0);
    }

    #[test]
    fn noisy_guests_cost_sleep_unless_soundproofed() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        let attic = room(&w, "attic");
        book(&mut w, attic, Day(0), 1, 2, 1.0);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Partner, Need::Sleep), 66.0);
        let mut w = world(&t);
        w.house.room_mut(attic).unwrap().soundproofed = true;
        book(&mut w, attic, Day(0), 1, 2, 1.0);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Partner, Need::Sleep), 68.0);
    }

    #[test]
    fn giving_up_a_room_costs_space_once_then_recovers_weekly() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        let small = room(&w, "small_bedroom");
        w.house.room_mut(small).unwrap().role = RoomRole::Guest;
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Child, Need::Space), 40.0);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Child, Need::Space), 40.0);
        // Converting storage (the attic) is not giving up a family room.
        let attic = room(&w, "attic");
        w.house.room_mut(attic).unwrap().role = RoomRole::Guest;
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Child, Need::Space), 40.0);
        for _ in 0..3 {
            run(&mut w, &t, weekly);
        }
        assert_eq!(need(&w, MemberRole::Child, Need::Space), 46.0);
        for _ in 0..20 {
            run(&mut w, &t, weekly);
        }
        assert_eq!(need(&w, MemberRole::Child, Need::Space), 70.0);
    }

    #[test]
    fn teen_makeover_gives_space_once() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        w.household
            .adjust_need(Some(MemberRole::Teen), Need::Space, -30.0);
        w.house.upgrades.insert(Upgrade::TeenRoomMakeover);
        end_day(&mut w, &t);
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Teen, Need::Space), 60.0);
    }

    fn review(id: u32, score: f64, publish: Day) -> Review {
        Review {
            id: ReviewId(id),
            booking: BookingId(0),
            guest: GuestId(0),
            channel: Channel::PlatformA,
            written: Day(0),
            publish,
            score,
            factors: Default::default(),
            tags: Vec::new(),
            text: None,
            reply: None,
        }
    }

    #[test]
    fn pride_from_published_reviews() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        w.stay.reviews = vec![
            review(1, 9.4, Day(0)),
            review(2, 9.0, Day(0)),
            review(3, 8.0, Day(0)),
            review(4, 9.8, Day(1)),
        ];
        end_day(&mut w, &t);
        assert_eq!(need(&w, MemberRole::Partner, Need::Pride), 72.0);
        w.stay.reviews.push(review(5, 4.0, Day(0)));
        end_day(&mut w, &t);
        // Again +2 for the two 9+ reviews of today, −3 for the bad one.
        assert_eq!(need(&w, MemberRole::Partner, Need::Pride), 71.0);
    }

    #[test]
    fn family_time_restores_attention_and_stress() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        w.household.host.as_mut().unwrap().stress = 50.0;
        w.household.planned = vec![
            (Day(0), FamilyTime::Dinner),
            (Day(0), FamilyTime::Day),
            (Day(0), FamilyTime::Hobby),
            (Day(1), FamilyTime::Trip),
        ];
        end_day(&mut w, &t);
        // +3 dinner, +10 day.
        assert_eq!(need(&w, MemberRole::Teen, Need::Attention), 83.0);
        // −5 (1 h dinner), −20 (4 h day), −8 hobby.
        assert_eq!(w.household.host.as_ref().unwrap().stress, 17.0);
        // Today's plans stay listed until the next day end (for the Rules checks).
        assert_eq!(w.household.planned.len(), 4);
        w.clock.now = Day(1).start();
        end_day(&mut w, &t);
        assert_eq!(w.household.planned, vec![(Day(1), FamilyTime::Trip)]);
    }

    #[test]
    fn a_trip_with_guests_goes_ahead_and_stays_visible_tonight() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        let attic = room(&w, "attic");
        book(&mut w, attic, Day(0), 1, 1, 0.0);
        w.household.planned = vec![(Day(0), FamilyTime::Trip)];
        end_day(&mut w, &t);
        // The family went: +25 Attention.
        assert_eq!(need(&w, MemberRole::Child, Need::Attention), 95.0);
        // Tonight's trip is still listed for the Rules day-end check, then dropped.
        assert_eq!(w.household.planned, vec![(Day(0), FamilyTime::Trip)]);
        w.clock.now = Day(1).start();
        end_day(&mut w, &t);
        assert!(w.household.planned.is_empty());
    }

    #[test]
    fn harmony_follows_needs_and_emits_bands_and_crisis() {
        let t = Tuning::default();
        let mut w = world(&t);
        for need in Need::ALL {
            w.household.adjust_need(None, need, -70.0);
        }
        let mut bands = Vec::new();
        let mut crisis_cards = 0;
        for d in 0..40 {
            w.clock.now = Day(d).start();
            for e in end_day(&mut w, &t) {
                match e.kind {
                    SimEventKind::Household(HouseholdEvent::HarmonyBand { band, .. }) => {
                        bands.push(band)
                    }
                    SimEventKind::Household(HouseholdEvent::FamilyCrisis) => crisis_cards += 1,
                    _ => {}
                }
            }
            // Keep the needs at zero.
            for need in Need::ALL {
                w.household.adjust_need(None, need, -100.0);
            }
        }
        // Three members pass 40, 25, 10 and 0 on the way down.
        for b in [40, 25, 10, 0] {
            assert_eq!(bands.iter().filter(|x| **x == b).count(), 3, "band {b}");
        }
        assert_eq!(crisis_cards, 1);
        assert!(w.household.household_harmony() < 10.0);
        assert!(w.household.crisis_days > 0);
        // Recovering resets the crisis counter.
        for m in &mut w.household.members {
            m.harmony = 50.0;
        }
        end_day(&mut w, &t);
        assert_eq!(w.household.crisis_days, 0);
    }

    #[test]
    fn quiet_hours_cut_privacy_loss() {
        let mut t = Tuning::default();
        t.household.need_recovery_rate = 0.0;
        let mut w = world(&t);
        w.household.quiet_hours = Some((22, 7));
        assert!((privacy_mult(&w, &t.household) - 0.8).abs() < 1e-12);
    }
}
