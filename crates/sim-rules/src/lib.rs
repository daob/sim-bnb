//! # sim-rules
//!
//! Permit, registration, compliance items, inspections and fines, neighbour complaints,
//! tourist tax, VAT and the KOR cliff, income tax, and household money flows (partner
//! income, monthly bills, overdraft, bank meetings). Owns `World::rules` and
//! `World::finance`.

use sim_core::{Subsystem, SubsystemId};

/// The sim-rules subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct RulesSystem;

impl Subsystem for RulesSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Rules
    }
    // Ticket RUL-1/RUL-2 implements the hooks. See docs/work-breakdown.md.
}
