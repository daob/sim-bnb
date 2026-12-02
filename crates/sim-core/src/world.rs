//! The [`World`]: all saved simulation state in one plain struct.
//!
//! Each feature owns one field (see `domain/`). The frontend reads a `&World` snapshot.

use crate::domain::calendar::CalendarState;
use crate::domain::events::{Difficulty, EventsState};
use crate::domain::finance::FinanceState;
use crate::domain::guests::DemandState;
use crate::domain::house::HouseState;
use crate::domain::household::HouseholdState;
use crate::domain::ops::OpsState;
use crate::domain::progress::ProgressState;
use crate::domain::rules::RulesState;
use crate::domain::stay::StayState;
use crate::ids::{IdAlloc, NarrationId};
use crate::money::{Cents, Ledger};
use crate::narration::{NarrationCard, NarrationOutbox, NarrationRequest, Priority};
use crate::rng::RngStreams;
use crate::time::{Clock, Date, Day, Tick};
use crate::tuning::Tuning;
use serde::{Deserialize, Serialize};

/// Settings that define a new game. Together with the command log they reproduce a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewGameConfig {
    /// Master seed.
    pub seed: u64,
    /// Calendar date of day 0.
    pub start: Date,
    /// Difficulty.
    pub difficulty: Difficulty,
    /// Scenario key (`"diemen"`).
    pub scenario: String,
    /// House layout key (`"diemen_terraced"`).
    pub layout: String,
    /// Household preset key (`"default_family"`).
    pub household: String,
}

impl Default for NewGameConfig {
    fn default() -> Self {
        NewGameConfig {
            seed: 1,
            start: Date::GAME_START,
            difficulty: Difficulty::Normal,
            scenario: "diemen".into(),
            layout: "diemen_terraced".into(),
            household: "default_family".into(),
        }
    }
}

/// All simulation state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    /// Save format version ([`crate::SAVE_VERSION`]).
    pub version: u32,
    /// How this game was created.
    pub config: NewGameConfig,
    /// Clock.
    pub clock: Clock,
    /// Seeded random streams.
    pub rng: RngStreams,
    /// Id allocator.
    pub ids: IdAlloc,
    /// Weather and market calendar (sim-calendar).
    pub calendar: CalendarState,
    /// Guests, requests, bookings, prices (sim-demand).
    pub demand: DemandState,
    /// House (sim-house).
    pub house: HouseState,
    /// Family and host (sim-household).
    pub household: HouseholdState,
    /// Task board (sim-ops).
    pub ops: OpsState,
    /// Stays, reviews, rating (sim-stay).
    pub stay: StayState,
    /// Regulation and tax (sim-rules).
    pub rules: RulesState,
    /// Cash, loans (sim-rules).
    pub finance: FinanceState,
    /// Event deck (sim-events).
    pub events: EventsState,
    /// Campaign and Life score (sim-engine).
    pub progress: ProgressState,
    /// Narration requests waiting for the narrator. Transient: not saved, not hashed, not
    /// compared. The engine hands them to the frontend; ids are allocated from `ids`, which
    /// is saved, so they stay stable across replays.
    #[serde(skip)]
    pub narration: NarrationOutbox,
}

impl PartialEq for World {
    /// Compares saved state only (everything except the transient narration outbox).
    fn eq(&self, other: &World) -> bool {
        serde_json::to_string(self).ok() == serde_json::to_string(other).ok()
    }
}

impl World {
    /// A blank world for a new game. Subsystems fill it in `on_new_game`.
    pub fn new(config: NewGameConfig, tuning: &Tuning) -> World {
        let events = EventsState {
            difficulty: config.difficulty,
            ..EventsState::default()
        };
        World {
            version: crate::SAVE_VERSION,
            clock: Clock::new(config.start),
            rng: RngStreams::new(config.seed),
            ids: IdAlloc::default(),
            calendar: CalendarState::default(),
            demand: DemandState::default(),
            house: HouseState {
                layout: config.layout.clone(),
                ..HouseState::default()
            },
            household: HouseholdState {
                preset: config.household.clone(),
                ..HouseholdState::default()
            },
            ops: OpsState::default(),
            stay: StayState::default(),
            rules: RulesState::default(),
            finance: FinanceState {
                ledger: Ledger::new(tuning.finance.start_cash),
                ..FinanceState::default()
            },
            events,
            progress: ProgressState::default(),
            narration: NarrationOutbox::default(),
            config,
        }
    }

    /// Current tick.
    pub fn now(&self) -> Tick {
        self.clock.now
    }
    /// Today's day index.
    pub fn today(&self) -> Day {
        self.clock.today()
    }
    /// Today's calendar date.
    pub fn date(&self) -> Date {
        self.clock.date()
    }
    /// Household cash.
    pub fn cash(&self) -> Cents {
        self.finance.ledger.balance()
    }

    /// True if paying `cost` keeps cash at or above the overdraft limit
    /// (GDD "Cash and failure"). Use it before any player purchase.
    pub fn can_afford(&self, cost: Cents, finance: &crate::domain::finance::FinanceTuning) -> bool {
        self.cash() - cost >= finance.overdraft_limit
    }

    /// Post a ledger line dated today. Any subsystem may post its own income and costs.
    pub fn post(&mut self, account: crate::money::Account, amount: Cents, memo: impl Into<String>) {
        let day = self.today();
        self.finance.ledger.post(day, account, amount, memo);
    }

    /// Queue a narration request and return its id. Store the id where the text is shown
    /// (e.g. `Review::text`).
    pub fn request_narration(
        &mut self,
        card: NarrationCard,
        priority: Priority,
        due: Tick,
    ) -> NarrationId {
        let id = self.ids.narration();
        self.narration.pending.push(NarrationRequest {
            id,
            card,
            priority,
            requested: self.clock.now,
            due,
        });
        id
    }

    /// Stable hash of the whole state (see [`crate::hash`]).
    pub fn state_hash(&self) -> u64 {
        crate::hash::state_hash(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_world_roundtrips_through_json() {
        let w = World::new(NewGameConfig::default(), &Tuning::default());
        let json = serde_json::to_string(&w).unwrap();
        let back: World = serde_json::from_str(&json).unwrap();
        assert_eq!(w, back);
        assert_eq!(w.state_hash(), back.state_hash());
        assert_eq!(w.cash(), Cents::euros(9000));
    }

    #[test]
    fn can_afford_stops_at_the_overdraft_limit() {
        let t = Tuning::default();
        let w = World::new(NewGameConfig::default(), &t);
        // €9,000 cash, overdraft to −€2,500.
        assert!(w.can_afford(Cents::euros(11_500), &t.finance));
        assert!(!w.can_afford(Cents::euros(11_501), &t.finance));
    }

    #[test]
    fn floats_roundtrip_exactly() {
        let mut w = World::new(NewGameConfig::default(), &Tuning::default());
        w.stay.rating = 8.123_456_789_012_345;
        w.calendar.today.temp_max_c = 0.925_647_617_848_978_1;
        w.rules.goodwill = 1.0 / 3.0;
        let json = serde_json::to_string(&w).unwrap();
        let back: World = serde_json::from_str(&json).unwrap();
        assert_eq!(back.stay.rating.to_bits(), w.stay.rating.to_bits());
        assert_eq!(
            back.calendar.today.temp_max_c.to_bits(),
            w.calendar.today.temp_max_c.to_bits()
        );
        assert_eq!(back.rules.goodwill.to_bits(), w.rules.goodwill.to_bits());
    }

    #[test]
    fn tuning_roundtrips_through_json() {
        let t = Tuning::default();
        let back: Tuning = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(t, back);
    }
}
