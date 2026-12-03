//! Paid help and player commands: the hiring pool, hire and fire, wages, pinning tasks,
//! menu and service choices. GDD: "Operations" (Help).

use crate::workers::{can_do, role_of};
use sim_core::domain::guests::Lang;
use sim_core::domain::ops::{HelpKind, OpsCommand, Staff, TaskKind, TaskStatus, Worker};
use sim_core::rng::{range_inclusive, uniform};
use sim_core::{Account, Cents, CommandOutcome, Ctx, StreamId, World};

/// Draw the candidates the player can hire: `pool_per_kind` cleaners (skill 1–5,
/// reliability 0.90–0.98) and innsitters.
pub fn draw_pool(world: &mut World, ctx: &Ctx) {
    let t = &ctx.tuning.ops;
    let names = sim_content::names::first_names(Lang::Nl);
    let mut pool = Vec::new();
    for kind in [HelpKind::Cleaner, HelpKind::Innsitter] {
        for _ in 0..t.pool_per_kind {
            let id = world.ids.staff();
            let rng = world.rng.stream(StreamId::Ops);
            let name_i = range_inclusive(rng, 0, names.len() as i64 - 1) as usize;
            let (skill, reliability, rate) = match kind {
                HelpKind::Cleaner => (
                    range_inclusive(rng, t.cleaner_skill.0 as i64, t.cleaner_skill.1 as i64) as u8,
                    uniform(rng, t.cleaner_reliability.0, t.cleaner_reliability.1),
                    t.cleaner_rate,
                ),
                HelpKind::Innsitter => (t.innsitter.0, t.innsitter.1, t.innsitter_rate),
            };
            pool.push(Staff {
                id,
                name: names.get(name_i).copied().unwrap_or("Sam").to_string(),
                kind,
                skill: skill.clamp(1, 5),
                reliability: sim_core::math::clamp_finite(reliability, 0.0, 1.0, 0.9),
                rate_cents: rate,
            });
        }
    }
    world.ops.pool = pool;
}

/// Day end: pay hourly helpers for the minutes they worked today.
pub fn pay_wages(world: &mut World) {
    let minutes = std::mem::take(&mut world.ops.staff_minutes);
    for (id, min) in minutes {
        let Some(rate) = world
            .ops
            .staff
            .iter()
            .find(|s| s.id == id && s.kind == HelpKind::Cleaner)
            .map(|s| s.rate_cents)
        else {
            continue;
        };
        let pay = Cents(rate * min as i64 / 60);
        if pay > Cents::ZERO {
            world.post(Account::Staff, -pay, "cleaner");
        }
    }
}

fn rejected(key: &str) -> CommandOutcome {
    CommandOutcome::Rejected(key.into())
}

/// Apply an ops command.
pub fn handle(world: &mut World, cmd: &OpsCommand, ctx: &mut Ctx) -> CommandOutcome {
    let t = &ctx.tuning.ops;
    let ops = &mut world.ops;
    match cmd {
        OpsCommand::Assign { task, worker } => {
            let Some(kind) = world
                .ops
                .tasks
                .get(task)
                .filter(|k| k.is_open())
                .map(|k| k.kind)
            else {
                return rejected("unknown_task");
            };
            let ok = match worker {
                Worker::Service => false,
                w => role_of(world, *w).is_some_and(|r| can_do(r, kind)),
            };
            if !ok {
                return rejected("worker_cannot_do_task");
            }
            if let Some(k) = world.ops.tasks.get_mut(task) {
                k.assigned = Some(*worker);
                k.pinned = true;
            }
        }
        OpsCommand::Unassign(task) => {
            let Some(k) = world.ops.tasks.get_mut(task).filter(|k| k.is_open()) else {
                return rejected("unknown_task");
            };
            k.pinned = false;
            if k.status == TaskStatus::Pending {
                k.assigned = None;
            }
        }
        OpsCommand::SetUsual { kind, worker } => match worker {
            None => {
                world.ops.usual.remove(kind);
            }
            Some(w) => {
                // Maintenance carries data, so it cannot be a JSON map key in a save; it is
                // host-only anyway.
                if matches!(kind, TaskKind::Maintenance(_)) {
                    return rejected("host_only_task");
                }
                if !role_of(world, *w).is_some_and(|r| can_do(r, *kind)) {
                    return rejected("worker_cannot_do_task");
                }
                world.ops.usual.insert(*kind, *w);
            }
        },
        OpsCommand::SetBreakfastTier(tier) => ops.breakfast_tier = *tier,
        OpsCommand::SetToiletriesTier(tier) => ops.toiletries_tier = *tier,
        OpsCommand::SetChatMinutes(m) => {
            if *m > t.chat_max_min {
                return rejected("chat_too_long");
            }
            ops.chat_minutes = *m;
        }
        OpsCommand::Hire(kind) => {
            let Some(i) = ops.pool.iter().position(|s| s.kind == *kind) else {
                return rejected("no_candidates");
            };
            let s = ops.pool.remove(i);
            ops.staff.push(s);
        }
        OpsCommand::Fire(id) => {
            let before = ops.staff.len();
            ops.staff.retain(|s| s.id != *id);
            if ops.staff.len() == before {
                return rejected("unknown_staff");
            }
            for k in ops.tasks.values_mut() {
                if k.assigned == Some(Worker::Staff(*id)) {
                    k.assigned = None;
                    k.pinned = false;
                }
            }
            ops.usual.retain(|_, w| *w != Worker::Staff(*id));
        }
        OpsCommand::SetLaundryService(on) => ops.laundry_service = *on,
        OpsCommand::SetGroceryDelivery(on) => ops.grocery_delivery = *on,
    }
    CommandOutcome::Applied
}
