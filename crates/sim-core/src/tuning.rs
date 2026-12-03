//! All tunable numbers in one serialisable struct. Defaults are the GDD values;
//! `sim-content` can load overrides from `data/tuning.ron` so a balance pass changes data,
//! not code.

use crate::domain::calendar::CalendarTuning;
use crate::domain::events::EventsTuning;
use crate::domain::finance::FinanceTuning;
use crate::domain::guests::DemandTuning;
use crate::domain::house::HouseTuning;
use crate::domain::household::HouseholdTuning;
use crate::domain::ops::OpsTuning;
use crate::domain::progress::ProgressTuning;
use crate::domain::rules::RulesTuning;
use crate::domain::stay::StayTuning;
use serde::{Deserialize, Serialize};

/// Every tunable number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Tuning {
    /// Calendar and weather.
    pub calendar: CalendarTuning,
    /// Demand.
    pub demand: DemandTuning,
    /// House.
    pub house: HouseTuning,
    /// Household.
    pub household: HouseholdTuning,
    /// Operations.
    pub ops: OpsTuning,
    /// Stays and reviews.
    pub stay: StayTuning,
    /// Rules and tax.
    pub rules: RulesTuning,
    /// Finance.
    pub finance: FinanceTuning,
    /// Events.
    pub events: EventsTuning,
    /// Campaign, Life score and fail states.
    pub progress: ProgressTuning,
}
