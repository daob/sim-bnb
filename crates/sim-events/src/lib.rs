//! # sim-events
//!
//! The data-driven event deck, the storyteller that paces it, decision cards and effect
//! application. Owns `World::events` (`sim_core::domain::events`).

use sim_core::{Subsystem, SubsystemId};

/// The sim-events subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct EventsSystem;

impl Subsystem for EventsSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Events
    }
    // Ticket EVT-1 implements the hooks. See docs/work-breakdown.md.
}
