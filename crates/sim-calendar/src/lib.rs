//! # sim-calendar
//!
//! Weather, seasons and the market-event calendar. Owns `World::calendar`
//! (`sim_core::domain::calendar`).
//!
//! Planned modules (ticket CAL-1):
//! * `weather`: seeded daily weather from monthly normals, heatwave detection, forecast.
//! * `market`: the yearly market-event calendar (fixed dates + rolled concert nights).
//! * `demand_multiplier(world, day) -> f64`: the E_event factor used by `sim-demand`.

use sim_core::{Subsystem, SubsystemId};

/// The sim-calendar subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct CalendarSystem;

impl Subsystem for CalendarSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Calendar
    }
    // Ticket CAL-1 implements the hooks. See docs/work-breakdown.md.
}
