//! The five GDD strategies (GDD "Targets for playtests and bots", "How to tune"): Balanced,
//! Greedy, Cosy, Rule-breaker and Lazy. Each is one [`Strategy`] (a set of habits) played by
//! the same [`StrategyBot`], so the strategies differ only in data.
//!
//! What every strategy that wants paying guests must do (see `StarterBot`): give a room the
//! guest role and furnish a bed (`Room::bookable_on`), get the registration number (or the
//! platforms delist it), apply for the permit, and list on a channel. A legal strategy also
//! completes food hygiene, buys the fire-safety kit and accepts requests only once the permit
//! is granted; the Rule-breaker skips those on purpose.

use crate::Bot;
use sim_core::domain::guests::{Attraction, BookingStatus, Channel, DemandCommand, ReplyStyle};
use sim_core::domain::house::{FurnishItem, HouseCommand, HouseSystem, RoomRole, Tier, Upgrade};
use sim_core::domain::household::{FamilyTime, HouseholdCommand, OpeningChoice};
use sim_core::domain::ops::{HelpKind, OpsCommand};
use sim_core::domain::rules::{ComplianceItem, PermitStatus, RulesCommand};
use sim_core::domain::stay::{ReviewReplyTone, StayCommand};
use sim_core::money::Cents;
use sim_core::time::{Date, Weekday};
use sim_core::{Day, PlayerCommand, World};

/// A guest room a strategy opens: the layout key of the space and the day (from the game
/// start) it is converted, furnished and priced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomPlan {
    /// Room key from the house layout (`"attic"`, `"small_bedroom"`, `"study"`).
    pub key: &'static str,
    /// Day index on which the room is set up.
    pub open_day: u32,
}

/// Year-one upgrades bought on a bank loan ("reckless upgrades in year one").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Splurge {
    /// Day index of the spend.
    pub day: u32,
    /// Loan taken that day.
    pub loan: Cents,
    /// Upgrades bought for the first guest room.
    pub first_room: &'static [Upgrade],
    /// Upgrades bought for every guest room.
    pub every_room: &'static [Upgrade],
}

/// The habits of one strategy. All numbers are bot behaviour, not game tuning.
#[derive(Debug, Clone, PartialEq)]
pub struct Strategy {
    /// Short name (CLI and CSV).
    pub name: &'static str,
    /// Rooms to open.
    pub rooms: &'static [RoomPlan],
    /// Tier of bed, linen and decor.
    pub tier: Tier,
    /// Breakfast set-up and menu tier.
    pub breakfast: Tier,
    /// Sun–Thu and Fri/Sat price in euros.
    pub price: (i64, i64),
    /// Minimum stay in nights.
    pub min_stay: u32,
    /// Platforms to list on.
    pub channels: &'static [Channel],
    /// Food hygiene and the fire-safety kit (the registration number and the permit
    /// application are done by every strategy).
    pub legal: bool,
    /// Accept requests before the permit is granted (unpermitted stays). Otherwise only
    /// stays that arrive after the permit decision day are accepted while it is pending.
    pub accept_before_permit: bool,
    /// Stop accepting requests while host stress is above this.
    pub stress_cap: f64,
    /// Take tomorrow off when stress is above this (and nobody arrives tomorrow).
    pub day_off_stress: Option<f64>,
    /// Hire a cleaner once this many guest rooms are open.
    pub cleaner_at_rooms: Option<usize>,
    /// Answer guest messages (personal replies), send the ticket tip once a guest's
    /// wishlist is known, and reply calmly to reviews.
    pub replies: bool,
    /// Ask every departing guest for a review.
    pub ask_reviews: bool,
    /// Repair broken systems.
    pub repairs: bool,
    /// Family dinner every Sunday and a family day on the first Sunday of the month.
    pub family_time: bool,
    /// Breakfast chat minutes per guest-morning.
    pub chat_minutes: u32,
    /// House upgrades bought on day one (no room), e.g. mesh Wi-Fi for the weak attic signal.
    pub start_upgrades: &'static [Upgrade],
    /// Year-one spend on credit, if any.
    pub splurge: Option<Splurge>,
    /// Plan family trips at the start of each year (the second weekend of every month and a
    /// week in July) and keep taking guests on those nights with nobody at home.
    pub trips_with_guests: bool,
}

/// Attractions whose tickets sell out in peak season (the GDD's Van Gogh Museum, Anne Frank
/// House and Keukenhof): the ones a ticket tip is for.
const TICKETED: [Attraction; 3] = [
    Attraction::VanGogh,
    Attraction::AnneFrank,
    Attraction::Keukenhof,
];

const ATTIC: RoomPlan = RoomPlan {
    key: "attic",
    open_day: 0,
};
const SECOND_ROOM_SPRING: RoomPlan = RoomPlan {
    key: "small_bedroom",
    open_day: 90,
};
const SECOND_ROOM_NOW: RoomPlan = RoomPlan {
    key: "small_bedroom",
    open_day: 0,
};
const STUDY_NOW: RoomPlan = RoomPlan {
    key: "study",
    open_day: 0,
};

impl Strategy {
    /// Balanced: good furnishing at €105/€125, fully legal, the second room in April with
    /// a cleaner, days off when stress runs high, answers messages and reviews.
    pub fn balanced() -> Strategy {
        Strategy {
            name: "balanced",
            rooms: &[ATTIC, SECOND_ROOM_SPRING],
            tier: Tier::Good,
            breakfast: Tier::Good,
            price: (105, 125),
            min_stay: 1,
            channels: &[Channel::PlatformA],
            legal: true,
            accept_before_permit: false,
            stress_cap: 85.0,
            day_off_stress: Some(70.0),
            cleaner_at_rooms: Some(2),
            replies: true,
            ask_reviews: true,
            repairs: true,
            family_time: false,
            chat_minutes: 10,
            start_upgrades: &[Upgrade::MeshWifi],
            splurge: None,
            trips_with_guests: false,
        }
    }

    /// Greedy: two rooms from day one on two platforms, higher prices, accepts everything,
    /// no help and no days off, and in spring borrows €15,000 for an en-suite and air
    /// conditioning (the GDD's "reckless upgrades in year one").
    pub fn greedy() -> Strategy {
        Strategy {
            name: "greedy",
            rooms: &[ATTIC, SECOND_ROOM_NOW],
            tier: Tier::Good,
            breakfast: Tier::Basic,
            price: (115, 140),
            min_stay: 1,
            channels: &[Channel::PlatformA, Channel::PlatformB],
            legal: true,
            accept_before_permit: false,
            stress_cap: f64::INFINITY,
            day_off_stress: None,
            cleaner_at_rooms: None,
            replies: true,
            ask_reviews: true,
            repairs: true,
            family_time: false,
            chat_minutes: 0,
            start_upgrades: &[Upgrade::MeshWifi],
            splurge: Some(Splurge {
                day: 75,
                loan: Cents::euros(15_000),
                first_room: &[Upgrade::EnSuite],
                every_room: &[Upgrade::AirConditioning],
            }),
            trips_with_guests: false,
        }
    }

    /// Cosy: one premium room, two-night minimum, premium breakfast and long chats, takes
    /// few guests when stressed, plans family time every week.
    pub fn cosy() -> Strategy {
        Strategy {
            name: "cosy",
            rooms: &[ATTIC],
            tier: Tier::Premium,
            breakfast: Tier::Premium,
            price: (125, 145),
            min_stay: 2,
            channels: &[Channel::PlatformA],
            legal: true,
            accept_before_permit: false,
            stress_cap: 50.0,
            day_off_stress: Some(45.0),
            cleaner_at_rooms: None,
            replies: true,
            ask_reviews: true,
            repairs: true,
            family_time: true,
            chat_minutes: 20,
            start_upgrades: &[Upgrade::MeshWifi],
            splurge: None,
            trips_with_guests: false,
        }
    }

    /// Rule-breaker: three rooms from day one (attic, small bedroom, study) on two
    /// platforms, skips food hygiene and the fire-safety kit, and goes on family trips while
    /// guests stay (no resident at home: a serious violation). It waits for the permit,
    /// because paid stays before it get the application refused for a year (RUL-1).
    pub fn rule_breaker() -> Strategy {
        Strategy {
            name: "rule_breaker",
            rooms: &[ATTIC, SECOND_ROOM_NOW, STUDY_NOW],
            tier: Tier::Good,
            breakfast: Tier::Basic,
            price: (95, 115),
            min_stay: 1,
            channels: &[Channel::PlatformA, Channel::PlatformB],
            legal: false,
            accept_before_permit: false,
            stress_cap: 85.0,
            day_off_stress: None,
            cleaner_at_rooms: Some(2),
            replies: true,
            ask_reviews: false,
            repairs: true,
            family_time: false,
            chat_minutes: 0,
            start_upgrades: &[],
            splurge: None,
            trips_with_guests: true,
        }
    }

    /// Lazy (careless play): one basic room, legal paperwork, accepts everything, never
    /// answers messages or reviews, never repairs, no breakfast chat.
    pub fn lazy() -> Strategy {
        Strategy {
            name: "lazy",
            rooms: &[ATTIC],
            tier: Tier::Basic,
            breakfast: Tier::Basic,
            price: (95, 110),
            min_stay: 1,
            channels: &[Channel::PlatformA],
            legal: true,
            accept_before_permit: false,
            stress_cap: f64::INFINITY,
            day_off_stress: None,
            cleaner_at_rooms: None,
            replies: false,
            ask_reviews: false,
            repairs: false,
            family_time: false,
            chat_minutes: 0,
            start_upgrades: &[],
            splurge: None,
            trips_with_guests: false,
        }
    }

    /// All five, in report order.
    pub fn all() -> [Strategy; 5] {
        [
            Strategy::balanced(),
            Strategy::greedy(),
            Strategy::cosy(),
            Strategy::rule_breaker(),
            Strategy::lazy(),
        ]
    }

    /// Strategy by name.
    pub fn by_name(name: &str) -> Option<Strategy> {
        Strategy::all().into_iter().find(|s| s.name == name)
    }
}

/// Plays a [`Strategy`]. Looks at the world once a day at 00:00.
#[derive(Debug, Clone)]
pub struct StrategyBot {
    s: Strategy,
    started: bool,
    rooms_done: usize,
    cleaner_hired: bool,
    splurged: bool,
}

impl StrategyBot {
    /// A bot for `strategy`.
    pub fn new(strategy: Strategy) -> StrategyBot {
        StrategyBot {
            s: strategy,
            started: false,
            rooms_done: 0,
            cleaner_hired: false,
            splurged: false,
        }
    }

    fn day0(&self, cmds: &mut Vec<PlayerCommand>) {
        let s = &self.s;
        cmds.push(PlayerCommand::Household(HouseholdCommand::ChooseOpening(
            OpeningChoice::QuitJob,
        )));
        cmds.push(PlayerCommand::Rules(RulesCommand::Complete(
            ComplianceItem::RegistrationNumber,
        )));
        if s.legal {
            cmds.push(PlayerCommand::Rules(RulesCommand::Complete(
                ComplianceItem::FoodHygiene,
            )));
            cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                upgrade: Upgrade::FireSafetyKit,
                room: None,
            }));
        }
        for &upgrade in s.start_upgrades {
            cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                upgrade,
                room: None,
            }));
        }
        cmds.push(PlayerCommand::Rules(RulesCommand::ApplyForPermit));
        for &channel in s.channels {
            cmds.push(PlayerCommand::Demand(DemandCommand::SetChannelListed {
                channel,
                listed: true,
            }));
        }
        cmds.push(PlayerCommand::Ops(OpsCommand::SetBreakfastTier(
            s.breakfast,
        )));
        cmds.push(PlayerCommand::Ops(OpsCommand::SetChatMinutes(
            s.chat_minutes,
        )));
    }

    fn open_rooms(&mut self, world: &World, cmds: &mut Vec<PlayerCommand>) {
        let today = world.today().0;
        while let Some(plan) = self.s.rooms.get(self.rooms_done) {
            if plan.open_day > today {
                break;
            }
            self.rooms_done += 1;
            let Some(room) = world.house.rooms.iter().find(|r| r.key == plan.key) else {
                continue;
            };
            let room = room.id;
            cmds.push(PlayerCommand::House(HouseCommand::SetRole {
                room,
                role: RoomRole::Guest,
            }));
            for item in [FurnishItem::Bed, FurnishItem::Linen, FurnishItem::Decor] {
                cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                    room,
                    item,
                    tier: self.s.tier,
                }));
            }
            if self.rooms_done == 1 {
                cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                    room,
                    item: FurnishItem::BreakfastSetup,
                    tier: self.s.breakfast,
                }));
            }
            cmds.push(PlayerCommand::Demand(DemandCommand::SetPrice {
                room,
                nightly: Cents::euros(self.s.price.0),
                weekend: Some(Cents::euros(self.s.price.1)),
            }));
            if self.s.min_stay > 1 {
                cmds.push(PlayerCommand::Demand(DemandCommand::SetMinStay {
                    room,
                    nights: self.s.min_stay,
                }));
            }
        }
    }

    fn splurge(&mut self, world: &World, cmds: &mut Vec<PlayerCommand>) {
        let Some(sp) = self.s.splurge else { return };
        if self.splurged || world.today().0 < sp.day {
            return;
        }
        self.splurged = true;
        cmds.push(PlayerCommand::Rules(RulesCommand::TakeLoan(sp.loan)));
        let mut rooms = world.house.guest_rooms().map(|r| r.id);
        if let Some(first) = rooms.next() {
            for &upgrade in sp.first_room {
                cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                    upgrade,
                    room: Some(first),
                }));
            }
        }
        for room in world.house.guest_rooms().map(|r| r.id) {
            for &upgrade in sp.every_room {
                cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                    upgrade,
                    room: Some(room),
                }));
            }
        }
    }

    fn upkeep(&mut self, world: &World, cmds: &mut Vec<PlayerCommand>) {
        let s = &self.s;
        let today = world.today();
        if let Some(n) = s.cleaner_at_rooms
            && !self.cleaner_hired
            && world.house.guest_rooms().count() >= n
        {
            self.cleaner_hired = true;
            cmds.push(PlayerCommand::Ops(OpsCommand::Hire(HelpKind::Cleaner)));
        }
        if let PermitStatus::Refused { until } = world.rules.permit
            && today > until
        {
            cmds.push(PlayerCommand::Rules(RulesCommand::ApplyForPermit));
        }
        if s.repairs {
            for system in HouseSystem::ALL {
                if world.house.is_broken(system) {
                    cmds.push(PlayerCommand::House(HouseCommand::Repair {
                        system,
                        replace: false,
                    }));
                }
            }
        }
        if s.replies {
            for b in world.demand.bookings.values() {
                if b.status == BookingStatus::Confirmed
                    && b.messages.iter().any(|m| m.reply.is_none())
                {
                    cmds.push(PlayerCommand::Demand(DemandCommand::ReplyToMessage {
                        booking: b.id,
                        style: ReplyStyle::Personal,
                    }));
                }
            }
            for b in world.demand.bookings.values() {
                let ticketed = world.demand.guests.get(&b.guest).is_some_and(|g| {
                    g.wishlist_known && g.wishlist.iter().any(|a| TICKETED.contains(a))
                });
                if b.status == BookingStatus::Confirmed && b.ticket_warning.is_none() && ticketed {
                    cmds.push(PlayerCommand::Demand(DemandCommand::SendTicketWarning(
                        b.id,
                    )));
                }
            }
            for r in world.stay.reviews.iter().filter(|r| r.reply.is_none()) {
                if r.publish <= today {
                    cmds.push(PlayerCommand::Stay(StayCommand::ReplyToReview {
                        review: r.id,
                        tone: ReviewReplyTone::Calm,
                    }));
                }
            }
        }
        if s.ask_reviews {
            for b in world.demand.bookings.values() {
                if !b.review_asked && b.departure() == today && b.status == BookingStatus::CheckedIn
                {
                    cmds.push(PlayerCommand::Stay(StayCommand::AskForReview(b.id)));
                }
            }
        }
        let host = world.household.host.as_ref();
        let stress = host.map_or(0.0, |h| h.stress);
        let tomorrow = today.plus(1);
        if let Some(cap) = s.day_off_stress
            && stress > cap
            && !world.household.days_off.contains(&tomorrow)
            && !world
                .demand
                .in_house_on(tomorrow)
                .any(|b| b.arrival == tomorrow)
        {
            cmds.push(PlayerCommand::Household(HouseholdCommand::TakeDayOff(
                tomorrow,
            )));
        }
        if s.trips_with_guests {
            for day in trip_days(world) {
                cmds.push(PlayerCommand::Household(HouseholdCommand::PlanFamilyTime {
                    kind: FamilyTime::Trip,
                    day,
                }));
            }
        }
        if s.family_time && world.clock.date_of(today).weekday() == Weekday::Sun {
            cmds.push(PlayerCommand::Household(HouseholdCommand::PlanFamilyTime {
                kind: FamilyTime::Dinner,
                day: today,
            }));
            if world.clock.date_of(today).day <= 7 {
                cmds.push(PlayerCommand::Household(HouseholdCommand::PlanFamilyTime {
                    kind: FamilyTime::Day,
                    day: today,
                }));
            }
        }
    }

    fn accept(&self, world: &World, cmds: &mut Vec<PlayerCommand>) {
        let s = &self.s;
        // While the permit application is pending, take bookings that arrive after the
        // decision day: the permit is needed before a paid stay, not before a booking.
        let first_arrival = if s.accept_before_permit || world.rules.permitted() {
            Day(0)
        } else if let PermitStatus::Applied { decision } = world.rules.permit {
            decision.plus(1)
        } else {
            return;
        };
        let today: Day = world.today();
        let host = world.household.host.as_ref();
        if host.is_some_and(|h| h.stress > s.stress_cap || h.burned_out_on(today)) {
            return;
        }
        for r in world
            .demand
            .requests
            .iter()
            .filter(|r| r.arrival >= first_arrival)
        {
            cmds.push(PlayerCommand::Demand(DemandCommand::Accept(r.id)));
        }
    }
}

/// Trips planned on 1 January for the whole year, before any guest has booked: the second
/// Saturday and Sunday of every month and 14–20 July.
fn trip_days(world: &World) -> Vec<Day> {
    let date = world.clock.date_of(world.today());
    if (date.month, date.day) != (1, 1) {
        return Vec::new();
    }
    let y = date.year;
    let mut dates = Vec::new();
    for m in 1..=12 {
        let first = Date::new(y, m, 1);
        if let Some(sat) = (7..14)
            .map(|d| first.add_days(d))
            .find(|d| d.weekday() == Weekday::Sat)
        {
            dates.extend([sat, sat.add_days(1)]);
        }
    }
    dates.extend((14..=20).map(|d| Date::new(y, 7, d)));
    dates
        .into_iter()
        .filter_map(|d| world.clock.day_of(d))
        .collect()
}

impl Bot for StrategyBot {
    fn name(&self) -> &'static str {
        self.s.name
    }

    fn act(&mut self, world: &World) -> Vec<PlayerCommand> {
        let mut cmds = Vec::new();
        if !self.started {
            self.started = true;
            self.day0(&mut cmds);
        }
        self.open_rooms(world, &mut cmds);
        self.splurge(world, &mut cmds);
        self.upkeep(world, &mut cmds);
        self.accept(world, &mut cmds);
        cmds
    }
}
