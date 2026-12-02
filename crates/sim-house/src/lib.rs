//! # sim-house
//!
//! Rooms and their roles, the floor-area budget, furnishing, house systems (wear and
//! failure odds), repairs and upgrades. Owns `World::house` (`sim_core::domain::house`).
//!
//! * [`build`]: role changes under the 30% / 50 m² area cap, furnishing, upgrades.
//! * [`systems`]: daily wear, `p_fail = p0·(1+3(1−c/100)²)` rolls on `StreamId::House`,
//!   maintenance, repair and replacement.
//! * [`nightly`]: cleanliness decay, bed wear and house fact-tags for open stays.
//!
//! Room quality q is `Room::quality()` in `sim-core`.

pub mod build;
pub mod nightly;
pub mod systems;

use sim_core::domain::house::HouseCommand;
use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-house subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct HouseSystemRules;

impl Subsystem for HouseSystemRules {
    fn id(&self) -> SubsystemId {
        SubsystemId::House
    }
    /// Builds the starting house from the layout preset in `sim-content`.
    fn on_new_game(&self, world: &mut World, _ctx: &mut Ctx) {
        let layout = world.config.layout.clone();
        world.house = sim_content::presets::house(&layout, &mut world.ids);
    }
    /// System wear and failure rolls.
    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        systems::daily(world, ctx);
    }
    /// Room wear for occupied rooms and fact-tag notes for open stays.
    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        nightly::night(world, ctx);
    }
    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        let PlayerCommand::House(cmd) = cmd else {
            return CommandOutcome::NotHandled;
        };
        match *cmd {
            HouseCommand::SetRole { room, role } => build::set_role(world, ctx, room, role),
            HouseCommand::Furnish { room, item, tier } => {
                build::furnish(world, ctx, room, item, tier)
            }
            HouseCommand::BuyUpgrade { upgrade, room } => {
                build::buy_upgrade(world, ctx, upgrade, room)
            }
            HouseCommand::Maintain(sys) => systems::maintain(world, ctx, sys),
            HouseCommand::Repair { system, replace } => {
                systems::repair(world, ctx, system, replace)
            }
            HouseCommand::SetRiskyBuild(on) => {
                world.house.risky_build = on;
                CommandOutcome::Applied
            }
        }
    }
}

#[cfg(test)]
mod tests;
