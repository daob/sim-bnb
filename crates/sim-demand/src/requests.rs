//! Daily request generation, the inbox and the player's answers
//! (GDD "Demand and booking model"; work breakdown DEM-1).
//!
//! Each day, for each open, bookable guest room (in id order), the number of new requests is
//! Poisson with mean Σ over archetypes a and lead times L of
//! `day_factor · night_mult(today + L) · share_a(today + L) / |lead range of a|`.
//! Summed over generation days, that gives Λ(d) requests for every first night d, with lead
//! times uniform over each archetype's range. Each candidate then draws its party, nights,
//! channel and WTP on `StreamId::Demand`. It becomes a request only if the room is free and
//! bookable on every night, the house stays within the guest cap, the stay meets the minimum
//! and the average quoted price is ≤ WTP × policy × channel acceptance.

use crate::guests::{GuestSeed, archetype_weights, draw_guest};
use crate::{rate, wtp};
use sim_core::domain::guests::{
    Booking, BookingRequest, BookingStatus, Channel, ChannelListing, DemandCommand, DemandEvent,
    DemandTuning, RoomPricing,
};
use sim_core::domain::house::{Room, RoomRole};
use sim_core::ids::{RequestId, RoomId};
use sim_core::rng::{poisson, range_inclusive, weighted_index};
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{CommandOutcome, Ctx, Day, SimEventKind, StreamId, Tick, World};

/// Rooms that can receive requests now: guest role, furnished with a bed, priced and open.
/// Sorted by id. Closures for single nights are checked per request.
pub fn open_rooms(world: &World) -> Vec<&Room> {
    let mut rooms: Vec<&Room> = world
        .house
        .rooms
        .iter()
        .filter(|r| r.role == RoomRole::Guest && r.bed_tier.is_some())
        .filter(|r| world.demand.pricing.get(&r.id).is_some_and(|p| p.open))
        .collect();
    rooms.sort_by_key(|r| r.id);
    rooms
}

/// Why a stay cannot be booked in a room, as a reason key. `None` if it can.
pub fn stay_blocker(
    world: &World,
    t: &DemandTuning,
    room: RoomId,
    arrival: Day,
    nights: u32,
    party: u8,
) -> Option<&'static str> {
    if nights == 0 {
        return Some("no_nights");
    }
    if party as u32 > t.max_guests {
        return Some("guest_cap");
    }
    let Some(r) = world.house.room(room) else {
        return Some("unknown_room");
    };
    for i in 0..nights {
        let night = arrival.plus(i);
        if !r.bookable_on(night) {
            return Some("room_not_bookable");
        }
        if world.progress.closed_on(night) {
            // Doctor's orders (PRG-1): the whole B&B is closed.
            return Some("bnb_closed");
        }
        if world.demand.is_blocked(room, night) {
            return Some("night_blocked");
        }
        if world.demand.room_taken_on(room, night) {
            return Some("room_taken");
        }
        if world.demand.guests_on(night) + party as u32 > t.max_guests {
            return Some("guest_cap");
        }
    }
    None
}

/// One (archetype, lead time) cell of the daily request rate.
#[derive(Debug, Clone, Copy)]
struct Cell {
    arch: usize,
    lead: u32,
}

/// Generate today's requests. Called at the start of each day.
pub fn generate_daily(world: &mut World, ctx: &mut Ctx) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    let factor = rate::day_factor(world, t, today);
    if factor <= 0.0 || !factor.is_finite() {
        return;
    }
    let rooms: Vec<(RoomId, f64)> = open_rooms(world)
        .iter()
        .map(|r| (r.id, r.quality()))
        .collect();
    if rooms.is_empty() {
        return;
    }
    let chans = rate::listed_visibilities(&world.demand, t, today);
    let chan_w: Vec<f64> = chans.iter().map(|(_, v)| *v).collect();

    // Rate cells: night multipliers and the archetype mix depend on the first night.
    let max_lead = t
        .archetypes
        .iter()
        .map(|a| a.lead_days.1)
        .max()
        .unwrap_or(0);
    let nights: Vec<(f64, Vec<f64>)> = (0..=max_lead)
        .map(|l| {
            let d = today.plus(l);
            (
                rate::night_mult(world, t, d),
                archetype_weights(t, world.calendar.event_mult(d)),
            )
        })
        .collect();
    let mut cells = Vec::new();
    let mut weights = Vec::new();
    for (i, spec) in t.archetypes.iter().enumerate() {
        let (lo, hi) = (spec.lead_days.0, spec.lead_days.1.max(spec.lead_days.0));
        let span = (hi - lo + 1) as f64;
        for lead in lo..=hi {
            let (nm, aw) = &nights[lead as usize];
            cells.push(Cell { arch: i, lead });
            weights.push(factor * nm * aw[i] / span);
        }
    }
    let total: f64 = weights.iter().sum();

    for (room, q) in rooms {
        let n = poisson(world.rng.stream(StreamId::Demand), total);
        for _ in 0..n {
            try_request(world, ctx, room, q, &cells, &weights, &chans, &chan_w);
        }
    }
}

/// Draw one candidate request for `room` and put it in the inbox if it would book.
#[allow(clippy::too_many_arguments)]
fn try_request(
    world: &mut World,
    ctx: &mut Ctx,
    room: RoomId,
    q: f64,
    cells: &[Cell],
    weights: &[f64],
    chans: &[(Channel, f64)],
    chan_w: &[f64],
) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    // All Demand-stream draws happen up front, so the stream position does not depend on
    // which check fails.
    let rng = world.rng.stream(StreamId::Demand);
    let Some(ci) = weighted_index(rng, weights) else {
        return;
    };
    let cell = cells[ci];
    let spec = &t.archetypes[cell.arch];
    let party = range_inclusive(rng, spec.party.0 as i64, spec.party.1 as i64) as u8;
    let nights = range_inclusive(rng, spec.nights.0 as i64, spec.nights.1 as i64) as u32;
    let channel = weighted_index(rng, chan_w).map_or(Channel::PlatformA, |i| chans[i].0);
    let arrival = today.plus(cell.lead);
    let e_mean = (0..nights)
        .map(|i| world.calendar.event_mult(arrival.plus(i)))
        .sum::<f64>()
        / nights.max(1) as f64;
    let median = wtp::wtp_median(t, spec.segment, q, world.stay.rating, e_mean);
    let raw_wtp = wtp::sample_wtp(world.rng.stream(StreamId::Demand), t, median);

    let Some(pricing) = world.demand.pricing.get(&room) else {
        return;
    };
    if nights < pricing.min_stay {
        return;
    }
    if stay_blocker(world, t, room, arrival, nights, party).is_some() {
        return;
    }
    let prices = wtp::quote(pricing, &world.clock, arrival, nights);
    let accept = wtp::acceptance_mult(t, world.demand.policy, channel);
    let effective = wtp::effective_wtp(raw_wtp, accept);
    if !wtp::would_book(wtp::average(&prices), effective) {
        return;
    }

    let seed = GuestSeed {
        id: world.ids.guest(),
        archetype: spec.archetype,
        segment: spec.segment,
        party,
        arrival: world.clock.date_of(arrival),
    };
    let guest = draw_guest(world.rng.stream(StreamId::Guests), t, seed);
    let id = world.ids.request();
    let expires = Tick(world.now().0 + t.request_ttl_hours as u64 * TICKS_PER_HOUR as u64);
    world.demand.guests.insert(guest.id, guest);
    world.demand.requests.push(BookingRequest {
        id,
        guest: seed.id,
        room,
        arrival,
        nights,
        channel,
        prices,
        wtp: effective,
        expires,
    });
    ctx.emit(SimEventKind::Demand(DemandEvent::RequestReceived(id)));
    instant_book(world, ctx, id);
}

/// Book request `id` at once if it matches the instant-book rules (GDD "Pacing: rules, not
/// clicks"). A request that cannot be booked stays in the inbox.
pub fn instant_book(world: &mut World, ctx: &mut Ctx, id: RequestId) {
    let Some(req) = world.demand.request(id) else {
        return;
    };
    let party = world.demand.guests.get(&req.guest).map_or(1, |g| g.party);
    if world.demand.instant_book.accepts(party, req.nights) {
        let _ = book(world, ctx, id, None);
    }
}

/// Drop requests whose TTL has run out.
pub fn expire_requests(world: &mut World, ctx: &mut Ctx) {
    let now = world.now();
    let (gone, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut world.demand.requests)
        .into_iter()
        .partition(|r| r.expires <= now);
    world.demand.requests = keep;
    for r in gone {
        ctx.emit(SimEventKind::Demand(DemandEvent::RequestExpired(r.id)));
    }
}

/// Turn a request into a confirmed booking at `prices`, re-checking the room and the cap.
fn book(
    world: &mut World,
    ctx: &mut Ctx,
    id: RequestId,
    prices: Option<Vec<sim_core::Cents>>,
) -> CommandOutcome {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let Some(pos) = world.demand.requests.iter().position(|r| r.id == id) else {
        return CommandOutcome::Rejected("unknown_request".into());
    };
    let req = &world.demand.requests[pos];
    let party = world.demand.guests.get(&req.guest).map_or(1, |g| g.party);
    if let Some(why) = stay_blocker(world, t, req.room, req.arrival, req.nights, party) {
        return CommandOutcome::Rejected(why.into());
    }
    let req = world.demand.requests.remove(pos);
    let booking_id = world.ids.booking();
    let booking = Booking {
        id: booking_id,
        request: req.id,
        guest: req.guest,
        room: req.room,
        arrival: req.arrival,
        nights: req.nights,
        party,
        channel: req.channel,
        prices: prices.unwrap_or(req.prices),
        extras: sim_core::Cents::ZERO,
        policy: world.demand.policy,
        status: BookingStatus::Confirmed,
        messages: Vec::new(),
        ticket_warning: None,
        review_asked: false,
    };
    world.demand.bookings.insert(booking_id, booking);
    ctx.emit(SimEventKind::Demand(DemandEvent::BookingConfirmed(
        booking_id,
    )));
    crate::lifecycle::on_confirmed(world, ctx, booking_id);
    CommandOutcome::Applied
}

fn applied() -> CommandOutcome {
    CommandOutcome::Applied
}

fn rejected(why: &str) -> CommandOutcome {
    CommandOutcome::Rejected(why.into())
}

/// Handle a demand command.
pub fn handle(world: &mut World, cmd: &DemandCommand, ctx: &mut Ctx) -> CommandOutcome {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    let has_room = |w: &World, r: RoomId| w.house.room(r).is_some();
    match cmd {
        DemandCommand::SetPrice {
            room,
            nightly,
            weekend,
        } => {
            if !has_room(world, *room) {
                return rejected("unknown_room");
            }
            if nightly.0 <= 0 || weekend.is_some_and(|w| w.0 <= 0) {
                return rejected("bad_price");
            }
            let p = world.demand.pricing.entry(*room).or_insert(RoomPricing {
                nightly: *nightly,
                weekend: *weekend,
                min_stay: t.default_min_stay,
                open: true,
            });
            p.nightly = *nightly;
            p.weekend = *weekend;
            applied()
        }
        DemandCommand::SetMinStay { room, nights } => match world.demand.pricing.get_mut(room) {
            None => rejected("room_not_priced"),
            Some(_) if *nights == 0 => rejected("bad_min_stay"),
            Some(p) => {
                p.min_stay = *nights;
                applied()
            }
        },
        DemandCommand::SetRoomOpen { room, open } => match world.demand.pricing.get_mut(room) {
            None => rejected("room_not_priced"),
            Some(p) => {
                p.open = *open;
                applied()
            }
        },
        DemandCommand::BlockNights { room, from, to }
        | DemandCommand::UnblockNights { room, from, to } => {
            if !has_room(world, *room) {
                return rejected("unknown_room");
            }
            if to < from {
                return rejected("bad_range");
            }
            if from.days_until(*to) >= t.max_block_nights as i64 {
                return rejected("range_too_long");
            }
            let block = matches!(cmd, DemandCommand::BlockNights { .. });
            for d in from.0..=to.0 {
                if block {
                    world.demand.blocked.insert((*room, Day(d)));
                } else {
                    world.demand.blocked.remove(&(*room, Day(d)));
                }
            }
            applied()
        }
        DemandCommand::SetCancellationPolicy(p) => {
            world.demand.policy = *p;
            applied()
        }
        DemandCommand::SetChannelListed { channel, listed } => {
            // Hook for RUL-1: listing needs a registration number; check `world.rules` here.
            let l = world
                .demand
                .channels
                .entry(*channel)
                .or_insert(ChannelListing {
                    listed: false,
                    since: None,
                });
            l.listed = *listed;
            if *listed && l.since.is_none() {
                l.since = Some(today);
            }
            applied()
        }
        DemandCommand::SetChannelManager(on) => {
            world.demand.channel_manager = *on;
            applied()
        }
        DemandCommand::UpgradeWebsite => {
            if world.demand.website_level >= t.website_max_level {
                return rejected("max_level");
            }
            world.demand.website_level += 1;
            world.demand.website_visibility = (world.demand.website_visibility
                + t.website_visibility_per_level)
                .min(t.website_visibility_max);
            applied()
        }
        DemandCommand::SetCatDisclosed(on) => {
            world.demand.cat_disclosed = *on;
            applied()
        }
        DemandCommand::SetInstantBook(rules) => {
            if rules.max_party == 0 || rules.min_nights == 0 || rules.min_nights > rules.max_nights
            {
                return rejected("bad_rules");
            }
            world.demand.instant_book = *rules;
            applied()
        }
        DemandCommand::Accept(id) => book(world, ctx, *id, None),
        DemandCommand::Decline(id) => {
            let before = world.demand.requests.len();
            world.demand.requests.retain(|r| r.id != *id);
            if world.demand.requests.len() == before {
                rejected("unknown_request")
            } else {
                applied()
            }
        }
        DemandCommand::CounterOffer { request, nightly } => {
            if nightly.0 <= 0 {
                return rejected("bad_price");
            }
            let Some(req) = world.demand.request(*request) else {
                return rejected("unknown_request");
            };
            if *nightly <= req.wtp {
                let prices = vec![*nightly; req.nights as usize];
                book(world, ctx, *request, Some(prices))
            } else {
                world.demand.requests.retain(|r| r.id != *request);
                ctx.emit(SimEventKind::Demand(DemandEvent::CounterRejected(*request)));
                applied()
            }
        }
        DemandCommand::ReplyToMessage { booking, style } => {
            crate::messages::reply(world, ctx, *booking, *style)
        }
        DemandCommand::SendTicketWarning(booking) => {
            crate::messages::ticket_warning(world, ctx, *booking)
        }
    }
}
