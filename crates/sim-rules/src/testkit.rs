//! Test helpers: a world with the Diemen house and default family, hand-built bookings,
//! and a day-by-day driver that runs only the rules hooks in engine order.

use crate::RulesSystem;
use sim_core::domain::guests::{Booking, BookingStatus, CancellationPolicy, Channel};
use sim_core::domain::household::HostState;
use sim_core::ids::BookingId;
use sim_core::time::{TICKS_PER_DAY, Weekday};
use sim_core::{Account, Cents, Ctx, Day, NewGameConfig, SimEvent, Subsystem, Tick, Tuning, World};

/// A new world with the default house and family (no subsystems run).
pub fn world(t: &Tuning) -> World {
    let mut w = World::new(NewGameConfig::default(), t);
    w.house = sim_content::presets::house("diemen_terraced", &mut w.ids);
    w.household.members =
        sim_content::presets::default_family(&mut w.ids, t.household.start_harmony);
    w.household.host = Some(HostState {
        member: w.household.members[0].id,
        energy: 100.0,
        stress: 10.0,
        skills: Default::default(),
        hours_week: 0.0,
        hours_year: 0.0,
        high_stress_days: 0,
        burnout_until: None,
        burnouts: Vec::new(),
    });
    w
}

/// Add a checked-in booking in the first room.
pub fn add_booking(
    w: &mut World,
    arrival: Day,
    prices: Vec<Cents>,
    party: u8,
    channel: Channel,
) -> BookingId {
    let id = w.ids.booking();
    let request = w.ids.request();
    let guest = w.ids.guest();
    let room = w.house.rooms[0].id;
    w.demand.bookings.insert(
        id,
        Booking {
            id,
            request,
            guest,
            room,
            arrival,
            nights: prices.len() as u32,
            party,
            channel,
            prices,
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status: BookingStatus::CheckedIn,
            messages: Vec::new(),
            ticket_warning: None,
            review_asked: false,
        },
    );
    id
}

/// Sum of one account over the whole ledger.
pub fn sum(w: &World, account: Account) -> Cents {
    w.finance
        .ledger
        .entries()
        .iter()
        .filter(|e| e.account == account)
        .map(|e| e.amount)
        .sum()
}

/// Run day `day` as the engine would for the rules subsystem: `before` stands in for the
/// subsystems earlier in the hook order, then day/month/quarter/year end run.
pub fn run_day(
    w: &mut World,
    t: &Tuning,
    events: &mut Vec<SimEvent>,
    before: impl FnOnce(&mut World),
) {
    let sys = RulesSystem;
    let day = w.today();
    w.clock.now = Tick(day.start().0 + TICKS_PER_DAY as u64 - 1);
    before(w);
    let date = w.date();
    let mut ctx = Ctx::new(t, w.now(), events);
    sys.on_day_end(w, &mut ctx);
    if date.weekday() == Weekday::Sun {
        sys.on_week_end(w, &mut ctx);
    }
    if date.is_month_end() {
        sys.on_month_end(w, &mut ctx);
    }
    if date.is_quarter_end() {
        sys.on_quarter_end(w, &mut ctx);
    }
    if date.is_year_end() {
        sys.on_year_end(w, &mut ctx);
    }
    w.clock.now = w.clock.now.next();
}
