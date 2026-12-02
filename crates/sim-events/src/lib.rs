//! # sim-events
//!
//! The data-driven event deck, the storyteller that paces it, decision cards and effect
//! application. Owns `World::events` (`sim_core::domain::events`).
//! GDD: "Events, seasons and variation" (Event cards, The storyteller).
//!
//! * [`deck`]: loading the cards, conditions, storyteller weights and the daily draw.
//! * [`effects`]: applying a card option's effects to the world (cross-feature writes
//!   only as `docs/work-breakdown.md` "Who writes what" allows).
//!
//! Each day at `EventsTuning::draw_hour` the deck draws at most one card. A card with one
//! option is a notification and resolves at once; a card with two or more options waits
//! in `events.pending` until the player answers with `EventsCommand::Choose` or its
//! deadline passes (then option 0 applies).

pub mod deck;
pub mod effects;

use sim_core::domain::events::EventsCommand;
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-events subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct EventsSystem;

impl Subsystem for EventsSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Events
    }

    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        deck::start_day(world, ctx);
    }

    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {
        let cards = deck::deck();
        deck::auto_resolve(world, ctx, cards);
        if ctx.now().tick_of_day() == ctx.tuning.events.draw_hour * TICKS_PER_HOUR {
            deck::daily_draw(world, ctx, cards);
        }
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Events(EventsCommand::Choose { card, option }) => {
                deck::choose(world, ctx, deck::deck(), *card, *option)
            }
            _ => CommandOutcome::NotHandled,
        }
    }
}
