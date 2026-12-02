//! # sim-house
//!
//! Rooms and their roles, the floor-area budget, room quality q, furnishing, house systems
//! (wear and failure odds), repairs and upgrades. Owns `World::house`
//! (`sim_core::domain::house`).
//!
//! Planned modules: `area` (30% / 50 m² cap), `quality` (q formula), `systems`
//! (p_fail = p0·(1+3(1−c/100)²)), `build` (role changes, furnishing, upgrades).

use sim_core::{Ctx, Subsystem, SubsystemId, World};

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
    // Ticket HOU-1 implements the other hooks. See docs/work-breakdown.md.
}
