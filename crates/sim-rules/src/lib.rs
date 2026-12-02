//! # sim-rules
//!
//! Permit, registration, compliance items, inspections and fines, neighbour complaints,
//! tourist tax, VAT and the KOR cliff, income tax, and household money flows (partner
//! income, monthly bills, overdraft, bank meetings). Owns `World::rules` and
//! `World::finance`.
//!
//! The hooks here stay thin and delegate to one module per topic:
//! [`money`] (nightly stay flows, payouts, monthly bills, overdraft, loans) and [`tax`]
//! (turnover, KOR, VAT returns, income tax). Regulation (permit, inspections, neighbours)
//! comes in its own modules with ticket RUL-1.

pub mod money;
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

    /// Tonight's stay revenue and costs, side-exit payouts, then the turnover/VAT scan of
    /// the day's ledger lines and the overdraft check.
    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        let today = world.today();
        money::post_nightly(world, ctx, today);
        money::settle_exits(world, ctx);
        tax::scan_ledger(world, ctx);
        money::track_overdraft(world, ctx, today);
    }

    /// Monthly household and business bills, overdraft interest and loan repayments.
    fn on_month_end(&self, world: &mut World, ctx: &mut Ctx) {
        money::post_month_end(world, ctx);
    }

    /// Quarterly VAT and tourist tax return.
    fn on_quarter_end(&self, world: &mut World, ctx: &mut Ctx) {
        tax::file_quarter(world, ctx);
    }

    /// Income tax, the yearly hours reset and the KOR reset.
    fn on_year_end(&self, world: &mut World, ctx: &mut Ctx) {
        tax::settle_year(world, ctx);
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Rules(RulesCommand::TakeLoan(amount)) => {
                money::take_loan(world, ctx, *amount)
            }
            // Permit, compliance and neighbour commands: ticket RUL-1.
            _ => CommandOutcome::NotHandled,
        }
    }
}
