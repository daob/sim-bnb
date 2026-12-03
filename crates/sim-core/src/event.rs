//! Simulation events: notifications of what happened, for the UI feed, the narrator,
//! tests and other subsystems. Events never carry authority: state is the truth.

use crate::domain::calendar::CalendarEvent;
use crate::domain::events::EventsEvent;
use crate::domain::guests::DemandEvent;
use crate::domain::house::HouseEvent;
use crate::domain::household::HouseholdEvent;
use crate::domain::ops::OpsEvent;
use crate::domain::progress::ProgressEvent;
use crate::domain::rules::RulesEvent;
use crate::domain::stay::StayEvent;
use crate::time::Tick;
use serde::{Deserialize, Serialize};

/// What happened, grouped by feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SimEventKind {
    /// Calendar and weather.
    Calendar(CalendarEvent),
    /// Demand and bookings.
    Demand(DemandEvent),
    /// House.
    House(HouseEvent),
    /// Household.
    Household(HouseholdEvent),
    /// Operations.
    Ops(OpsEvent),
    /// Stays and reviews.
    Stay(StayEvent),
    /// Rules and money.
    Rules(RulesEvent),
    /// Event deck.
    Events(EventsEvent),
    /// Engine-level notices (day started, game over…), as a key.
    Engine(String),
    /// Campaign, Life score and fail states.
    Progress(ProgressEvent),
}

/// A timestamped event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimEvent {
    /// When.
    pub at: Tick,
    /// What.
    pub kind: SimEventKind,
}
