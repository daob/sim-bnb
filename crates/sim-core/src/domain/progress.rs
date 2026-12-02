//! Campaign progression, Life score and fail states. Owner: `sim-engine` (progress module).
//! GDD: "Progression, goals and endings".

use crate::time::Day;
use serde::{Deserialize, Serialize};

/// Campaign chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Chapter {
    /// Months 1–3.
    SpareRoom,
    /// To the end of summer.
    FirstSeason,
    /// End of year one.
    KorDecision,
    /// Year two.
    SecondRoom,
    /// Year three.
    HomeThatWorks,
    /// Campaign over.
    Finished,
}

/// The five Life-score parts, each 0–100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LifeScore {
    /// Net-worth growth vs the no-B&B baseline.
    pub money: f64,
    /// Average harmony.
    pub family: f64,
    /// Rating and repeat guests.
    pub reputation: f64,
    /// Goodwill and municipality attitude.
    pub community: f64,
    /// Clean record.
    pub compliance: f64,
}

impl LifeScore {
    /// L = 0.30 money + 0.30 family + 0.20 reputation + 0.10 community + 0.10 compliance.
    pub fn total(&self) -> f64 {
        0.30 * self.money
            + 0.30 * self.family
            + 0.20 * self.reputation
            + 0.10 * self.community
            + 0.10 * self.compliance
    }
}

/// Fail states (each warned at least two weeks ahead).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailState {
    /// Bank meeting failed twice in 6 months.
    Bankruptcy,
    /// Third serious violation.
    PermitWithdrawn,
    /// Harmony under 10 for 14 days.
    FamilyClosed,
    /// Two burnouts in 6 months (closed one season, not game over).
    DoctorsOrders,
}

/// Saved progression state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressState {
    /// Current chapter.
    pub chapter: Chapter,
    /// Latest Life score.
    pub life: LifeScore,
    /// Active warnings: (fail state, day it would trigger).
    pub warnings: Vec<(FailState, Day)>,
    /// Game over, if reached.
    pub ended: Option<FailState>,
}

impl Default for ProgressState {
    fn default() -> Self {
        ProgressState {
            chapter: Chapter::SpareRoom,
            life: LifeScore::default(),
            warnings: Vec::new(),
            ended: None,
        }
    }
}
