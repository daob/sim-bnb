//! # sim-demand
//!
//! Booking requests, guest generation, acceptance against willingness to pay, channels,
//! cancellations, no-shows and pre-arrival messages. Owns `World::demand`
//! (`sim_core::domain::guests`).
//!
//! Modules: [`rate`] (Λ(d)), [`guests`] (archetype mix, traits, wishlist), [`wtp`]
//! (willingness to pay and quotes), [`requests`] (generation, inbox, accept/decline/counter,
//! price/calendar/channel commands). DEM-2 adds `lifecycle` (cancel, no-show, arrival and
//! departure events) and `messages` (pre-arrival messaging and ticket warnings).

pub mod guests;
pub mod rate;
pub mod requests;
pub mod wtp;

use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-demand subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct DemandSystem;

impl Subsystem for DemandSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Demand
    }

    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        requests::generate_daily(world, ctx);
    }

    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {
        requests::expire_requests(world, ctx);
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Demand(c) => requests::handle(world, c, ctx),
            _ => CommandOutcome::NotHandled,
        }
    }
}
