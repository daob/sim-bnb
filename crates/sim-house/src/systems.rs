//! House systems: daily wear, failure rolls, maintenance, repair and replacement
//! (GDD "House systems": `p_fail = p0 · (1 + 3(1 − c/100)²)`).

use sim_core::domain::guests::BookingStatus;
use sim_core::domain::house::{HouseEvent, HouseSystem, RoomRole};
use sim_core::domain::stay::FactTag;
use sim_core::ids::RoomId;
use sim_core::math::clamp_finite;
use sim_core::rng::{range_inclusive, unit};
use sim_core::{Account, Cents, CommandOutcome, Ctx, SimEventKind, StreamId, World};

/// Daily wear and failure roll for every system, in `HouseSystem` order.
///
/// One uniform draw per system per day, whatever the state, so a broken system or a
/// changed condition does not shift the draws of the others.
pub fn daily(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    let tuning = ctx.tuning;
    let t = &tuning.house;
    let keys: Vec<HouseSystem> = world.house.systems.keys().copied().collect();
    let draws: Vec<f64> = {
        let rng = world.rng.stream(StreamId::House);
        keys.iter().map(|_| unit(rng)).collect()
    };
    let mut failed = Vec::new();
    for (sys, u) in keys.into_iter().zip(draws) {
        let Some(spec) = t.system(sys) else { continue };
        let Some(state) = world.house.systems.get_mut(&sys) else {
            continue;
        };
        if state.broken_since.is_some() {
            continue;
        }
        let before = state.condition;
        state.condition = clamp_finite(before - spec.wear_per_day, 0.0, 100.0, before);
        if before >= t.worn_threshold && state.condition < t.worn_threshold {
            ctx.emit(SimEventKind::House(HouseEvent::SystemWorn(sys)));
        }
        if u < t.p_fail(sys, state.condition) {
            state.broken_since = Some(today);
            failed.push(sys);
        }
    }
    for sys in failed {
        ctx.emit(SimEventKind::House(HouseEvent::SystemFailed(sys)));
        if sys == HouseSystem::Plumbing {
            leak(world, ctx);
        }
    }
}

/// A plumbing failure closes one guest room (drawn in id order) for 1–3 days and notes a
/// `Leak` incident on the stay of anyone in it.
fn leak(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.house;
    let mut rooms: Vec<RoomId> = world
        .house
        .rooms
        .iter()
        .filter(|r| r.role == RoomRole::Guest)
        .map(|r| r.id)
        .collect();
    rooms.sort();
    if rooms.is_empty() {
        return;
    }
    let rng = world.rng.stream(StreamId::House);
    let pick = range_inclusive(rng, 0, rooms.len() as i64 - 1) as usize;
    let (lo, hi) = t.leak_closed_days;
    let days = range_inclusive(rng, lo as i64, hi as i64).max(0) as u32;
    let room = rooms[pick];
    let until = world.today().plus(days);
    if let Some(r) = world.house.room_mut(room) {
        r.closed_until = Some(r.closed_until.map_or(until, |d| d.max(until)));
    }
    ctx.emit(SimEventKind::House(HouseEvent::RoomClosed { room, until }));
    let in_room: Vec<_> = world
        .demand
        .bookings
        .values()
        .filter(|b| b.room == room && b.status == BookingStatus::CheckedIn)
        .map(|b| b.id)
        .collect();
    for b in in_room {
        world.stay.note(b, FactTag::Leak, t.leak_delta);
    }
}

/// `HouseCommand::Maintain`: restores condition directly for now (OPS-1 makes it a task).
pub fn maintain(world: &mut World, ctx: &mut Ctx, sys: HouseSystem) -> CommandOutcome {
    let tuning = ctx.tuning;
    let t = &tuning.house;
    let Some(spec) = t.system(sys) else {
        return CommandOutcome::Rejected("unknown_system".into());
    };
    if world.house.is_broken(sys) {
        return CommandOutcome::Rejected("system_broken".into());
    }
    let cost = spec.maintain_cost;
    if !world.can_afford(cost, &ctx.tuning.finance) {
        return CommandOutcome::Rejected("insufficient_funds".into());
    }
    let today = world.today();
    let restore = clamp_finite(t.maintain_condition, 0.0, 100.0, 100.0);
    let state = world.house.systems.entry(sys).or_default();
    state.condition = state.condition.max(restore);
    state.last_maintained = Some(today);
    if cost > Cents::ZERO {
        world.post(
            Account::Maintenance,
            Cents(-cost.0),
            format!("maintain {sys:?}"),
        );
    }
    ctx.emit(SimEventKind::House(HouseEvent::SystemMaintained(sys)));
    CommandOutcome::Applied
}

/// `HouseCommand::Repair`: repair (broken only) or replace (any time).
pub fn repair(world: &mut World, ctx: &mut Ctx, sys: HouseSystem, replace: bool) -> CommandOutcome {
    let tuning = ctx.tuning;
    let t = &tuning.house;
    let Some(spec) = t.system(sys) else {
        return CommandOutcome::Rejected("unknown_system".into());
    };
    if !replace && !world.house.is_broken(sys) {
        return CommandOutcome::Rejected("not_broken".into());
    }
    let (cost, restore) = if replace {
        (spec.replace_cost, t.replace_condition)
    } else {
        (spec.repair_cost, t.repair_condition)
    };
    if !world.can_afford(cost, &ctx.tuning.finance) {
        return CommandOutcome::Rejected("insufficient_funds".into());
    }
    let state = world.house.systems.entry(sys).or_default();
    let restored = if replace {
        restore
    } else {
        state.condition.max(restore)
    };
    state.condition = clamp_finite(restored, 0.0, 100.0, state.condition);
    state.broken_since = None;
    let memo = if replace { "replace" } else { "repair" };
    world.post(
        Account::Maintenance,
        Cents(-cost.0),
        format!("{memo} {sys:?}"),
    );
    ctx.emit(SimEventKind::House(HouseEvent::SystemRepaired(sys)));
    CommandOutcome::Applied
}
