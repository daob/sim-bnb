//! The booking lifecycle (GDD "Demand and booking model": cancellation policy, no-shows,
//! channels, repeat guests; work breakdown DEM-2 and "Shared contracts").
//!
//! When a booking is confirmed, [`on_confirmed`] draws its fate on `StreamId::Demand` (a
//! cancel draw and when it is checked, a no-show draw, its pre-arrival messages, a double
//! booking) and puts its steps on `DemandState::agenda`. Each tick [`tick`] runs the steps
//! that are due, in (tick, booking, step) order:
//!
//! - **Cancel check** in the second half of the lead time (messages come in the first half),
//!   before the arrival window: the guest cancels if the fixed draw is
//!   below policy rate × reply multiplier (×0.6 / ×0.8 / ×1.3). Late if within the policy's
//!   window; RUL-2 posts the late payout when it sees `Cancelled { late: true }`.
//! - **00:00 arrival day**: 2% no-shows (RUL-2 charges the first night with a card on
//!   file), otherwise `ArrivalDue`. OPS-1 checks the guest in during the arrival window.
//! - **23:00 arrival day**: a booking still `Confirmed` is checked in by the fallback and
//!   gets a `CheckInWait` incident and a nachtregister gap (`RulesState::record_nachtregister_gap`).
//! - **00:00 / 11:00 departure day**: `DepartureDue`, then `CheckedIn` → `CheckedOut`.
//!
//! Also here: moving bookings out of closed rooms (or host-cancelling them), double
//! bookings without a channel manager, noise complaints and repeat guests.

use crate::messages;
use crate::requests::{open_rooms, stay_blocker};
use crate::wtp;
use sim_core::domain::guests::{
    Archetype, BookingPlan, BookingStatus, Channel, DemandEvent, DemandTuning, LifecycleStep,
    MessageTopic, SpecialNeed,
};
use sim_core::domain::rules::Complaint;
use sim_core::ids::{BookingId, GuestId, RoomId};
use sim_core::math::clamp_finite;
use sim_core::rng::{chance, range_inclusive, unit, weighted_index};
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{Ctx, Day, SimEventKind, StreamId, Tick, World};

fn emit(ctx: &mut Ctx, e: DemandEvent) {
    ctx.emit(SimEventKind::Demand(e));
}

/// Draw a new booking's fate and schedule its steps. Called right after confirmation.
pub fn on_confirmed(world: &mut World, ctx: &mut Ctx, id: BookingId) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let Some(b) = world.demand.bookings.get(&id) else {
        return;
    };
    let (arrival, room) = (b.arrival, b.room);
    let (chattiness, diet) = world.demand.guests.get(&b.guest).map_or((0.0, false), |g| {
        let diet = matches!(g.need, Some(SpecialNeed::Diet | SpecialNeed::Allergy));
        (g.traits.chattiness, diet)
    });
    let now = world.now();
    let window_end = Tick::at(arrival, t.arrival_window_hour, 0);
    let span = window_end.0.saturating_sub(now.0);
    let n_msgs = message_count(t, chattiness);
    let mut topic_w = t.message_topic_weights;
    if !diet {
        topic_w[MessageTopic::Diet as usize] = 0.0;
    }

    let rng = world.rng.stream(StreamId::Demand);
    let cancel_u = unit(rng);
    // Messages come in the first half of the lead time and the cancel check in the second,
    // so the host's replies can move the cancel rate.
    let half = span / 2;
    let cancel_at = Tick(now.0 + half + (unit(rng) * (span - half) as f64) as u64);
    let no_show_u = unit(rng);
    let double_u = unit(rng);
    let mut msgs = Vec::new();
    for _ in 0..n_msgs {
        let at = Tick(now.0 + (unit(rng) * half as f64) as u64);
        let topic =
            weighted_index(rng, &topic_w).map_or(MessageTopic::SmallTalk, |i| MessageTopic::ALL[i]);
        msgs.push((at, topic));
    }

    let d = &mut world.demand;
    if span > 0 {
        d.agenda.insert((cancel_at, id, LifecycleStep::CancelCheck));
        for (at, topic) in msgs {
            d.agenda.insert((at, id, LifecycleStep::Message(topic)));
        }
    }
    let plan = BookingPlan {
        cancel_u,
        no_show_u,
        ..BookingPlan::inert()
    };
    schedule(world, t, id, plan);

    let listed = world.demand.channels.values().filter(|l| l.listed).count() as f64;
    let p_double = t.double_booking_per_channel * (listed - 1.0).max(0.0);
    if !world.demand.channel_manager && double_u < p_double {
        emit(ctx, DemandEvent::DoubleBooking { booking: id });
        move_or_cancel(world, ctx, id, room, "double_booking");
    }
}

/// Pre-arrival messages for a guest: 0–4 by chattiness (GDD "Pre-arrival messaging").
pub fn message_count(t: &DemandTuning, chattiness: f64) -> u32 {
    let c = clamp_finite(chattiness, 0.0, 1.0, 0.0);
    ((c * (t.max_messages + 1) as f64) as u32).min(t.max_messages)
}

/// Put a booking's arrival, check-in, departure and check-out steps on the agenda.
fn schedule(world: &mut World, t: &DemandTuning, id: BookingId, plan: BookingPlan) {
    let now = world.now();
    let Some(b) = world.demand.bookings.get(&id) else {
        return;
    };
    let dep = b.departure();
    let arrive = b.arrival.start().max(now);
    let fallback = Tick::at(b.arrival, t.fallback_checkin_hour, 0).max(arrive);
    let dep_day = dep.start().max(fallback);
    let checkout = Tick::at(dep, t.checkout_hour, 0).max(dep_day);
    let d = &mut world.demand;
    d.agenda.insert((arrive, id, LifecycleStep::ArrivalDay));
    d.agenda
        .insert((fallback, id, LifecycleStep::FallbackCheckIn));
    d.agenda.insert((dep_day, id, LifecycleStep::DepartureDay));
    d.agenda.insert((checkout, id, LifecycleStep::CheckOut));
    d.plans.insert(id, plan);
}

/// Give live bookings that did not come through the inbox (tests, older saves) an inert
/// plan, so they still check in and out. Called at day start.
pub fn adopt_unplanned(world: &mut World, ctx: &Ctx) {
    let ids: Vec<BookingId> = world
        .demand
        .bookings
        .values()
        .filter(|b| {
            matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            )
        })
        .filter(|b| !world.demand.plans.contains_key(&b.id))
        .map(|b| b.id)
        .collect();
    for id in ids {
        schedule(world, &ctx.tuning.demand, id, BookingPlan::inert());
    }
}

/// Booking left the lifecycle (any end state): drop its bookkeeping.
fn finish(world: &mut World, id: BookingId) {
    let d = &mut world.demand;
    d.plans.remove(&id);
    d.arriving.remove(&id);
    d.notes_due.remove(&id);
}

fn set_status(world: &mut World, id: BookingId, status: BookingStatus) {
    if let Some(b) = world.demand.bookings.get_mut(&id) {
        b.status = status;
    }
}

fn status(world: &World, id: BookingId) -> Option<BookingStatus> {
    world.demand.bookings.get(&id).map(|b| b.status)
}

/// Run everything due this tick. Called from `on_tick`.
pub fn tick(world: &mut World, ctx: &mut Ctx) {
    let now = world.now();
    while let Some(&(at, id, step)) = world.demand.agenda.first() {
        if at > now {
            break;
        }
        world.demand.agenda.pop_first();
        run_step(world, ctx, id, step);
    }
    // OPS-1 checks guests in during the arrival window; notice it here.
    let arriving: Vec<BookingId> = world.demand.arriving.iter().copied().collect();
    for id in arriving {
        match status(world, id) {
            Some(BookingStatus::Confirmed) => {}
            Some(BookingStatus::CheckedIn) => mark_checked_in(world, id, false),
            _ => {
                world.demand.arriving.remove(&id);
            }
        }
    }
    messages::apply_due_notes(world, ctx);
    rehouse_closed(world, ctx);
    let t = &ctx.tuning.demand;
    if now.tick_of_day() == Tick::at(Day(0), t.fallback_checkin_hour, 0).0 as u32 {
        noise_complaints(world, ctx);
    }
}

fn run_step(world: &mut World, ctx: &mut Ctx, id: BookingId, step: LifecycleStep) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let Some(st) = status(world, id) else {
        return;
    };
    let today = world.today();
    match (step, st) {
        (LifecycleStep::CancelCheck, BookingStatus::Confirmed) => cancel_check(world, ctx, id),
        (LifecycleStep::Message(topic), BookingStatus::Confirmed) => {
            messages::deliver(world, ctx, id, topic)
        }
        (LifecycleStep::ArrivalDay, BookingStatus::Confirmed) => {
            let u = world.demand.plans.get(&id).map_or(1.0, |p| p.no_show_u);
            if u < t.no_show_rate {
                set_status(world, id, BookingStatus::NoShow);
                finish(world, id);
                emit(ctx, DemandEvent::NoShow(id));
            } else {
                world.demand.arriving.insert(id);
                emit(ctx, DemandEvent::ArrivalDue(id));
            }
        }
        (LifecycleStep::FallbackCheckIn, BookingStatus::Confirmed) => {
            set_status(world, id, BookingStatus::CheckedIn);
            mark_checked_in(world, id, true);
            // Nobody did the check-in, so nobody made the nachtregister entry.
            world.rules.record_nachtregister_gap();
            emit(ctx, DemandEvent::LateCheckIn(id));
        }
        (LifecycleStep::FallbackCheckIn, BookingStatus::CheckedIn) => {
            if world
                .demand
                .plans
                .get(&id)
                .is_some_and(|p| p.fallback.is_none())
            {
                mark_checked_in(world, id, false);
            }
        }
        (LifecycleStep::DepartureDay, BookingStatus::CheckedIn) => {
            emit(ctx, DemandEvent::DepartureDue(id));
        }
        (LifecycleStep::CheckOut, BookingStatus::CheckedIn)
            if world.demand.bookings[&id].departure() <= today =>
        {
            check_out(world, ctx, id);
        }
        _ => {}
    }
}

fn check_out(world: &mut World, ctx: &mut Ctx, id: BookingId) {
    set_status(world, id, BookingStatus::CheckedOut);
    finish(world, id);
    emit(ctx, DemandEvent::CheckedOut(id));
}

/// Record a check-in (by OPS-1 or the fallback): the wishlist is now known, and the
/// check-in notes go to the stay as soon as STY-1 opens it.
fn mark_checked_in(world: &mut World, id: BookingId, fallback: bool) {
    let d = &mut world.demand;
    if let Some(p) = d.plans.get_mut(&id) {
        p.fallback = Some(fallback);
    }
    d.arriving.remove(&id);
    d.notes_due.insert(id);
    if let Some(g) = d.bookings.get(&id).and_then(|b| d.guests.get_mut(&b.guest)) {
        g.wishlist_known = true;
    }
}

/// The guest's cancel roll: fixed draw against policy rate × reply multiplier.
fn cancel_check(world: &mut World, ctx: &mut Ctx, id: BookingId) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let now = world.now();
    let (Some(b), Some(plan)) = (world.demand.bookings.get(&id), world.demand.plans.get(&id))
    else {
        return;
    };
    let (_, rate, window, _) = t.policies[b.policy.index()];
    let tier = messages::reply_tier(b, now, t);
    let p = clamp_finite(rate * messages::cancel_mult(tier, t), 0.0, 1.0, rate);
    if plan.cancel_u >= p {
        return;
    }
    let days_before = now.day().days_until(b.arrival);
    let late = window > 0 && days_before <= window as i64;
    set_status(world, id, BookingStatus::Cancelled { late });
    finish(world, id);
    emit(ctx, DemandEvent::BookingCancelled { booking: id, late });
}

/// First guest room (in id order) other than `except` that is bookable, unblocked and free
/// on every night in `from..to`.
fn free_room(world: &World, except: RoomId, from: Day, to: Day) -> Option<RoomId> {
    let mut rooms: Vec<RoomId> = world.house.rooms.iter().map(|r| r.id).collect();
    rooms.sort();
    rooms.into_iter().filter(|&r| r != except).find(|&r| {
        let Some(room) = world.house.room(r) else {
            return false;
        };
        (from.0..to.0).map(Day).all(|d| {
            room.bookable_on(d)
                && !world.progress.closed_on(d)
                && !world.demand.is_blocked(r, d)
                && !world.demand.room_taken_on(r, d)
        })
    })
}

/// Move a live booking out of `room` for its remaining nights, or end it: an in-house
/// guest who already slept here leaves early (stay ends, nights cut to those stayed);
/// anyone else is host-cancelled. No refund line is needed because room revenue is only
/// posted night by night for checked-in guests (RUL-2), so nothing was prepaid. The GDD
/// gives no rating or goodwill penalty for a host cancellation.
pub fn move_or_cancel(world: &mut World, ctx: &mut Ctx, id: BookingId, room: RoomId, why: &str) {
    let today = world.today();
    let Some(b) = world.demand.bookings.get(&id) else {
        return;
    };
    let from = b.arrival.max(today);
    let to = b.departure();
    let (arrival, st) = (b.arrival, b.status);
    if let Some(to_room) = free_room(world, room, from, to) {
        if let Some(b) = world.demand.bookings.get_mut(&id) {
            b.room = to_room;
        }
        emit(
            ctx,
            DemandEvent::BookingMoved {
                booking: id,
                from: room,
                to: to_room,
            },
        );
        return;
    }
    let stayed = arrival.days_until(today).max(0) as u32;
    if st == BookingStatus::CheckedIn && stayed > 0 {
        if let Some(b) = world.demand.bookings.get_mut(&id) {
            b.nights = stayed;
            b.prices.truncate(stayed as usize);
        }
        check_out(world, ctx, id);
    } else {
        set_status(world, id, BookingStatus::HostCancelled);
        finish(world, id);
        emit(
            ctx,
            DemandEvent::HostCancelled {
                booking: id,
                reason: why.into(),
            },
        );
    }
}

/// Bookings whose room is closed (`Room::closed_until`, or the whole B&B under doctor's
/// orders, `ProgressState::closed_until`) on a night they still hold move to another free
/// room, or end (see [`move_or_cancel`]).
fn rehouse_closed(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    let bnb_closed = world.progress.closed_until.filter(|&c| c > today);
    let closed: Vec<(RoomId, Day)> = world
        .house
        .rooms
        .iter()
        .filter_map(|r| {
            r.closed_until
                .filter(|&c| c > today)
                .max(bnb_closed)
                .map(|c| (r.id, c))
        })
        .collect();
    if closed.is_empty() {
        return;
    }
    let hit: Vec<(BookingId, RoomId)> = world
        .demand
        .plans
        .keys()
        .filter_map(|id| world.demand.bookings.get(id))
        .filter(|b| {
            matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            )
        })
        .filter_map(|b| {
            let first = b.arrival.max(today);
            closed
                .iter()
                .find(|(r, c)| *r == b.room && first < *c && first < b.departure())
                .map(|(r, _)| (b.id, *r))
        })
        .collect();
    for (id, room) in hit {
        let why = if world.progress.closed_on(today) {
            "bnb_closed"
        } else {
            "room_closed"
        };
        move_or_cancel(world, ctx, id, room, why);
    }
}

/// At 23:00, each in-house guest with a high noise trait may draw a neighbour complaint
/// (GDD "Social play": noisy guests lower the neighbours' goodwill).
fn noise_complaints(world: &mut World, ctx: &mut Ctx) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    let event_night = world.calendar.event_mult(today) > 1.0;
    let guests: Vec<(BookingId, f64)> = world
        .demand
        .in_house_on(today)
        .filter(|b| b.status == BookingStatus::CheckedIn)
        .filter_map(|b| {
            let g = world.demand.guests.get(&b.guest)?;
            let mut p = t.noise_complaint_chance * g.traits.noise;
            if event_night && g.archetype == Archetype::EventGoer {
                p *= t.noise_event_goer_mult;
            }
            let noisy = g.traits.noise >= t.noise_complaint_threshold;
            Some((b.id, if noisy { p } else { 0.0 }))
        })
        .collect();
    for (id, p) in guests {
        // One draw per in-house guest, so the stream does not depend on who is noisy.
        if !chance(world.rng.stream(StreamId::Demand), p) {
            continue;
        }
        let r = &mut world.rules;
        r.goodwill = clamp_finite(r.goodwill - t.noise_goodwill_loss, 0.0, 100.0, 0.0);
        let cid = world.ids.complaint();
        world.rules.complaints.push(Complaint {
            id: cid,
            kind: "noise".into(),
            severity: 1,
            opened: today,
            resolved: None,
        });
        emit(ctx, DemandEvent::NoiseComplaint(id));
    }
}

/// Repeat guests (GDD "Repeat guests and word of mouth"): each review scoring 9+ adds
/// +0.01 own-website visibility and has a 15% chance that the guest asks again, direct,
/// within 18 months. Called at day start; also sends the repeat requests that are due.
pub fn repeat_guests(world: &mut World, ctx: &mut Ctx) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    let fresh: Vec<(BookingId, GuestId)> = world
        .stay
        .reviews
        .iter()
        .filter(|r| r.score >= t.repeat_min_score)
        .filter(|r| !world.demand.repeat_rolled.contains(&r.booking))
        .map(|r| (r.booking, r.guest))
        .collect();
    for (booking, guest) in fresh {
        let d = &mut world.demand;
        d.repeat_rolled.insert(booking);
        d.website_visibility =
            (d.website_visibility + t.repeat_website_bonus).min(t.website_visibility_max);
        let rng = world.rng.stream(StreamId::Demand);
        let again = chance(rng, t.repeat_chance);
        let delay = range_inclusive(rng, 1, t.repeat_within_days.max(1) as i64) as u32;
        if again {
            world.demand.repeat_due.insert((today.plus(delay), guest));
        }
    }
    while let Some(&(day, guest)) = world.demand.repeat_due.first() {
        if day > today {
            break;
        }
        world.demand.repeat_due.pop_first();
        repeat_request(world, ctx, guest);
    }
}

/// A returning guest asks for a new stay on the own website, in the first open room that
/// fits, at the quoted price (they already like the place).
fn repeat_request(world: &mut World, ctx: &mut Ctx, earlier: GuestId) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let Some(old) = world.demand.guests.get(&earlier).cloned() else {
        return;
    };
    let Some(spec) = t.archetypes.iter().find(|a| a.archetype == old.archetype) else {
        return;
    };
    let today = world.today();
    let rng = world.rng.stream(StreamId::Demand);
    let lead = range_inclusive(rng, spec.lead_days.0 as i64, spec.lead_days.1 as i64) as u32;
    let nights = range_inclusive(rng, spec.nights.0 as i64, spec.nights.1 as i64) as u32;
    let arrival = today.plus(lead);
    let rooms: Vec<(RoomId, f64)> = open_rooms(world)
        .iter()
        .map(|r| (r.id, r.quality()))
        .collect();
    let Some((room, q, prices)) = rooms.into_iter().find_map(|(room, q)| {
        let p = world.demand.pricing.get(&room)?;
        if nights < p.min_stay || stay_blocker(world, t, room, arrival, nights, old.party).is_some()
        {
            return None;
        }
        Some((room, q, wtp::quote(p, &world.clock, arrival, nights)))
    }) else {
        return;
    };
    let e = world.calendar.event_mult(arrival);
    let median = wtp::wtp_median(t, old.segment, q, world.stay.rating, e);
    let raw = wtp::sample_wtp(world.rng.stream(StreamId::Demand), t, median);
    let wtp = wtp::effective_wtp(raw, 1.0).max(wtp::average(&prices));
    let gid = world.ids.guest();
    let guest = sim_core::domain::guests::Guest {
        id: gid,
        wishlist_known: false,
        repeat_of: Some(earlier),
        ..old
    };
    world.demand.guests.insert(gid, guest);
    let id = world.ids.request();
    let expires = Tick(world.now().0 + t.request_ttl_hours as u64 * TICKS_PER_HOUR as u64);
    world
        .demand
        .requests
        .push(sim_core::domain::guests::BookingRequest {
            id,
            guest: gid,
            room,
            arrival,
            nights,
            channel: Channel::OwnWebsite,
            prices,
            wtp,
            expires,
        });
    emit(ctx, DemandEvent::RequestReceived(id));
    crate::requests::instant_book(world, ctx, id);
}
