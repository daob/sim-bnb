//! Campaign chapters, the Life score and fail-state warnings (ticket PRG-1).
//! Owns `World::progress` (`sim_core::domain::progress`).

use sim_core::{Subsystem, SubsystemId};

/// The progression subsystem. Runs last, after every other subsystem has updated.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProgressSystem;

impl Subsystem for ProgressSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Progress
    }
    // Ticket PRG-1: on_day_end updates the Life score; on_week_end checks fail-state
    // warnings (two weeks' notice) and chapter goals.
}
