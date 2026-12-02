//! # sim-runner
//!
//! Runs games without graphics or a language model, for balancing and CI.
//!
//! * [`Bot`]: a scripted strategy that looks at the world once per day and submits commands.
//! * [`run`]: play one seed with one bot and collect a [`DayRow`] per day.
//! * [`to_csv`]: write rows as CSV.
//!
//! Ticket BOT-1 adds the five GDD strategies (Balanced, Greedy, Cosy, Rule-breaker, Lazy)
//! and the yearly summary that checks the balance targets.

pub mod bots;

use sim_core::domain::guests::BookingStatus;
use sim_core::{NewGameConfig, PlayerCommand, Tuning, World};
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
}

impl DayRow {
    /// Snapshot a world.
    pub fn of(seed: u64, bot: &'static str, w: &World) -> DayRow {
        let host = w.household.host.as_ref();
        DayRow {
            seed,
            bot,
            day: w.today().0,
            date: w.date().to_string(),
            cash_cents: w.cash().0,
            bookings: w
                .demand
                .bookings
                .values()
                .filter(|b| !matches!(b.status, BookingStatus::Cancelled { .. }))
                .count(),
            guests_tonight: w.demand.guests_on(w.today()),
            rating: w.stay.rating,
            harmony: w.household.household_harmony(),
            energy: host.map_or(0.0, |h| h.energy),
            stress: host.map_or(0.0, |h| h.stress),
            life_score: w.progress.life.total(),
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
        engine.run_days(1);
        // The row describes the day that just ended.
        let mut row = DayRow::of(seed, bot.name(), engine.world());
        let ended = sim_core::Day(row.day.saturating_sub(1));
        row.day = ended.0;
        row.date = engine.world().clock.date_of(ended).to_string();
        rows.push(row);
    }
    (engine, rows)
}

/// CSV header.
pub const CSV_HEADER: &str =
    "seed,bot,day,date,cash_cents,bookings,guests_tonight,rating,harmony,energy,stress,life_score";

/// Rows as CSV, with header.
pub fn to_csv(rows: &[DayRow]) -> String {
    let mut s = String::from(CSV_HEADER);
    s.push('\n');
    for r in rows {
        s.push_str(&format!(
            "{},{},{},{},{},{},{},{:.3},{:.2},{:.2},{:.2},{:.2}\n",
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
            r.life_score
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
