//! DEM-1 subsystem tests: request generation, the inbox, commands and the acceptance checks.
//! The house subsystem is still a stub, so the attic is turned into a guest room by hand.

use rand_core::SeedableRng;
use sim_core::domain::guests::{
    Booking, BookingRequest, BookingStatus, CancellationPolicy, Channel, DemandCommand, DemandEvent,
};
use sim_core::domain::house::{RoomRole, Tier};
use sim_core::ids::{GuestId, RequestId, RoomId};
use sim_core::{
    Cents, CommandOutcome, Ctx, Date, Day, NewGameConfig, PlayerCommand, SimEvent, SimEventKind,
    Subsystem, Tick, Tuning, World,
};
use sim_demand::DemandSystem;

struct Game {
    world: World,
    tuning: Tuning,
    events: Vec<SimEvent>,
    attic: RoomId,
}

impl Game {
    /// One good room (Good bed and decor, 15 m²: q = 1.0) at €105/€125, rating 8.0,
    /// listed on platform A only.
    fn new(seed: u64) -> Game {
        let tuning = Tuning::default();
        let mut world = World::new(
            NewGameConfig {
                seed,
                ..NewGameConfig::default()
            },
            &tuning,
        );
        world.house = sim_content::presets::diemen_terraced(&mut world.ids);
        let attic = world
            .house
            .rooms
            .iter()
            .find(|r| r.key == "attic")
            .expect("attic");
        let attic = attic.id;
        let room = world.house.room_mut(attic).expect("attic");
        room.role = RoomRole::Guest;
        room.bed_tier = Some(Tier::Good);
        room.decor_tier = Some(Tier::Good);
        assert!((room.quality() - 1.0).abs() < 1e-12);
        world.stay.rating = 8.0;
        let mut g = Game {
            world,
            tuning,
            events: Vec::new(),
            attic,
        };
        assert_eq!(
            g.cmd(DemandCommand::SetPrice {
                room: attic,
                nightly: Cents::euros(105),
                weekend: Some(Cents::euros(125)),
            }),
            CommandOutcome::Applied
        );
        g.cmd(DemandCommand::SetChannelListed {
            channel: Channel::PlatformA,
            listed: true,
        });
        g
    }

    fn cmd(&mut self, c: DemandCommand) -> CommandOutcome {
        let now = self.world.now();
        let mut ctx = Ctx::new(&self.tuning, now, &mut self.events);
        DemandSystem.handle_command(&mut self.world, &PlayerCommand::Demand(c), &mut ctx)
    }

    fn day_start(&mut self, day: u32) {
        self.world.clock.now = Day(day).start();
        let mut ctx = Ctx::new(&self.tuning, self.world.now(), &mut self.events);
        DemandSystem.on_day_start(&mut self.world, &mut ctx);
    }

    fn tick_at(&mut self, at: Tick) {
        self.world.clock.now = at;
        let mut ctx = Ctx::new(&self.tuning, at, &mut self.events);
        DemandSystem.on_tick(&mut self.world, &mut ctx);
    }

    fn accept_all(&mut self) {
        let ids: Vec<RequestId> = self.world.demand.requests.iter().map(|r| r.id).collect();
        for id in ids {
            // Requests that clash with one accepted a moment ago are refused; that is fine.
            let _ = self.cmd(DemandCommand::Accept(id));
        }
    }

    /// Hand-made request (bypasses generation).
    fn add_request(&mut self, arrival: u32, nights: u32, party: u8, wtp: i64) -> RequestId {
        let gid = GuestId(90_000 + self.world.demand.guests.len() as u32);
        let mut guest = sim_demand::guests::draw_guest(
            &mut rand_chacha::ChaCha8Rng::seed_from_u64(1),
            &self.tuning.demand,
            sim_demand::guests::GuestSeed {
                id: gid,
                archetype: sim_core::domain::guests::Archetype::CitySightseer,
                segment: sim_core::domain::guests::Segment::Standard,
                party,
                arrival: Date::GAME_START,
            },
        );
        guest.party = party;
        self.world.demand.guests.insert(gid, guest);
        let id = self.world.ids.request();
        self.world.demand.requests.push(BookingRequest {
            id,
            guest: gid,
            room: self.attic,
            arrival: Day(arrival),
            nights,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(105); nights as usize],
            wtp: Cents(wtp),
            expires: Tick(self.world.now().0 + 144),
        });
        id
    }
}

/// Run `days` days accepting every request at once; return booked nights in [0, days).
fn run_accepting(seed: u64, days: u32) -> (Game, u32) {
    let mut g = Game::new(seed);
    for d in 0..days {
        g.day_start(d);
        g.accept_all();
    }
    let booked = (0..days)
        .filter(|d| g.world.demand.room_taken_on(g.attic, Day(*d)))
        .count() as u32;
    (g, booked)
}

#[test]
fn acceptance_occupancy_one_good_room() {
    let seeds = 20;
    let occ: Vec<f64> = (1..=seeds)
        .map(|s| run_accepting(s, 365).1 as f64 / 365.0)
        .collect();
    let mean = occ.iter().sum::<f64>() / occ.len() as f64;
    let min = occ.iter().copied().fold(1.0, f64::min);
    let max = occ.iter().copied().fold(0.0, f64::max);
    println!("occupancy over {seeds} seeds: mean {mean:.3}, min {min:.3}, max {max:.3}");
    assert!((0.40..=0.55).contains(&mean), "mean occupancy {mean}");
}

#[test]
fn acceptance_july_vs_january_requests() {
    // Never accept, so availability never filters: count requests by first-night month.
    // Compare July 2027 with January 2028, so January's early-booked requests (made in
    // December) are counted too.
    let mut jan = 0u32;
    let mut jul = 0u32;
    for seed in 1..=100 {
        let mut g = Game::new(seed);
        let end = g.world.clock.day_of(Date::new(2028, 2, 1)).unwrap().0;
        for d in 0..end {
            g.day_start(d);
            for r in std::mem::take(&mut g.world.demand.requests) {
                match g.world.clock.date_of(r.arrival) {
                    Date {
                        year: 2028,
                        month: 1,
                        ..
                    } => jan += 1,
                    Date {
                        year: 2027,
                        month: 7,
                        ..
                    } => jul += 1,
                    _ => {}
                }
            }
        }
    }
    let ratio = jul as f64 / jan as f64;
    println!("requests by first night: July {jul}, January {jan}, ratio {ratio:.2}");
    assert!((2.0..2.8).contains(&ratio), "July/January {ratio}");
}

#[test]
fn same_seed_same_requests() {
    let (a, _) = run_accepting(42, 120);
    let (b, _) = run_accepting(42, 120);
    assert_eq!(a.world, b.world);
    let (c, _) = run_accepting(43, 120);
    assert_ne!(a.world.state_hash(), c.world.state_hash());
}

#[test]
fn requests_are_well_formed() {
    let mut g = Game::new(5);
    let mut seen = 0;
    for d in 0..200 {
        g.day_start(d);
        for r in &g.world.demand.requests {
            seen += 1;
            let guest = &g.world.demand.guests[&r.guest];
            assert!((1..=4).contains(&guest.party));
            assert!(r.arrival >= Day(d));
            assert_eq!(r.prices.len(), r.nights as usize);
            assert!(sim_demand::wtp::average(&r.prices) <= r.wtp);
            assert!((1..=3).contains(&guest.wishlist.len()));
            assert_eq!(r.expires, Tick(Day(d).start().0 + 24 * 6));
            assert_eq!(r.channel, Channel::PlatformA);
        }
        g.world.demand.requests.clear();
    }
    assert!(seen > 30, "only {seen} requests");
}

#[test]
fn no_requests_without_listing_price_or_bed() {
    // Not listed.
    let mut g = Game::new(1);
    g.cmd(DemandCommand::SetChannelListed {
        channel: Channel::PlatformA,
        listed: false,
    });
    for d in 0..60 {
        g.day_start(d);
    }
    assert!(g.world.demand.requests.is_empty());
    // Closed for bookings.
    let mut g = Game::new(1);
    g.cmd(DemandCommand::SetRoomOpen {
        room: g.attic,
        open: false,
    });
    for d in 0..60 {
        g.day_start(d);
    }
    assert!(g.world.demand.requests.is_empty());
    // No bed.
    let mut g = Game::new(1);
    let attic = g.attic;
    g.world.house.room_mut(attic).unwrap().bed_tier = None;
    for d in 0..60 {
        g.day_start(d);
    }
    assert!(g.world.demand.requests.is_empty());
}

#[test]
fn blocked_and_closed_nights_get_no_requests() {
    let mut g = Game::new(3);
    let attic = g.attic;
    g.cmd(DemandCommand::BlockNights {
        room: attic,
        from: Day(0),
        to: Day(99),
    });
    g.world.house.room_mut(attic).unwrap().closed_until = Some(Day(150));
    for d in 0..120 {
        g.day_start(d);
        for r in &g.world.demand.requests {
            assert!(r.arrival >= Day(150), "request for night {:?}", r.arrival);
        }
    }
    assert_eq!(
        g.cmd(DemandCommand::UnblockNights {
            room: attic,
            from: Day(0),
            to: Day(9),
        }),
        CommandOutcome::Applied
    );
    assert!(!g.world.demand.is_blocked(attic, Day(9)));
    assert!(g.world.demand.is_blocked(attic, Day(10)));
}

#[test]
fn cap_refusal_on_accept() {
    let mut g = Game::new(1);
    // Another room's booking already brings 3 guests on nights 10–11.
    let other = g
        .world
        .house
        .rooms
        .iter()
        .find(|r| r.key == "study")
        .unwrap()
        .id;
    g.world.demand.bookings.insert(
        sim_core::ids::BookingId(500),
        Booking {
            id: sim_core::ids::BookingId(500),
            request: RequestId(499),
            guest: GuestId(498),
            room: other,
            arrival: Day(10),
            nights: 2,
            party: 3,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(80); 2],
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status: BookingStatus::Confirmed,
            messages: Vec::new(),
            ticket_warning: None,
            review_asked: false,
        },
    );
    let two = g.add_request(11, 2, 2, 20_000);
    assert_eq!(
        g.cmd(DemandCommand::Accept(two)),
        CommandOutcome::Rejected("guest_cap".into())
    );
    // A single guest fits (3 + 1 = 4).
    let one = g.add_request(11, 2, 1, 20_000);
    assert_eq!(g.cmd(DemandCommand::Accept(one)), CommandOutcome::Applied);
    // A party of five is never allowed.
    let five = g.add_request(40, 1, 5, 20_000);
    assert_eq!(
        g.cmd(DemandCommand::Accept(five)),
        CommandOutcome::Rejected("guest_cap".into())
    );
    // The cap holds on every night.
    for d in 0..60 {
        assert!(g.world.demand.guests_on(Day(d)) <= 4);
    }
}

#[test]
fn generation_respects_the_cap() {
    let mut g = Game::new(8);
    let other = g
        .world
        .house
        .rooms
        .iter()
        .find(|r| r.key == "study")
        .unwrap()
        .id;
    // Four guests already in another room for the whole period.
    g.world.demand.bookings.insert(
        sim_core::ids::BookingId(500),
        Booking {
            id: sim_core::ids::BookingId(500),
            request: RequestId(499),
            guest: GuestId(498),
            room: other,
            arrival: Day(0),
            nights: 400,
            party: 4,
            channel: Channel::OwnWebsite,
            prices: vec![Cents::euros(1); 400],
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status: BookingStatus::Confirmed,
            messages: Vec::new(),
            ticket_warning: None,
            review_asked: false,
        },
    );
    for d in 0..100 {
        g.day_start(d);
    }
    assert!(g.world.demand.requests.is_empty());
}

#[test]
fn accept_creates_confirmed_booking_and_refuses_overlap() {
    let mut g = Game::new(1);
    g.cmd(DemandCommand::SetCancellationPolicy(
        CancellationPolicy::Strict,
    ));
    let a = g.add_request(20, 3, 2, 20_000);
    let b = g.add_request(22, 2, 1, 20_000);
    assert_eq!(g.cmd(DemandCommand::Accept(a)), CommandOutcome::Applied);
    let booking = g.world.demand.bookings.values().next().unwrap().clone();
    assert_eq!(booking.status, BookingStatus::Confirmed);
    assert_eq!(booking.arrival, Day(20));
    assert_eq!(booking.nights, 3);
    assert_eq!(booking.party, 2);
    assert_eq!(booking.policy, CancellationPolicy::Strict);
    assert_eq!(booking.total(), Cents::euros(315));
    assert!(g.world.demand.request(a).is_none());
    assert!(g.events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Demand(DemandEvent::BookingConfirmed(id)) if id == booking.id
    )));
    // Night 22 is taken by the first booking.
    assert_eq!(
        g.cmd(DemandCommand::Accept(b)),
        CommandOutcome::Rejected("room_taken".into())
    );
    assert!(g.world.demand.request(b).is_some());
    assert_eq!(g.cmd(DemandCommand::Decline(b)), CommandOutcome::Applied);
    assert!(g.world.demand.requests.is_empty());
    assert_eq!(
        g.cmd(DemandCommand::Accept(b)),
        CommandOutcome::Rejected("unknown_request".into())
    );
}

#[test]
fn counter_offer_accepted_only_up_to_wtp() {
    let mut g = Game::new(1);
    let r = g.add_request(30, 2, 2, 9_000);
    assert_eq!(
        g.cmd(DemandCommand::CounterOffer {
            request: r,
            nightly: Cents(9_001),
        }),
        CommandOutcome::Applied
    );
    assert!(g.world.demand.request(r).is_none());
    assert!(g.world.demand.bookings.is_empty());
    assert!(g.events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Demand(DemandEvent::CounterRejected(id)) if id == r
    )));
    let r = g.add_request(30, 2, 2, 9_000);
    assert_eq!(
        g.cmd(DemandCommand::CounterOffer {
            request: r,
            nightly: Cents(9_000),
        }),
        CommandOutcome::Applied
    );
    let b = g.world.demand.bookings.values().next().unwrap();
    assert_eq!(b.prices, vec![Cents(9_000); 2]);
}

#[test]
fn requests_expire_after_24_hours() {
    let mut g = Game::new(1);
    let r = g.add_request(30, 2, 2, 9_000);
    let expires = g.world.demand.request(r).unwrap().expires;
    g.tick_at(Tick(expires.0 - 1));
    assert!(g.world.demand.request(r).is_some());
    g.tick_at(expires);
    assert!(g.world.demand.request(r).is_none());
    assert!(g.events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Demand(DemandEvent::RequestExpired(id)) if id == r
    )));
}

#[test]
fn settings_commands() {
    let mut g = Game::new(1);
    let attic = g.attic;
    assert_eq!(
        g.cmd(DemandCommand::SetPrice {
            room: RoomId(999),
            nightly: Cents::euros(100),
            weekend: None,
        }),
        CommandOutcome::Rejected("unknown_room".into())
    );
    assert_eq!(
        g.cmd(DemandCommand::SetPrice {
            room: attic,
            nightly: Cents::ZERO,
            weekend: None,
        }),
        CommandOutcome::Rejected("bad_price".into())
    );
    g.cmd(DemandCommand::SetMinStay {
        room: attic,
        nights: 2,
    });
    assert_eq!(g.world.demand.pricing[&attic].min_stay, 2);
    for d in 0..120 {
        g.day_start(d);
        assert!(g.world.demand.requests.iter().all(|r| r.nights >= 2));
    }
    // The platform A listing date is kept when relisting (new-listing boost does not restart).
    g.world.clock.now = Day(50).start();
    g.cmd(DemandCommand::SetChannelListed {
        channel: Channel::PlatformA,
        listed: false,
    });
    g.cmd(DemandCommand::SetChannelListed {
        channel: Channel::PlatformA,
        listed: true,
    });
    assert_eq!(
        g.world.demand.channels[&Channel::PlatformA].since,
        Some(Day(0))
    );
    for _ in 0..5 {
        assert_eq!(
            g.cmd(DemandCommand::UpgradeWebsite),
            CommandOutcome::Applied
        );
    }
    assert_eq!(
        g.cmd(DemandCommand::UpgradeWebsite),
        CommandOutcome::Rejected("max_level".into())
    );
    assert!((g.world.demand.website_visibility - 0.6).abs() < 1e-9);
    g.cmd(DemandCommand::SetChannelManager(true));
    g.cmd(DemandCommand::SetCatDisclosed(true));
    assert!(g.world.demand.channel_manager && g.world.demand.cat_disclosed);
}

/// Instant book (GDD "Pacing: rules, not clicks"): matching requests are booked at once,
/// the rest wait in the inbox.
#[test]
fn instant_book_books_matching_requests_and_leaves_the_rest() {
    use sim_core::domain::guests::InstantBook;
    let rules = InstantBook {
        enabled: true,
        max_party: 2,
        min_nights: 2,
        max_nights: 7,
    };
    assert!(rules.accepts(2, 2));
    assert!(!rules.accepts(3, 2), "party too big");
    assert!(!rules.accepts(2, 1), "too short");
    assert!(!rules.accepts(2, 8), "too long");
    assert!(!InstantBook::default().accepts(1, 2), "off by default");

    let mut g = Game::new(1);
    assert_eq!(
        g.cmd(DemandCommand::SetInstantBook(rules)),
        CommandOutcome::Applied
    );
    let mut booked = 0;
    let mut waiting = 0;
    for d in 0..120 {
        g.day_start(d);
        for r in &g.world.demand.requests {
            let party = g.world.demand.guests[&r.guest].party;
            assert!(
                !rules.accepts(party, r.nights),
                "a matching request was left waiting"
            );
            waiting += 1;
        }
        g.world.demand.requests.clear();
    }
    for b in g.world.demand.bookings.values() {
        assert!(rules.accepts(b.party, b.nights));
        booked += 1;
    }
    assert!(
        booked > 0 && waiting > 0,
        "booked {booked}, waiting {waiting}"
    );
}

#[test]
fn instant_book_raises_the_request_rate_and_rejects_bad_rules() {
    use sim_core::domain::guests::InstantBook;
    let mut g = Game::new(1);
    let bad = InstantBook {
        enabled: true,
        min_nights: 3,
        max_nights: 2,
        ..InstantBook::default()
    };
    assert!(matches!(
        g.cmd(DemandCommand::SetInstantBook(bad)),
        CommandOutcome::Rejected(_)
    ));
    let off = sim_demand::rate::day_factor(&g.world, &g.tuning.demand, Day(0));
    g.cmd(DemandCommand::SetInstantBook(InstantBook {
        enabled: true,
        ..InstantBook::default()
    }));
    let on = sim_demand::rate::day_factor(&g.world, &g.tuning.demand, Day(0));
    assert!((on / off - g.tuning.demand.instant_book_visibility).abs() < 1e-9);
}
