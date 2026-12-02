//! # sim-ops
//!
//! The task board: creating tasks from bookings, auto-assigning to the host, family and
//! staff, progressing work each tick with skills and energy, mistakes, paid help and stock.
//! Owns `World::ops` (`sim_core::domain::ops`).

use sim_core::{Subsystem, SubsystemId};

/// The sim-ops subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct OpsSystem;

impl Subsystem for OpsSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Ops
    }
    // Ticket OPS-1 implements the hooks. See docs/work-breakdown.md.
}
