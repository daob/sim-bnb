//! # sim-ops
//!
//! The task board: creating tasks from bookings, auto-assigning to the host, family and
//! staff, progressing work each tick with skills and energy, mistakes, paid help and stock.
//! Owns `World::ops` (`sim_core::domain::ops`). GDD: "Operations: tasks, time and energy".
//!
//! When the rules run:
//!
//! * **00:00** ([`plan::day_start`]): staff and the teen roll whether they show up, old
//!   breakfast food spoils, guests in the house get a morning Cleanliness sample, and the
//!   day's tasks are created: breakfast (45 min + 15 per guest, 07:30–10:00) and chat,
//!   check-ins at a drawn arrival time in 15–20, turnovers from 11:00 on departure days,
//!   mid-stay refreshes every 3 nights, 20 min of admin, and shopping when the food will
//!   not last (or a €7 delivery).
//! * **Every tick** ([`work::tick`]): new bookings get a 10-minute message task, expired
//!   tasks are missed, overdue ones stress the host, and ready tasks go to free workers in
//!   priority order. Work moves 8% faster per skill level and slower when the host is
//!   tired; the host's minutes go to [`HostState::log_work`]. A finished task is judged
//!   (skill, late, a 2% + 0.3%/energy-point mistake roll, stock-outs) and its quality feeds
//!   the stay: Cleanliness and Host at check-in (1.5×), Breakfast each morning (last one
//!   1.5×), Host for chat and message replies. The check-in task sets the booking
//!   `CheckedIn`; turnover and refresh set the room's cleanliness.
//! * **Day end**: hourly helpers are paid, food ages, old tasks leave the board.
//!
//! [`HostState::log_work`]: sim_core::domain::household::HostState::log_work

pub mod help;
pub mod plan;
pub mod work;
pub mod workers;

#[cfg(test)]
mod tests;

use sim_core::domain::guests::BookingStatus;
use sim_core::{CommandOutcome, Ctx, PlayerCommand, Subsystem, SubsystemId, World};

/// The sim-ops subsystem. Register it in `sim-engine` (already done in the foundation).
#[derive(Debug, Default, Clone, Copy)]
pub struct OpsSystem;

impl Subsystem for OpsSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Ops
    }

    /// Starting linen and the hiring pool.
    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        world.ops.stock.linen_clean = ctx.tuning.ops.start_linen_sets;
        help::draw_pool(world, ctx);
    }

    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        plan::day_start(world, ctx);
    }

    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {
        work::tick(world, ctx);
    }

    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        help::pay_wages(world);
        let stock = &mut world.ops.stock;
        stock.breakfast_age_days = stock.breakfast_age_days.saturating_add(1);
        let today = world.today();
        let keep = ctx.tuning.ops.keep_done_days;
        world
            .ops
            .tasks
            .retain(|_, k| k.is_open() || k.deadline.day().plus(keep) > today);
        let bookings = &world.demand.bookings;
        world.ops.seen.retain(|id| {
            bookings.get(id).is_some_and(|b| {
                matches!(
                    b.status,
                    BookingStatus::Confirmed | BookingStatus::CheckedIn
                )
            })
        });
    }

    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        match cmd {
            PlayerCommand::Ops(c) => help::handle(world, c, ctx),
            _ => CommandOutcome::NotHandled,
        }
    }
}
