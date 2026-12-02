//! # sim-stay
//!
//! Stay records, the stay score at checkout, review decisions, the Bayesian rating and
//! reputation tiers. Owns `World::stay` (`sim_core::domain::stay`).
//!
//! * [`lifecycle`]: opens a record when a booking becomes `CheckedIn`, scores it when it
//!   becomes `CheckedOut` (scanned every tick in booking order).
//! * [`factors`]: nightly Comfort, Quiet, Amenities, Location, Value and morning Cleanliness
//!   samples, and the fair price `P_fair`.
//! * [`score`]: the stay score, review chance and review tags.
//! * [`reviews`]: checkout, publishing, the rating, tiers and review replies.

pub mod factors;
pub mod lifecycle;
pub mod reviews;
pub mod score;

use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-stay subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct StaySystem;

impl Subsystem for StaySystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Stay
    }

    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        world.stay.rating = reviews::prior_mean(&ctx.tuning.stay, world.events.difficulty);
    }

    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        reviews::day_start(world, ctx);
    }

    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {
        lifecycle::scan(world, ctx);
    }

    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        factors::nightly(world, ctx);
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Stay(c) => reviews::handle(world, c, ctx),
            _ => CommandOutcome::NotHandled,
        }
    }
}
