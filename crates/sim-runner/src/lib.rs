//! # sim-runner
//!
//! Runs games without graphics or a language model, for balancing and CI.
//!
//! * [`Bot`]: a scripted strategy that looks at the world once per day and submits commands.
//! * [`run`]: play one seed with one bot and collect a [`DayRow`] per day.
//! * [`to_csv`]: write rows as CSV.
//! * [`strategies`]: the five GDD strategies (Balanced, Greedy, Cosy, Rule-breaker, Lazy).
//! * [`summary`]: one [`summary::YearSummary`] per run and game year.
//! * [`report`]: many seeds × the five strategies, in parallel, and the GDD targets table.

pub mod bots;
pub mod report;
pub mod strategies;
pub mod summary;

use sim_core::domain::guests::BookingStatus;
use sim_core::domain::progress::FailState;
use sim_core::domain::rules::PermitStatus;
use sim_core::{Day, NewGameConfig, PlayerCommand, Tuning, World};
use sim_engine::Engine;

/// A scripted player.
pub trait Bot {
    /// Short name used on the command line and in CSV.
    fn name(&self) -> &'static str;
    /// Called at the start of every day (00:00, before any tick of that day runs).
    fn act(&mut self, world: &World) -> Vec<PlayerCommand>;
}

/// One CSV row: the state at the end of a day.
#[derive(Debug, Clone, PartialEq)]
pub struct DayRow {
    /// Seed.
    pub seed: u64,
    /// Bot name.
    pub bot: &'static str,
    /// Day index.
    pub day: u32,
    /// Calendar date.
    pub date: String,
    /// Cash in cents.
    pub cash_cents: i64,
    /// Outstanding loan principal in cents.
    pub debt_cents: i64,
    /// Bookings ever confirmed.
    pub bookings: usize,
    /// Guests sleeping in the house tonight.
    pub guests_tonight: u32,
    /// Displayed rating.
    pub rating: f64,
    /// Household harmony.
    pub harmony: f64,
    /// Host energy.
    pub energy: f64,
    /// Host stress.
    pub stress: f64,
    /// Life score total.
    pub life_score: f64,
    /// Guest rooms that could take guests on the night of `day` (`Room::bookable_on`).
    pub rooms_open: u32,
    /// Guest rooms with a guest in them on the night of `day`.
    pub rooms_sold: u32,
    /// Host hours worked this calendar year so far.
    pub host_hours_year: f64,
    /// The host was out with burnout on `day`.
    pub burned_out: bool,
    /// Permit status key: `none`, `applied`, `granted`, `refused` or `withdrawn`.
    pub permit: &'static str,
    /// Event cards drawn since the start (pending and resolved).
    pub cards: u32,
    /// Bank meetings called since the start.
    pub bank_meetings: u32,
    /// Fail state reached (`""` while the game runs).
    pub ended: &'static str,
}

/// Permit status as a CSV key.
pub fn permit_key(p: PermitStatus) -> &'static str {
    match p {
        PermitStatus::None => "none",
        PermitStatus::Applied { .. } => "applied",
        PermitStatus::Granted { .. } => "granted",
        PermitStatus::Refused { .. } => "refused",
        PermitStatus::Withdrawn { .. } => "withdrawn",
    }
}

/// Fail state as a CSV key.
pub fn fail_key(f: Option<FailState>) -> &'static str {
    match f {
        None => "",
        Some(FailState::Bankruptcy) => "bankruptcy",
        Some(FailState::PermitWithdrawn) => "permit_withdrawn",
        Some(FailState::FamilyClosed) => "family_closed",
        Some(FailState::DoctorsOrders) => "doctors_orders",
    }
}

impl DayRow {
    /// Snapshot a world for the night of `day` (normally the day that just ended).
    pub fn of(seed: u64, bot: &'static str, w: &World, day: Day) -> DayRow {
        let host = w.household.host.as_ref();
        let sold: std::collections::BTreeSet<_> = w
            .demand
            .bookings
            .values()
            .filter(|b| {
                b.covers_night(day)
                    && matches!(
                        b.status,
                        BookingStatus::CheckedIn | BookingStatus::CheckedOut
                    )
            })
            .map(|b| b.room)
            .collect();
        DayRow {
            seed,
            bot,
            day: day.0,
            date: w.clock.date_of(day).to_string(),
            cash_cents: w.cash().0,
            debt_cents: w.finance.debt().0,
            bookings: w
                .demand
                .bookings
                .values()
                .filter(|b| !matches!(b.status, BookingStatus::Cancelled { .. }))
                .count(),
            guests_tonight: w.demand.guests_on(day),
            rating: w.stay.rating,
            harmony: w.household.household_harmony(),
            energy: host.map_or(0.0, |h| h.energy),
            stress: host.map_or(0.0, |h| h.stress),
            life_score: w.progress.life.total(),
            rooms_open: w.house.rooms.iter().filter(|r| r.bookable_on(day)).count() as u32,
            rooms_sold: sold.len() as u32,
            host_hours_year: host.map_or(0.0, |h| h.hours_year),
            burned_out: host.is_some_and(|h| h.burned_out_on(day)),
            permit: permit_key(w.rules.permit),
            cards: (w.events.pending.len() + w.events.history.len()) as u32,
            bank_meetings: w.finance.bank_meetings.len() as u32,
            ended: fail_key(w.progress.ended),
        }
    }
}

/// Play `days` days of one seed with one bot.
pub fn run(seed: u64, days: u32, bot: &mut dyn Bot, tuning: &Tuning) -> (Engine, Vec<DayRow>) {
    let config = NewGameConfig {
        seed,
        ..NewGameConfig::default()
    };
    let mut engine = Engine::new_game(config, tuning.clone());
    let mut rows = Vec::with_capacity(days as usize);
    for _ in 0..days {
        for cmd in bot.act(engine.world()) {
            engine.submit(cmd);
        }
        let today = engine.world().today();
        engine.run_days(1);
        // The row describes the day (and night) that just ended.
        rows.push(DayRow::of(seed, bot.name(), engine.world(), today));
    }
    (engine, rows)
}

/// CSV header.
pub const CSV_HEADER: &str = "seed,bot,day,date,cash_cents,bookings,guests_tonight,rating,harmony,energy,stress,life_score,debt_cents,rooms_open,rooms_sold,host_hours_year,burned_out,permit,cards,bank_meetings,ended";

/// Rows as CSV, with header.
pub fn to_csv(rows: &[DayRow]) -> String {
    let mut s = String::from(CSV_HEADER);
    s.push('\n');
    for r in rows {
        s.push_str(&format!(
            "{},{},{},{},{},{},{},{:.3},{:.2},{:.2},{:.2},{:.2},{},{},{},{:.2},{},{},{},{},{}\n",
            r.seed,
            r.bot,
            r.day,
            r.date,
            r.cash_cents,
            r.bookings,
            r.guests_tonight,
            r.rating,
            r.harmony,
            r.energy,
            r.stress,
            r.life_score,
            r.debt_cents,
            r.rooms_open,
            r.rooms_sold,
            r.host_hours_year,
            u8::from(r.burned_out),
            r.permit,
            r.cards,
            r.bank_meetings,
            r.ended
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_a_short_game_and_writes_csv() {
        let mut bot = bots::StarterBot::default();
        let (_, rows) = run(3, 10, &mut bot, &Tuning::default());
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[0].day, 0);
        assert_eq!(rows[0].date, "2027-01-01");
        let csv = to_csv(&rows);
        assert_eq!(csv.lines().count(), 11);
    }
}
