//! Test harness: a world with the Diemen house, the attic as guest room, the default family,
//! and hand-built bookings whose statuses the tests set directly (DEM-2 and OPS-1 do it in
//! the real game).

#![allow(dead_code)]

use sim_core::domain::calendar::Weather;
use sim_core::domain::guests::{
    Archetype, Booking, BookingStatus, CancellationPolicy, Channel, Guest, GuestTraits, Lang,
    Segment,
};
use sim_core::domain::house::{RoomRole, Tier};
use sim_core::domain::household::HostState;
use sim_core::ids::{BookingId, GuestId, RequestId, RoomId};
use sim_core::{
    Cents, Ctx, Day, NewGameConfig, PlayerCommand, SimEvent, SimEventKind, Subsystem, Tick, Tuning,
    World,
};
use sim_stay::StaySystem;
use std::collections::BTreeMap;

/// A test game.
pub struct Game {
    pub world: World,
    pub tuning: Tuning,
    pub events: Vec<SimEvent>,
    pub attic: RoomId,
}

impl Game {
    pub fn new(seed: u64) -> Game {
        let tuning = Tuning::default();
        let mut world = World::new(
            NewGameConfig {
                seed,
                ..NewGameConfig::default()
            },
            &tuning,
        );
        world.house = sim_content::presets::diemen_terraced(&mut world.ids);
        world.household.members = sim_content::presets::default_family(&mut world.ids, 70.0);
        world.household.host = Some(HostState {
            member: world.household.members[0].id,
            energy: 100.0,
            stress: 0.0,
            skills: BTreeMap::new(),
            hours_week: 0.0,
            hours_year: 0.0,
            high_stress_days: 0,
            burnout_until: None,
            burnouts: Vec::new(),
        });
        let attic = world
            .house
            .rooms
            .iter()
            .find(|r| r.key == "attic")
            .map(|r| r.id)
            .expect("attic");
        let room = world.house.room_mut(attic).expect("attic");
        room.role = RoomRole::Guest;
        room.bed_tier = Some(Tier::Good);
        room.decor_tier = Some(Tier::Good);
        let mut g = Game {
            world,
            tuning,
            events: Vec::new(),
            attic,
        };
        let now = g.world.now();
        let mut ctx = Ctx::new(&g.tuning, now, &mut g.events);
        StaySystem.on_new_game(&mut g.world, &mut ctx);
        g
    }

    /// Mild weather for today (no temperature effects).
    pub fn mild_weather(&mut self) {
        self.weather(18.0, false);
    }

    pub fn weather(&mut self, temp: f64, heatwave: bool) {
        self.world.calendar.weather_day = self.world.today();
        self.world.calendar.today = Weather {
            temp_max_c: temp,
            heatwave,
            ..Weather::default()
        };
    }

    pub fn guest(&mut self, archetype: Archetype, traits: GuestTraits) -> GuestId {
        let id = self.world.ids.guest();
        let segment = self
            .tuning
            .demand
            .archetypes
            .iter()
            .find(|s| s.archetype == archetype)
            .map_or(Segment::Standard, |s| s.segment);
        self.world.demand.guests.insert(
            id,
            Guest {
                id,
                first_name: "Ilse".into(),
                archetype,
                segment,
                lang: Lang::En,
                party: 2,
                traits,
                need: None,
                wishlist: vec![],
                wishlist_known: false,
                difficult: false,
                repeat_of: None,
            },
        );
        id
    }

    pub fn book(&mut self, guest: GuestId, arrival: u32, prices: Vec<Cents>) -> BookingId {
        let id = self.world.ids.booking();
        self.world.demand.bookings.insert(
            id,
            Booking {
                id,
                request: RequestId(0),
                guest,
                room: self.attic,
                arrival: Day(arrival),
                nights: prices.len() as u32,
                party: 2,
                channel: Channel::PlatformA,
                prices,
                extras: Cents::ZERO,
                policy: CancellationPolicy::Moderate,
                status: BookingStatus::Confirmed,
                messages: vec![],
                ticket_warning: None,
                review_asked: false,
            },
        );
        id
    }

    pub fn set_status(&mut self, b: BookingId, s: BookingStatus) {
        self.world
            .demand
            .bookings
            .get_mut(&b)
            .expect("booking")
            .status = s;
    }

    pub fn at(&mut self, day: u32, hour: u32) {
        self.world.clock.now = Tick::at(Day(day), hour, 0);
    }

    pub fn day_start(&mut self, day: u32) {
        self.world.clock.now = Day(day).start();
        let mut ctx = Ctx::new(&self.tuning, self.world.now(), &mut self.events);
        StaySystem.on_day_start(&mut self.world, &mut ctx);
    }

    pub fn tick(&mut self) {
        let mut ctx = Ctx::new(&self.tuning, self.world.now(), &mut self.events);
        StaySystem.on_tick(&mut self.world, &mut ctx);
    }

    pub fn day_end(&mut self, day: u32) {
        self.world.clock.now = Tick::at(Day(day), 23, 50);
        let mut ctx = Ctx::new(&self.tuning, self.world.now(), &mut self.events);
        StaySystem.on_day_end(&mut self.world, &mut ctx);
    }

    pub fn cmd(&mut self, c: sim_core::domain::stay::StayCommand) -> sim_core::CommandOutcome {
        let mut ctx = Ctx::new(&self.tuning, self.world.now(), &mut self.events);
        StaySystem.handle_command(&mut self.world, &PlayerCommand::Stay(c), &mut ctx)
    }

    /// Scores emitted so far, by booking.
    pub fn scores(&self) -> Vec<(BookingId, f64)> {
        self.events
            .iter()
            .filter_map(|e| match &e.kind {
                SimEventKind::Stay(sim_core::domain::stay::StayEvent::StayScored {
                    booking,
                    score,
                }) => Some((*booking, *score)),
                _ => None,
            })
            .collect()
    }

    /// The fair price for a guest in the attic on a normal night.
    pub fn fair(&self, guest: GuestId) -> Cents {
        let seg = self.world.demand.guests[&guest].segment;
        let q = self.world.house.room(self.attic).expect("attic").quality();
        sim_stay::factors::fair_price(self.tuning.demand.p_ref[seg.index()], q, 1.0)
    }
}
