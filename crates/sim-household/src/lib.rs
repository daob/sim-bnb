//! # sim-household
//!
//! Family members, their five needs and harmony, the host's energy, stress, skills and
//! burnout, and the opening choice. Owns `World::household`
//! (`sim_core::domain::household`).

use sim_core::domain::household::{HostState, Skill};
use sim_core::{Ctx, Subsystem, SubsystemId, World};

/// The sim-household subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct HouseholdSystem;

impl Subsystem for HouseholdSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Household
    }
    /// Builds the default family and the host's starting stats.
    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        let members = sim_content::presets::default_family(
            &mut world.ids,
            ctx.tuning.household.start_harmony,
        );
        let host = members[0].id;
        world.household.members = members;
        world.household.cat = true;
        world.household.host = Some(HostState {
            member: host,
            energy: 100.0,
            stress: 10.0,
            skills: [
                Skill::Cooking,
                Skill::Cleaning,
                Skill::Hospitality,
                Skill::Admin,
                Skill::Diy,
            ]
            .into_iter()
            .map(|s| (s, (2, 0.0)))
            .collect(),
            hours_week: 0.0,
            hours_year: 0.0,
            high_stress_days: 0,
            burnout_until: None,
            burnouts: Vec::new(),
        });
    }
    // Ticket HHD-1 implements the other hooks. See docs/work-breakdown.md.
}
