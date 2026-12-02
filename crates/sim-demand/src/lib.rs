//! # sim-demand
//!
//! Booking requests, guest generation, acceptance against willingness to pay, channels,
//! cancellations, no-shows and pre-arrival messages. Owns `World::demand`
//! (`sim_core::domain::guests`).
//!
//! Planned modules: `rate` (Λ(d)), `guests` (archetype draw, traits, wishlist), `wtp`,
//! `requests` (inbox, accept/decline/counter), `lifecycle` (cancel, no-show, arrival and
//! departure events), `messages` (pre-arrival messaging and ticket warnings).

use sim_core::{Subsystem, SubsystemId};

/// The sim-demand subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct DemandSystem;

impl Subsystem for DemandSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Demand
    }
    // Ticket DEM-1/DEM-2 implements the hooks. See docs/work-breakdown.md.
}
