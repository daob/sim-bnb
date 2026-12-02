//! # sim-stay
//!
//! Stay records, the stay score at checkout, review decisions, the Bayesian rating and
//! reputation tiers. Owns `World::stay` (`sim_core::domain::stay`).

use sim_core::{Subsystem, SubsystemId};

/// The sim-stay subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct StaySystem;

impl Subsystem for StaySystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Stay
    }
    // Ticket STY-1 implements the hooks. See docs/work-breakdown.md.
}
