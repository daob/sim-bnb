//! Every tick: expire and flag tasks, hand ready tasks to free workers by priority, move
//! the work forward, and apply what a finished task does.
//! GDD: "Operations" (task board, Skills, Energy and stress, Stock), "Stay score".

use crate::plan::{Window, add_task, breakfast_bookings, buy_food, plus_min};
use crate::workers::{
    Role, available, candidates, mistake_chance, role_of, skill_level, skill_quality, work_kind,
    work_rate,
};
use sim_core::domain::guests::BookingStatus;
use sim_core::domain::household::{MemberRole, MemberTrait, Need};
use sim_core::domain::ops::{OpsEvent, PendingSample, TaskKind, TaskStatus, Worker};
use sim_core::domain::stay::StayFactor;
use sim_core::ids::{BookingId, TaskId};
use sim_core::math::clamp_finite;
use sim_core::rng::chance;
use sim_core::time::TICKS_PER_DAY;
use sim_core::{Account, Cents, Ctx, SimEventKind, StreamId, Tick, World};
use std::collections::BTreeSet;

/// Board order: guests at the door first, then breakfast, then the rest.
pub fn priority(kind: TaskKind) -> u8 {
    use TaskKind::*;
    match kind {
        CheckIn => 0,
        Breakfast => 1,
        BreakfastChat => 2,
        Turnover => 3,
        MidStayRefresh => 4,
        Shopping => 5,
        Laundry => 6,
        Messages => 7,
        _ => 8,
    }
}

/// One tick of the board.
pub fn tick(world: &mut World, ctx: &mut Ctx) {
    if ctx.now().tick_of_day() == 0 {
        crate::plan::day_start(world, ctx);
    }
    flush_outbox(world);
    if ctx.now().tick_of_day() % sim_core::time::TICKS_PER_HOUR == 0 {
        crate::plan::new_messages(world, ctx);
    }
    expire(world, ctx);
    for (id, worker) in assign(world, ctx) {
        progress(world, ctx, id, worker);
    }
}

/// Hand samples to stay records that have opened since; drop those for stays that ended.
pub fn flush_outbox(world: &mut World) {
    let pending = std::mem::take(&mut world.ops.outbox);
    for s in pending {
        if world.stay.open.contains_key(&s.booking) {
            world.stay.sample(s.booking, s.factor, s.value, s.weight);
        } else if world.demand.bookings.get(&s.booking).is_some_and(|b| {
            matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            )
        }) {
            world.ops.outbox.push(s);
        }
    }
}

fn queue_sample(world: &mut World, booking: BookingId, factor: StayFactor, value: f64, w: f64) {
    world.ops.outbox.push(PendingSample {
        booking,
        factor,
        value: clamp_finite(value, 0.0, 10.0, 0.0),
        weight: w,
    });
}

/// Drop tasks for cancelled bookings, miss expired ones, flag overdue ones (host stress).
fn expire(world: &mut World, ctx: &mut Ctx) {
    let now = ctx.now();
    let tuning = ctx.tuning;
    let mut gone = Vec::new();
    let mut missed = Vec::new();
    let mut overdue = Vec::new();
    for task in world.ops.tasks.values().filter(|t| t.is_open()) {
        let status = task
            .booking
            .and_then(|b| world.demand.bookings.get(&b))
            .map(|b| b.status);
        let cancelled = matches!(
            status,
            Some(
                BookingStatus::Cancelled { .. }
                    | BookingStatus::NoShow
                    | BookingStatus::HostCancelled
            )
        );
        if cancelled {
            gone.push(task.id);
        } else if now >= task.expires
            || (task.kind == TaskKind::CheckIn && status != Some(BookingStatus::Confirmed))
        {
            missed.push(task.id);
        } else if now >= task.deadline && !task.overdue {
            overdue.push(task.id);
        }
    }
    for id in gone {
        world.ops.tasks.remove(&id);
    }
    for id in missed {
        let Some(task) = world.ops.tasks.get_mut(&id) else {
            continue;
        };
        task.status = TaskStatus::Missed;
        if task.kind == TaskKind::Breakfast {
            let day = task.earliest.day();
            for b in breakfast_bookings(world, day) {
                let q = tuning.ops.missed_breakfast_quality;
                world.stay.sample(b, StayFactor::Breakfast, q, 1.0);
            }
        }
    }
    for id in overdue {
        if let Some(task) = world.ops.tasks.get_mut(&id) {
            task.overdue = true;
        }
        if let Some(h) = world.household.host.as_mut() {
            h.add_stress(tuning.household.stress_per_overdue);
        }
        ctx.emit(SimEventKind::Ops(OpsEvent::TaskOverdue(id)));
    }
}

/// Pick a worker for each ready task, highest priority first; one task per worker per tick.
fn assign(world: &World, ctx: &Ctx) -> Vec<(TaskId, Worker)> {
    let now = ctx.now();
    let t = &ctx.tuning.ops;
    let mut ready: Vec<(u8, Tick, TaskId)> = world
        .ops
        .tasks
        .values()
        .filter(|k| k.is_open() && k.earliest <= now && now < k.expires)
        .map(|k| {
            // A rush trip due before breakfast starts goes first: breakfast needs the food.
            let ((h, m), _) = t.breakfast_window;
            let rush =
                k.kind == TaskKind::Shopping && k.deadline <= Tick::at(k.deadline.day(), h, m);
            let p = if rush { 0 } else { priority(k.kind) };
            (p, k.deadline, k.id)
        })
        .collect();
    ready.sort();
    let mut busy = BTreeSet::new();
    let mut jobs = Vec::new();
    for (_, _, id) in ready {
        let task = &world.ops.tasks[&id];
        let options = match (task.pinned, task.assigned) {
            (true, Some(w)) => vec![w],
            _ => candidates(world, task.kind),
        };
        // The player's usual choice is free but busy with another task this tick: wait for
        // them, unless waiting would make the task late.
        let remaining = (f64::from(task.work_min) - task.done_min).max(0.0).ceil() as u32;
        let usual_waits = !task.pinned
            && world.ops.usual.get(&task.kind).is_some_and(|u| {
                options.first() == Some(u)
                    && busy.contains(u)
                    && available(world, t, *u, now, false)
            })
            && plus_min(now, remaining) < task.deadline;
        if usual_waits {
            continue;
        }
        if let Some(w) = options
            .into_iter()
            .find(|&w| !busy.contains(&w) && available(world, t, w, now, task.pinned))
        {
            busy.insert(w);
            jobs.push((id, w));
        }
    }
    jobs
}

fn host_energy(world: &World, worker: Worker) -> Option<f64> {
    match (role_of(world, worker), world.household.host.as_ref()) {
        (Some(Role::Host), Some(h)) => Some(h.energy),
        _ => None,
    }
}

/// One tick of work by `worker` on task `id`: progress, time and energy, wages.
fn progress(world: &mut World, ctx: &mut Ctx, id: TaskId, worker: Worker) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let Some(kind) = world.ops.tasks.get(&id).map(|k| k.kind) else {
        return;
    };
    let level = skill_level(world, t, worker, kind);
    let energy = host_energy(world, worker);
    let rate = work_rate(level, tuning.household.skill_time_cut, energy, t);
    let Some(task) = world.ops.tasks.get_mut(&id) else {
        return;
    };
    task.status = TaskStatus::InProgress;
    task.assigned = Some(worker);
    let remaining = (task.work_min as f64 - task.done_min).max(0.0);
    let share = if rate > 0.0 {
        (remaining / rate).min(1.0)
    } else {
        1.0
    };
    task.done_min = (task.done_min + rate * share).min(task.work_min as f64);
    let finished = task.done_min >= task.work_min as f64 - 1e-9;
    let minutes = (sim_core::time::MINUTES_PER_TICK as f64 * share).ceil() as u32;
    match role_of(world, worker) {
        Some(Role::Host) => {
            if let Some(h) = world.household.host.as_mut() {
                h.log_work(minutes, work_kind(kind), &tuning.household);
            }
        }
        Some(Role::Partner) => {
            let enjoys = kind == TaskKind::Breakfast
                && matches!(worker, Worker::Member(m) if world
                    .household
                    .member(m)
                    .is_some_and(|m| m.traits.contains(&MemberTrait::Cook)));
            if !enjoys {
                let loss = t.partner_attention_per_hour * minutes as f64 / 60.0;
                world
                    .household
                    .adjust_need(Some(MemberRole::Partner), Need::Attention, -loss);
            }
        }
        Some(Role::Cleaner | Role::Innsitter) => {
            if let Worker::Staff(s) = worker {
                *world.ops.staff_minutes.entry(s).or_insert(0) += minutes;
            }
        }
        Some(Role::Teen) | None => {}
    }
    if finished {
        complete(world, ctx, id, worker, level, energy);
    }
}

/// Judge a finished task and apply its effects.
fn complete(
    world: &mut World,
    ctx: &mut Ctx,
    id: TaskId,
    worker: Worker,
    level: u8,
    energy: Option<f64>,
) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let now = ctx.now();
    let Some(task) = world.ops.tasks.get(&id).cloned() else {
        return;
    };
    let mut q = skill_quality(level, t) - task.penalty + before_effects(world, ctx, &task);
    let late = now.next() > task.deadline;
    if late {
        q -= t.late_penalty;
    }
    let p_mistake = mistake_chance(energy.unwrap_or(100.0), t);
    if chance(world.rng.stream(StreamId::Ops), p_mistake) {
        q -= t.mistake_penalty;
        ctx.emit(SimEventKind::Ops(OpsEvent::Mistake {
            task: id,
            worker,
            energy,
        }));
    }
    let q = clamp_finite(q, 0.0, 10.0, 0.0);
    if let Some(k) = world.ops.tasks.get_mut(&id) {
        k.status = TaskStatus::Done { quality: q, late };
    }
    ctx.emit(SimEventKind::Ops(OpsEvent::TaskDone {
        task: id,
        quality: q,
    }));
    let today = world.today();
    match task.kind {
        TaskKind::Breakfast | TaskKind::BreakfastChat => {
            let factor = if task.kind == TaskKind::Breakfast {
                StayFactor::Breakfast
            } else {
                StayFactor::Host
            };
            for b in breakfast_bookings(world, task.earliest.day()) {
                let last = world
                    .demand
                    .bookings
                    .get(&b)
                    .is_some_and(|b| b.departure() == today);
                let w = if last && factor == StayFactor::Breakfast {
                    tuning.stay.peak_end_weight
                } else {
                    1.0
                };
                world.stay.sample(b, factor, q, w);
            }
        }
        TaskKind::CheckIn => check_in(world, ctx, &task, q),
        TaskKind::Turnover => turnover(world, ctx, &task, worker, q, now),
        TaskKind::Laundry => {
            let s = &mut world.ops.stock;
            if s.linen_dirty > 0 {
                s.linen_dirty -= 1;
                s.linen_clean += 1;
            }
        }
        TaskKind::MidStayRefresh => {
            if let Some(r) = task.room.and_then(|r| world.house.room_mut(r)) {
                r.cleanliness = clamp_finite(r.cleanliness.max(q), 0.0, 10.0, 0.0);
                r.nights_since_turnover = 0;
            }
            if let Some(b) = task.booking {
                world.stay.sample(b, StayFactor::Cleanliness, q, 1.0);
            }
        }
        TaskKind::Shopping => buy_food(world, ctx, false),
        TaskKind::Messages => {
            if let Some(b) = task.booking {
                queue_sample(world, b, StayFactor::Host, q, 1.0);
            }
        }
        _ => {}
    }
}

/// Stock checks that change quality before it is judged: breakfast food and menu tier,
/// clean linen for a turnover.
fn before_effects(world: &mut World, ctx: &mut Ctx, task: &sim_core::domain::ops::Task) -> f64 {
    let t = &ctx.tuning.ops;
    match task.kind {
        TaskKind::Breakfast => {
            let guests: u32 = breakfast_bookings(world, task.earliest.day())
                .iter()
                .filter_map(|b| world.demand.bookings.get(b))
                .map(|b| b.party as u32)
                .sum();
            let tier = world.ops.breakfast_tier.level() as usize;
            let mut delta = t.breakfast_tier_bonus[tier.min(2)];
            let s = &mut world.ops.stock;
            if s.breakfast_portions < guests {
                s.breakfast_portions = 0;
                delta -= t.stockout_penalty;
                ctx.emit(SimEventKind::Ops(OpsEvent::StockOut("breakfast".into())));
            } else {
                s.breakfast_portions -= guests;
            }
            delta
        }
        TaskKind::Turnover if world.ops.stock.linen_clean == 0 => {
            ctx.emit(SimEventKind::Ops(OpsEvent::StockOut("linen".into())));
            -t.stockout_penalty
        }
        _ => 0.0,
    }
}

/// The guest is in: booking `CheckedIn`, check-in samples (Cleanliness and Host at 1.5×),
/// toiletries paid.
fn check_in(world: &mut World, ctx: &mut Ctx, task: &sim_core::domain::ops::Task, q: f64) {
    let t = &ctx.tuning.ops;
    let peak_end = ctx.tuning.stay.peak_end_weight;
    let Some(bid) = task.booking else {
        return;
    };
    let Some(b) = world.demand.bookings.get_mut(&bid) else {
        return;
    };
    if b.status != BookingStatus::Confirmed {
        return;
    }
    b.status = BookingStatus::CheckedIn;
    let (room, guest_nights) = (b.room, b.party as i64 * b.nights as i64);
    ctx.emit(SimEventKind::Ops(OpsEvent::CheckedIn(bid)));
    let clean = world.house.room(room).map_or(0.0, |r| r.cleanliness);
    queue_sample(world, bid, StayFactor::Cleanliness, clean, peak_end);
    queue_sample(world, bid, StayFactor::Host, q, peak_end);
    let tier = world.ops.toiletries_tier.level() as usize;
    let cost = Cents(t.toiletries_cost[tier.min(2)]) * guest_nights;
    if cost > Cents::ZERO {
        world.post(Account::Toiletries, -cost, "toiletries");
    }
}

/// The room is ready again: cleanliness from the work, fresh linen, laundry, the teen's pay.
fn turnover(
    world: &mut World,
    ctx: &mut Ctx,
    task: &sim_core::domain::ops::Task,
    worker: Worker,
    q: f64,
    now: Tick,
) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    if let Some(r) = task.room.and_then(|r| world.house.room_mut(r)) {
        r.cleanliness = q;
        r.nights_since_turnover = 0;
    }
    let s = &mut world.ops.stock;
    if s.linen_clean > 0 {
        s.linen_clean -= 1;
        s.linen_dirty += 1;
    }
    let service_ok = world.ops.laundry_service
        && chance(
            world.rng.stream(StreamId::Ops),
            t.laundry_service_reliability,
        );
    if service_ok {
        world.post(
            Account::Laundry,
            -Cents(t.laundry_service_cost),
            "laundry_service",
        );
        let s = &mut world.ops.stock;
        if s.linen_dirty > 0 {
            s.linen_dirty -= 1;
            s.linen_clean += 1;
        }
    } else {
        world.post(Account::Laundry, -Cents(t.laundry_diy_cost), "laundry");
        let deadline = Tick(now.0 + (t.laundry_days * TICKS_PER_DAY) as u64);
        let window = Window {
            earliest: now.next(),
            deadline,
            expires: Tick(u64::MAX),
        };
        let work = t.laundry_min * t.laundry_loads_per_turnover;
        add_task(
            world,
            ctx,
            TaskKind::Laundry,
            task.booking,
            task.room,
            window,
            work,
        );
    }
    if role_of(world, worker) == Some(Role::Teen)
        && let Some(pay) = world.household.teen_deal_cents
    {
        world.post(Account::Staff, -Cents(pay), "teen_turnover");
    }
}
