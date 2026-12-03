//! # sim-rules
//!
//! Permit, registration, compliance items, inspections and fines, neighbour complaints,
//! tourist tax, VAT and the KOR cliff, income tax, and household money flows (partner
//! income, monthly bills, overdraft, bank meetings). Owns `World::rules` and
//! `World::finance`.
//!
//! The hooks here stay thin and delegate to one module per topic:
//! [`money`] (nightly stay flows, payouts, monthly bills, overdraft, loans), [`tax`]
//! (turnover, KOR, VAT returns, income tax), [`permit`] (permit, registration gate,
//! compliance items, nightly breach checks), [`inspection`] (weekly roll, visits, fines,
//! withdrawal), [`neighbours`] (goodwill and complaints) and [`policy`] (the regional
//! policy track).

pub mod inspection;
pub mod money;
pub mod neighbours;
pub mod permit;
pub mod policy;
pub mod tax;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

use sim_core::domain::rules::RulesCommand;
use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-rules subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct RulesSystem;

impl Subsystem for RulesSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Rules
    }

    /// Tonight's stay revenue and costs, side-exit payouts, tonight's breach checks, the
    /// listing gate, the permit decision, reinstatement after a granted appeal, neighbours, policy cards, a due inspection, then
    /// the turnover/VAT scan of the day's ledger lines and the overdraft check.
    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        let today = world.today();
        money::post_nightly(world, ctx, today);
        money::settle_exits(world, ctx);
        permit::observe_night(world, ctx, today);
        permit::check_listings(world, ctx, today);
        permit::decide(world, ctx, today);
        permit::reinstate_after_appeal(world, ctx, today);
        neighbours::daily(world, ctx, today);
        policy::daily(world, ctx, today);
        inspection::run_due(world, ctx, today);
        tax::scan_ledger(world, ctx);
        money::track_overdraft(world, ctx, today);
    }

    /// The weekly inspection roll.
    fn on_week_end(&self, world: &mut World, ctx: &mut Ctx) {
        inspection::weekly_roll(world, ctx);
    }

    /// Monthly household and business bills, overdraft interest and loan repayments.
    fn on_month_end(&self, world: &mut World, ctx: &mut Ctx) {
        money::post_month_end(world, ctx);
    }

    /// Quarterly VAT and tourist tax return.
    fn on_quarter_end(&self, world: &mut World, ctx: &mut Ctx) {
        tax::file_quarter(world, ctx);
    }

    /// Income tax, the yearly hours reset, the KOR reset and the policy track.
    fn on_year_end(&self, world: &mut World, ctx: &mut Ctx) {
        tax::settle_year(world, ctx);
        let today = world.today();
        policy::year_end(world, ctx, today);
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        let PlayerCommand::Rules(cmd) = cmd else {
            return CommandOutcome::NotHandled;
        };
        match cmd {
            RulesCommand::ApplyForPermit => permit::apply(world, ctx),
            RulesCommand::Complete(item) => permit::complete(world, ctx, *item),
            RulesCommand::TalkToNeighbour(id) => neighbours::talk(world, ctx, *id),
            RulesCommand::TakeLoan(amount) => money::take_loan(world, ctx, *amount),
        }
    }
}
