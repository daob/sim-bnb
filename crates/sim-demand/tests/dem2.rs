//! DEM-2 subsystem tests: the booking lifecycle, messages, ticket warnings, closed rooms,
//! double bookings, noise complaints, repeat guests and the acceptance checks.
//! STY-1 is not merged, so tests open stay records by hand where notes matter.

use sim_core::domain::guests::{
    Archetype, Attraction, Booking, BookingStatus, CancellationPolicy, Channel, ChannelListing,
    DemandCommand, DemandEvent, Guest, GuestTraits, Lang, ReplyStyle, Segment,
};
use sim_core::domain::house::{RoomRole, Tier};
use sim_core::domain::stay::{FactTag, Review, StayRecord};
use sim_core::ids::{BookingId, GuestId, RequestId, ReviewId, RoomId};
use sim_core::{
    Cents, CommandOutcome, Ctx, Day, NewGameConfig, PlayerCommand, SimEvent, SimEventKind,
    Subsystem, Tick, Tuning, World,
};
use sim_demand::{DemandSystem, lifecycle};

struct Game {
    world: World,
    tuning: Tuning,
    events: Vec<SimEvent>,
    attic: RoomId,
    study: RoomId,
}

fn guest_room(world: &mut World, key: &str) -> RoomId {
    let id = world
        .house
        .rooms
        .iter()
        .find(|r| r.key == key)
        .expect("room")
        .id;
    let r = world.house.room_mut(id).expect("room");
    r.role = RoomRole::Guest;
    r.bed_tier = Some(Tier::Good);
    r.decor_tier = Some(Tier::Good);
    id
}

impl Game {
    fn new(seed: u64) -> Game {
        Game::with_tuning(seed, Tuning::default())
    }

    fn with_tuning(seed: u64, tuning: Tuning) -> Game {
        let mut world = World::new(
            NewGameConfig {
                seed,
                ..NewGameConfig::default()
            },
            &tuning,
        );
        world.house = sim_content::presets::diemen_terraced(&mut world.ids);
        let attic = guest_room(&mut world, "attic");
        let study = world
            .house
            .rooms
            .iter()
            .find(|r| r.key == "study")
            .expect("study")
            .id;
        world.demand.channels.insert(
            Channel::PlatformA,
            ChannelListing {
                listed: true,
                since: Some(Day(0)),
            },
        );
        Game {
            world,
            tuning,
            events: Vec::new(),
            attic,
            study,
        }
    }

    fn cmd(&mut self, c: DemandCommand) -> CommandOutcome {
        let now = self.world.now();
        let mut ctx = Ctx::new(&self.tuning, now, &mut self.events);
        DemandSystem.handle_command(&mut self.world, &PlayerCommand::Demand(c), &mut ctx)
    }

    /// Run the lifecycle hooks (not request generation) up to and including tick `until`.
    fn run_to(&mut self, until: Tick) {
        while self.world.now() <= until {
            let now = self.world.now();
            let mut ctx = Ctx::new(&self.tuning, now, &mut self.events);
            if now.tick_of_day() == 0 {
                lifecycle::adopt_unplanned(&mut self.world, &ctx);
                lifecycle::repeat_guests(&mut self.world, &mut ctx);
            }
            DemandSystem.on_tick(&mut self.world, &mut ctx);
            self.world.clock.now = now.next();
        }
    }

    fn add_guest(&mut self, chattiness: f64, wishlist: Vec<Attraction>) -> GuestId {
        let id = self.world.ids.guest();
        self.world.demand.guests.insert(
            id,
            Guest {
                id,
                first_name: "Anna".into(),
                archetype: Archetype::CitySightseer,
                segment: Segment::Standard,
                lang: Lang::En,
                party: 2,
                traits: GuestTraits {
                    chattiness,
                    ..GuestTraits::default()
                },
                need: None,
                wishlist,
                wishlist_known: false,
                difficult: false,
                repeat_of: None,
            },
        );
        id
    }

    /// A confirmed booking made now, scheduled like one accepted from the inbox.
    fn book(
        &mut self,
        guest: GuestId,
        room: RoomId,
        arrival: u32,
        nights: u32,
        policy: CancellationPolicy,
    ) -> BookingId {
        let id = self.world.ids.booking();
        self.world.demand.bookings.insert(
            id,
            Booking {
                id,
                request: RequestId(0),
                guest,
                room,
                arrival: Day(arrival),
                nights,
                party: 2,
                channel: Channel::PlatformA,
                prices: vec![Cents::euros(100); nights as usize],
                extras: Cents::ZERO,
                policy,
                status: BookingStatus::Confirmed,
                messages: Vec::new(),
                ticket_warning: None,
                review_asked: false,
            },
        );
        let now = self.world.now();
        let mut ctx = Ctx::new(&self.tuning, now, &mut self.events);
        lifecycle::on_confirmed(&mut self.world, &mut ctx, id);
        id
    }

    fn status(&self, id: BookingId) -> BookingStatus {
        self.world.demand.bookings[&id].status
    }

    fn count(&self, f: impl Fn(&DemandEvent) -> bool) -> usize {
        self.events
            .iter()
            .filter(|e| matches!(&e.kind, SimEventKind::Demand(d) if f(d)))
            .count()
    }

    fn open_stay(&mut self, id: BookingId) {
        self.world.stay.open.insert(id, StayRecord::default());
    }

    fn notes(&self, id: BookingId) -> Vec<FactTag> {
        self.world.stay.open[&id]
            .notes
            .iter()
            .map(|n| n.tag)
            .collect()
    }
}

fn at(day: u32, hour: u32) -> Tick {
    Tick::at(Day(day), hour, 0)
}

/// `n` quiet guests (no messages) per policy, arriving over two months; returns
/// (cancel rate, late share of cancellations, no-show rate of the rest) per policy.
fn cancel_rates(n: usize) -> Vec<(CancellationPolicy, f64, f64, f64)> {
    let mut g = Game::new(11);
    let policies = [
        CancellationPolicy::Flexible,
        CancellationPolicy::Moderate,
        CancellationPolicy::Strict,
    ];
    let mut ids = Vec::new();
    for (i, p) in policies.iter().enumerate() {
        for k in 0..n {
            let guest = g.add_guest(0.0, vec![]);
            let arrival = 1 + ((k * 3 + i) % 60) as u32;
            ids.push((*p, g.book(guest, g.attic, arrival, 1, *p)));
        }
    }
    g.run_to(at(62, 0));
    policies
        .iter()
        .map(|p| {
            let mine: Vec<BookingId> = ids.iter().filter(|(q, _)| q == p).map(|x| x.1).collect();
            let cancelled = mine
                .iter()
                .filter(|id| matches!(g.status(**id), BookingStatus::Cancelled { .. }))
                .count();
            let late = mine
                .iter()
                .filter(|id| g.status(**id) == BookingStatus::Cancelled { late: true })
                .count();
            let no_show = mine
                .iter()
                .filter(|id| g.status(**id) == BookingStatus::NoShow)
                .count();
            (
                *p,
                cancelled as f64 / mine.len() as f64,
                late as f64 / cancelled.max(1) as f64,
                no_show as f64 / (mine.len() - cancelled) as f64,
            )
        })
        .collect()
}

#[test]
fn acceptance_cancel_rates_match_policy_table() {
    let n = 10_000;
    let rates = cancel_rates(n);
    let expect = [0.12, 0.07, 0.03];
    for ((p, rate, late, no_show), want) in rates.iter().zip(expect) {
        println!(
            "{p:?}: cancel {:.2}% (table {:.0}%), late share {:.2}, no-show {:.2}%",
            rate * 100.0,
            want * 100.0,
            late,
            no_show * 100.0
        );
        assert!((rate - want).abs() <= 0.02, "{p:?} cancel rate {rate}");
        assert!(
            (no_show - 0.02).abs() <= 0.006,
            "{p:?} no-show rate {no_show}"
        );
    }
    // Flexible has no late window; strict's 14-day window catches more than moderate's 5.
    assert_eq!(rates[0].2, 0.0);
    assert!(rates[2].2 > rates[1].2);
}

#[test]
fn reply_style_scales_cancel_rate() {
    // Chatty guests (4 messages), flexible policy 12%: personal replies ×0.6, none ×1.3.
    let run = |reply: Option<ReplyStyle>| -> f64 {
        let mut t = Tuning::default();
        t.demand.saved_replies_after_stays = 0;
        let mut g = Game::with_tuning(3, t);
        let mut ids = Vec::new();
        for k in 0..6_000u32 {
            let guest = g.add_guest(1.0, vec![]);
            ids.push(g.book(guest, g.attic, 20 + k % 40, 1, CancellationPolicy::Flexible));
        }
        while g.world.now() < at(61, 0) {
            let now = g.world.now();
            g.run_to(now);
            if let Some(style) = reply {
                let got: Vec<BookingId> = g
                    .events
                    .drain(..)
                    .filter_map(|e| match e.kind {
                        SimEventKind::Demand(DemandEvent::MessageReceived(b)) => Some(b),
                        _ => None,
                    })
                    .collect();
                for b in got {
                    assert_eq!(
                        g.cmd(DemandCommand::ReplyToMessage { booking: b, style }),
                        CommandOutcome::Applied
                    );
                }
            } else {
                g.events.clear();
            }
        }
        let c = ids
            .iter()
            .filter(|id| matches!(g.status(**id), BookingStatus::Cancelled { .. }))
            .count();
        c as f64 / ids.len() as f64
    };
    let personal = run(Some(ReplyStyle::Personal));
    let saved = run(Some(ReplyStyle::Saved));
    let none = run(None);
    println!("cancel: personal {personal:.4}, saved {saved:.4}, no reply {none:.4}");
    assert!((personal - 0.072).abs() < 0.012, "personal {personal}");
    assert!((saved - 0.096).abs() < 0.012, "saved {saved}");
    assert!((none - 0.156).abs() < 0.015, "none {none}");
}

#[test]
fn fallback_checkin_at_23_and_checkout_at_11() {
    let mut g = Game::new(1);
    let guest = g.add_guest(0.0, vec![Attraction::CentreCanals]);
    let id = g.book(guest, g.attic, 2, 2, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&id).unwrap().cancel_u = 1.0;
    g.world.demand.plans.get_mut(&id).unwrap().no_show_u = 1.0;
    g.run_to(at(2, 0));
    assert_eq!(g.count(|e| *e == DemandEvent::ArrivalDue(id)), 1);
    assert!(g.world.demand.guests_on(Day(2)) == 2);
    g.run_to(Tick(at(2, 23).0 - 1));
    assert_eq!(g.status(id), BookingStatus::Confirmed);
    g.run_to(at(2, 23));
    assert_eq!(g.status(id), BookingStatus::CheckedIn);
    assert_eq!(g.count(|e| *e == DemandEvent::LateCheckIn(id)), 1);
    assert!(g.world.demand.guests[&guest].wishlist_known);
    // STY-1 opens the stay in the same tick (after Demand); notes follow on the next tick.
    g.open_stay(id);
    g.run_to(at(2, 23).next());
    assert_eq!(g.notes(id), vec![FactTag::CheckInWait]);
    assert_eq!(g.world.stay.open[&id].notes[0].delta, -1.0);
    // Still in the house the next night; departure day 4.
    assert_eq!(g.world.demand.guests_on(Day(3)), 2);
    g.run_to(at(4, 0));
    assert_eq!(g.count(|e| *e == DemandEvent::DepartureDue(id)), 1);
    g.run_to(Tick(at(4, 11).0 - 1));
    assert_eq!(g.status(id), BookingStatus::CheckedIn);
    g.run_to(at(4, 11));
    assert_eq!(g.status(id), BookingStatus::CheckedOut);
    assert!(g.world.demand.plans.is_empty());
    assert_eq!(g.world.demand.guests_on(Day(4)), 0);
}

#[test]
fn early_checkin_by_ops_is_left_alone() {
    let mut g = Game::new(1);
    let guest = g.add_guest(0.0, vec![]);
    let id = g.book(guest, g.attic, 1, 1, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&id).unwrap().cancel_u = 1.0;
    g.world.demand.plans.get_mut(&id).unwrap().no_show_u = 1.0;
    g.run_to(at(1, 16));
    // OPS-1 finishes the check-in task, STY-1 opens the stay.
    g.world.demand.bookings.get_mut(&id).unwrap().status = BookingStatus::CheckedIn;
    g.open_stay(id);
    g.run_to(at(1, 23));
    assert_eq!(g.count(|e| *e == DemandEvent::LateCheckIn(id)), 0);
    assert!(g.notes(id).is_empty());
    assert_eq!(g.world.demand.plans[&id].fallback, Some(false));
}

#[test]
fn guests_in_house_definition() {
    let mut g = Game::new(1);
    let mk = |g: &mut Game, st: BookingStatus, arrival: u32| {
        let guest = g.add_guest(0.0, vec![]);
        let id = g.book(guest, g.attic, arrival, 3, CancellationPolicy::Strict);
        g.world.demand.bookings.get_mut(&id).unwrap().status = st;
        id
    };
    mk(&mut g, BookingStatus::CheckedIn, 0);
    mk(&mut g, BookingStatus::Confirmed, 1);
    mk(&mut g, BookingStatus::Cancelled { late: true }, 1);
    mk(&mut g, BookingStatus::NoShow, 1);
    mk(&mut g, BookingStatus::HostCancelled, 1);
    mk(&mut g, BookingStatus::CheckedOut, 0);
    // Night 1: the checked-in guests and the confirmed arrival (2 + 2).
    assert_eq!(g.world.demand.guests_on(Day(1)), 4);
    // A future night of a confirmed stay counts too (the guest cap needs it).
    assert_eq!(g.world.demand.guests_on(Day(3)), 2);
    assert_eq!(g.world.demand.guests_on(Day(4)), 0);
}

#[test]
fn acceptance_ticket_warning_table() {
    // (warn days before arrival, arrival day) → expected miss-out rate.
    let run = |warn_before: Option<u32>, arrival: u32| -> f64 {
        let mut g = Game::new(5);
        let n = 4_000;
        let mut ids = Vec::new();
        for _ in 0..n {
            let guest = g.add_guest(0.0, vec![Attraction::AnneFrank]);
            g.world
                .demand
                .guests
                .get_mut(&guest)
                .unwrap()
                .wishlist_known = true;
            let id = g.book(guest, g.attic, arrival, 1, CancellationPolicy::Strict);
            let p = g.world.demand.plans.get_mut(&id).unwrap();
            p.cancel_u = 1.0;
            p.no_show_u = 1.0;
            ids.push(id);
        }
        if let Some(w) = warn_before {
            g.run_to(at(arrival - w, 0));
            for id in &ids {
                assert_eq!(
                    g.cmd(DemandCommand::SendTicketWarning(*id)),
                    CommandOutcome::Applied
                );
            }
        }
        g.run_to(at(arrival, 23));
        for id in &ids {
            g.open_stay(*id);
        }
        g.run_to(at(arrival, 23).next());
        let missed = g.count(|e| matches!(e, DemandEvent::MissedAttraction(_)));
        if warn_before.is_some_and(|w| w >= 28) {
            let tips = ids
                .iter()
                .filter(|id| g.notes(**id).contains(&FactTag::TicketTip))
                .count();
            assert_eq!(tips + missed, n);
        }
        missed as f64 / n as f64
    };
    // Day 190 is 10 July 2027 (peak); day 290 is 18 October 2027 (off-peak).
    let early = run(Some(30), 190);
    let late = run(Some(10), 190);
    let peak = run(None, 190);
    let off = run(None, 290);
    println!("miss-out: early {early:.3}, late {late:.3}, unwarned peak {peak:.3}, off {off:.3}");
    assert!((early - 0.05).abs() < 0.015, "early {early}");
    assert!((late - 0.25).abs() < 0.03, "late {late}");
    assert!((peak - 0.50).abs() < 0.03, "peak {peak}");
    assert!((off - 0.15).abs() < 0.03, "off-peak {off}");
}

#[test]
fn messages_replies_and_unlocks() {
    let mut g = Game::new(2);
    let guest = g.add_guest(1.0, vec![Attraction::VanGogh]);
    let id = g.book(guest, g.attic, 30, 2, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&id).unwrap().cancel_u = 1.0;
    assert_eq!(
        g.cmd(DemandCommand::ReplyToMessage {
            booking: id,
            style: ReplyStyle::Personal
        }),
        CommandOutcome::Rejected("no_message".into())
    );
    assert_eq!(
        g.cmd(DemandCommand::SendTicketWarning(id)),
        CommandOutcome::Rejected("wishlist_unknown".into())
    );
    g.run_to(at(16, 0));
    let msgs = &g.world.demand.bookings[&id].messages;
    assert_eq!(msgs.len(), 4);
    assert!(msgs.iter().all(|m| m.narration.is_some()));
    assert_eq!(g.world.narration.pending.len(), 4);
    assert_eq!(
        g.cmd(DemandCommand::ReplyToMessage {
            booking: id,
            style: ReplyStyle::Saved
        }),
        CommandOutcome::Rejected("saved_replies_locked".into())
    );
    // A late personal reply (over 24 hours) does not reveal the wishlist.
    g.cmd(DemandCommand::ReplyToMessage {
        booking: id,
        style: ReplyStyle::Personal,
    });
    assert_eq!(
        g.count(|e| matches!(
            e,
            DemandEvent::HostMessageWork {
                minutes: 5..=10,
                ..
            }
        )),
        1
    );
    let first = &g.world.demand.bookings[&id].messages[0];
    let in_time = g.world.now().0 - first.at.0 <= 24 * 6;
    assert_eq!(g.world.demand.guests[&guest].wishlist_known, in_time);
    g.world
        .demand
        .guests
        .get_mut(&guest)
        .unwrap()
        .wishlist_known = true;
    assert_eq!(
        g.cmd(DemandCommand::SendTicketWarning(id)),
        CommandOutcome::Applied
    );
    assert_eq!(
        g.cmd(DemandCommand::SendTicketWarning(id)),
        CommandOutcome::Rejected("already_warned".into())
    );
}

#[test]
fn closed_room_moves_or_cancels() {
    let mut g = Game::new(4);
    let guest = g.add_guest(0.0, vec![]);
    let a = g.book(guest, g.attic, 10, 3, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&a).unwrap().cancel_u = 1.0;
    // Only one guest room: a closure over night 11 host-cancels the booking.
    g.run_to(at(5, 0));
    g.world.house.room_mut(g.attic).unwrap().closed_until = Some(Day(12));
    g.run_to(at(5, 1));
    assert_eq!(g.status(a), BookingStatus::HostCancelled);
    assert_eq!(
        g.count(|e| matches!(e, DemandEvent::HostCancelled { .. })),
        1
    );

    // With a second guest room the next booking moves there instead.
    let study = g.study;
    guest_room(&mut g.world, "study");
    let guest = g.add_guest(0.0, vec![]);
    let b = g.book(guest, g.attic, 10, 3, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&b).unwrap().cancel_u = 1.0;
    g.run_to(at(5, 2));
    assert_eq!(g.status(b), BookingStatus::Confirmed);
    assert_eq!(g.world.demand.bookings[&b].room, study);
    assert_eq!(
        g.count(|e| matches!(e, DemandEvent::BookingMoved { .. })),
        1
    );
}

#[test]
fn closed_room_mid_stay_ends_the_stay_early() {
    let mut g = Game::new(4);
    let guest = g.add_guest(0.0, vec![]);
    let a = g.book(guest, g.attic, 1, 4, CancellationPolicy::Strict);
    let p = g.world.demand.plans.get_mut(&a).unwrap();
    p.cancel_u = 1.0;
    p.no_show_u = 1.0;
    g.run_to(at(3, 9));
    assert_eq!(g.status(a), BookingStatus::CheckedIn);
    g.world.house.room_mut(g.attic).unwrap().closed_until = Some(Day(5));
    g.run_to(at(3, 10));
    let b = &g.world.demand.bookings[&a];
    assert_eq!(b.status, BookingStatus::CheckedOut);
    assert_eq!((b.nights, b.prices.len()), (2, 2));
}

/// PRG-1 doctor's orders close the whole B&B: no new stays over the closure, and live
/// bookings inside it are host-cancelled even with a second guest room.
#[test]
fn doctors_orders_close_the_whole_bnb() {
    let mut g = Game::new(4);
    guest_room(&mut g.world, "study");
    let guest = g.add_guest(0.0, vec![]);
    let a = g.book(guest, g.attic, 10, 3, CancellationPolicy::Strict);
    let after = g.book(guest, g.attic, 30, 2, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&a).unwrap().cancel_u = 1.0;
    g.world.demand.plans.get_mut(&after).unwrap().cancel_u = 1.0;
    g.run_to(at(5, 0));
    g.world.progress.closed_until = Some(Day(25));
    let blocker = |w: &World, t: &Tuning, arrival| {
        sim_demand::requests::stay_blocker(w, &t.demand, g.study, Day(arrival), 2, 2)
    };
    assert_eq!(blocker(&g.world, &g.tuning, 20), Some("bnb_closed"));
    assert_eq!(blocker(&g.world, &g.tuning, 25), None);
    g.run_to(at(5, 1));
    assert_eq!(g.status(a), BookingStatus::HostCancelled);
    assert_eq!(g.status(after), BookingStatus::Confirmed);
    assert_eq!(
        g.count(
            |e| matches!(e, DemandEvent::HostCancelled { reason, .. } if reason == "bnb_closed")
        ),
        1
    );
}

#[test]
fn double_bookings_without_channel_manager() {
    let mut t = Tuning::default();
    t.demand.double_booking_per_channel = 1.0;
    let mut g = Game::with_tuning(6, t);
    g.world.demand.channels.insert(
        Channel::PlatformB,
        ChannelListing {
            listed: true,
            since: Some(Day(0)),
        },
    );
    let guest = g.add_guest(0.0, vec![]);
    let a = g.book(guest, g.attic, 10, 1, CancellationPolicy::Strict);
    assert_eq!(
        g.count(|e| matches!(e, DemandEvent::DoubleBooking { .. })),
        1
    );
    assert_eq!(g.status(a), BookingStatus::HostCancelled);
    // A channel manager prevents them.
    g.world.demand.channel_manager = true;
    let guest = g.add_guest(0.0, vec![]);
    let b = g.book(guest, g.attic, 10, 1, CancellationPolicy::Strict);
    assert_eq!(g.status(b), BookingStatus::Confirmed);
    assert_eq!(
        g.count(|e| matches!(e, DemandEvent::DoubleBooking { .. })),
        1
    );
}

#[test]
fn noisy_guests_cost_goodwill() {
    let mut t = Tuning::default();
    t.demand.noise_complaint_chance = 1.0;
    let mut g = Game::with_tuning(7, t);
    let guest = g.add_guest(0.0, vec![]);
    g.world.demand.guests.get_mut(&guest).unwrap().traits.noise = 0.9;
    let quiet = g.add_guest(0.0, vec![]);
    let a = g.book(guest, g.attic, 1, 1, CancellationPolicy::Strict);
    let study = guest_room(&mut g.world, "study");
    let b = g.book(quiet, study, 1, 1, CancellationPolicy::Strict);
    for id in [a, b] {
        let p = g.world.demand.plans.get_mut(&id).unwrap();
        p.cancel_u = 1.0;
        p.no_show_u = 1.0;
    }
    let before = g.world.rules.goodwill;
    g.run_to(at(1, 23));
    assert_eq!(g.world.rules.goodwill, before - 3.0);
    assert_eq!(g.world.rules.complaints.len(), 1);
    assert_eq!(g.world.rules.complaints[0].kind, "noise");
    assert_eq!(g.count(|e| *e == DemandEvent::NoiseComplaint(a)), 1);
}

#[test]
fn repeat_guests_rebook_direct() {
    let mut t = Tuning::default();
    t.demand.repeat_chance = 1.0;
    let mut g = Game::with_tuning(8, t);
    g.world.demand.pricing.insert(
        g.attic,
        sim_core::domain::guests::RoomPricing {
            nightly: Cents::euros(100),
            weekend: None,
            min_stay: 1,
            open: true,
        },
    );
    let guest = g.add_guest(0.0, vec![]);
    let review = |booking: u32, score: f64| Review {
        id: ReviewId(booking),
        booking: BookingId(booking),
        guest,
        channel: Channel::PlatformA,
        written: Day(0),
        publish: Day(1),
        score,
        factors: Default::default(),
        tags: vec![],
        text: None,
        reply: None,
    };
    g.world.stay.reviews.push(review(900, 9.4));
    g.world.stay.reviews.push(review(901, 8.9));
    let v0 = g.world.demand.website_visibility;
    g.run_to(at(1, 0));
    assert!((g.world.demand.website_visibility - v0 - 0.01).abs() < 1e-12);
    assert_eq!(g.world.demand.repeat_due.len(), 1);
    let (due, _) = *g.world.demand.repeat_due.first().unwrap();
    assert!(due.0 <= 1 + 548);
    g.run_to(due.start());
    let r = g.world.demand.requests.last().expect("repeat request");
    assert_eq!(r.channel, Channel::OwnWebsite);
    assert_eq!(g.world.demand.guests[&r.guest].repeat_of, Some(guest));
    assert!(r.wtp >= Cents::euros(100));
    // Each review is rolled once.
    g.run_to(at(due.0 + 1, 0));
    assert!((g.world.demand.website_visibility - v0 - 0.01).abs() < 1e-12);
}

#[test]
fn same_seed_same_lifecycle() {
    let run = |seed: u64| {
        let mut g = Game::new(seed);
        for k in 0..300u32 {
            let guest = g.add_guest((k % 5) as f64 / 4.0, vec![Attraction::AnneFrank]);
            g.book(guest, g.attic, 5 + k % 30, 2, CancellationPolicy::Moderate);
        }
        g.run_to(at(40, 0));
        g.world
    };
    assert_eq!(run(9), run(9));
    assert_ne!(run(9).state_hash(), run(10).state_hash());
}

#[test]
fn replies_and_tips_cost_host_time() {
    use sim_core::domain::household::HostState;
    let mut g = Game::new(2);
    g.world.household.host = Some(HostState {
        member: sim_core::ids::MemberId(1),
        energy: 100.0,
        stress: 10.0,
        skills: Default::default(),
        hours_week: 0.0,
        hours_year: 0.0,
        high_stress_days: 0,
        burnout_until: None,
        burnouts: vec![],
    });
    let guest = g.add_guest(1.0, vec![Attraction::AnneFrank]);
    let id = g.book(guest, g.attic, 60, 1, CancellationPolicy::Strict);
    g.world.demand.plans.get_mut(&id).unwrap().cancel_u = 1.0;
    // Reply to the first message as soon as it arrives (wishlist revealed), then tip.
    while g.world.demand.bookings[&id].messages.is_empty() {
        let now = g.world.now();
        g.run_to(now);
    }
    assert_eq!(
        g.cmd(DemandCommand::ReplyToMessage {
            booking: id,
            style: ReplyStyle::Personal
        }),
        CommandOutcome::Applied
    );
    assert_eq!(
        g.cmd(DemandCommand::SendTicketWarning(id)),
        CommandOutcome::Applied
    );
    let minutes: u32 = g
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::Demand(DemandEvent::HostMessageWork { minutes, .. }) => Some(minutes),
            _ => None,
        })
        .sum();
    assert!((7..=12).contains(&minutes));
    let host = g.world.household.host.as_ref().unwrap();
    assert!((host.hours_week - minutes as f64 / 60.0).abs() < 1e-9);
    assert!(host.energy < 100.0);
}

#[test]
fn fallback_checkin_leaves_a_nachtregister_gap() {
    let mut g = Game::new(1);
    let guest = g.add_guest(0.0, vec![]);
    let id = g.book(guest, g.attic, 1, 1, CancellationPolicy::Strict);
    let p = g.world.demand.plans.get_mut(&id).unwrap();
    p.cancel_u = 1.0;
    p.no_show_u = 1.0;
    g.run_to(Tick(at(1, 23).0 - 1));
    assert_eq!(g.world.rules.nachtregister_gaps, 0);
    g.run_to(at(1, 23));
    assert_eq!(g.world.rules.nachtregister_gaps, 1);
}
