//! Day planning: turn bookings into tasks, keep breakfast food stocked, roll who shows up.
//! GDD: "Operations" (Task list, Help, Stock).

use crate::workers::{Role, candidates, role_of};
use sim_core::domain::guests::{Booking, BookingStatus};
use sim_core::domain::ops::{OpsEvent, Task, TaskKind, TaskStatus};
use sim_core::domain::stay::StayFactor;
use sim_core::ids::{BookingId, RoomId, TaskId};
use sim_core::rng::{chance, range_inclusive};
use sim_core::time::{MINUTES_PER_TICK, TICKS_PER_DAY};
use sim_core::{Account, Cents, Ctx, Day, SimEventKind, StreamId, Tick, World};

/// `minutes` after `t`, rounded up to whole ticks.
pub fn plus_min(t: Tick, minutes: u32) -> Tick {
    Tick(t.0 + minutes.div_ceil(MINUTES_PER_TICK) as u64)
}

/// When a new task can start, is due, and stops mattering.
#[derive(Debug, Clone, Copy)]
pub struct Window {
    /// Can start at.
    pub earliest: Tick,
    /// Should be done by.
    pub deadline: Tick,
    /// Missed after.
    pub expires: Tick,
}

/// Put a task on the board and announce it.
pub fn add_task(
    world: &mut World,
    ctx: &mut Ctx,
    kind: TaskKind,
    booking: Option<BookingId>,
    room: Option<RoomId>,
    window: Window,
    work_min: u32,
) -> TaskId {
    let id = world.ids.task();
    world.ops.tasks.insert(
        id,
        Task {
            id,
            kind,
            booking,
            room,
            earliest: window.earliest,
            deadline: window.deadline,
            work_min,
            done_min: 0.0,
            assigned: None,
            pinned: false,
            status: TaskStatus::Pending,
            expires: window.expires,
            penalty: 0.0,
            overdue: false,
        },
    );
    ctx.emit(SimEventKind::Ops(OpsEvent::TaskCreated(id)));
    id
}

/// Bookings whose guests slept in the house last night and get breakfast on `day`.
pub fn breakfast_bookings(world: &World, day: Day) -> Vec<BookingId> {
    if day.0 == 0 {
        return Vec::new();
    }
    let night = Day(day.0 - 1);
    world
        .demand
        .bookings
        .values()
        .filter(|b| {
            matches!(
                b.status,
                BookingStatus::CheckedIn | BookingStatus::CheckedOut
            ) && b.covers_night(night)
        })
        .map(|b| b.id)
        .collect()
}

/// Guest-mornings expected on `day` (confirmed or in-house bookings that cover last night),
/// for shopping.
pub fn expected_breakfasts(world: &World, day: Day) -> u32 {
    if day.0 == 0 {
        return 0;
    }
    world.demand.guests_on(Day(day.0 - 1))
}

fn party(world: &World, ids: &[BookingId]) -> u32 {
    ids.iter()
        .filter_map(|id| world.demand.bookings.get(id))
        .map(|b| b.party as u32)
        .sum()
}

fn has_open(world: &World, kind: TaskKind) -> bool {
    world
        .ops
        .tasks
        .values()
        .any(|t| t.kind == kind && t.is_open())
}

/// 00:00: roll attendance, spoil old food, sample morning cleanliness and create today's
/// tasks.
pub fn day_start(world: &mut World, ctx: &mut Ctx) {
    let first_new = world.ids.clone().next_raw();
    attendance(world, ctx);
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    if world.ops.stock.breakfast_age_days > t.breakfast_shelf_days {
        world.ops.stock.breakfast_portions = 0;
    }
    morning_cleanliness(world);
    plan_breakfast(world, ctx);
    plan_check_ins(world, ctx);
    plan_turnovers(world, ctx);
    plan_refreshes(world, ctx);
    plan_admin(world, ctx);
    new_messages(world, ctx);
    plan_shopping(world, ctx);
    report_uncovered(world, ctx, first_new);
}

/// Staff and the teen roll whether they show up today; present innsitters are paid.
fn attendance(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    world.ops.absent.clear();
    let staff = world.ops.staff.clone();
    for s in &staff {
        if chance(world.rng.stream(StreamId::Ops), s.reliability) {
            if s.kind == sim_core::domain::ops::HelpKind::Innsitter {
                world.post(Account::Staff, -Cents(s.rate_cents), "innsitter");
            }
        } else {
            world.ops.absent.insert(s.id);
            ctx.emit(SimEventKind::Ops(OpsEvent::NoShowStaff(s.id)));
        }
    }
    world.ops.teen_absent = world.household.teen_deal_cents.is_some()
        && !chance(world.rng.stream(StreamId::Ops), t.teen_reliability);
}

/// Each morning in the house, the room's cleanliness is a Cleanliness sample.
fn morning_cleanliness(world: &mut World) {
    let today = world.today();
    for id in breakfast_bookings(world, today) {
        let Some(b) = world.demand.bookings.get(&id) else {
            continue;
        };
        if b.status != BookingStatus::CheckedIn {
            continue;
        }
        if let Some(room) = world.house.room(b.room) {
            let c = room.cleanliness;
            world.stay.sample(id, StayFactor::Cleanliness, c, 1.0);
        }
    }
}

fn plan_breakfast(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let ids = breakfast_bookings(world, today);
    if ids.is_empty() {
        return;
    }
    let guests = party(world, &ids);
    let ((h0, m0), (h1, m1)) = t.breakfast_window;
    let window = Window {
        earliest: Tick::at(today, h0, m0),
        deadline: Tick::at(today, h1, m1),
        expires: Tick::at(today, t.breakfast_expire_hour, 0),
    };
    let work = t.breakfast_base_min + t.breakfast_per_guest_min * guests;
    add_task(world, ctx, TaskKind::Breakfast, None, None, window, work);
    if world.ops.chat_minutes > 0 {
        let work = world.ops.chat_minutes * ids.len() as u32;
        add_task(
            world,
            ctx,
            TaskKind::BreakfastChat,
            None,
            None,
            window,
            work,
        );
    }
    if world.ops.stock.breakfast_portions < guests
        && !world.ops.grocery_delivery
        && !has_open(world, TaskKind::Shopping)
    {
        // Rush trip before breakfast.
        let rush = Window {
            earliest: Tick::at(today, t.work_hours.0, 0),
            deadline: Tick::at(today, h0, m0),
            expires: Tick::at(today, h1, m1),
        };
        add_task(
            world,
            ctx,
            TaskKind::Shopping,
            None,
            None,
            rush,
            t.shopping_min,
        );
    }
}

fn plan_check_ins(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let arriving: Vec<(BookingId, RoomId)> = world
        .demand
        .bookings
        .values()
        .filter(|b| b.arrival == today && b.status == BookingStatus::Confirmed)
        .map(|b| (b.id, b.room))
        .collect();
    let (a0, a1) = t.arrival_window;
    let per_hour = (60 / MINUTES_PER_TICK) as i64;
    for (id, room) in arriving {
        let tod = range_inclusive(
            world.rng.stream(StreamId::Ops),
            a0 as i64 * per_hour,
            (a1 as i64 * per_hour - 1).max(a0 as i64 * per_hour),
        )
        .clamp(0, TICKS_PER_DAY as i64 - 1);
        let earliest = Tick(today.start().0 + tod as u64);
        let window = Window {
            earliest,
            deadline: plus_min(earliest, t.check_in_min + t.check_in_grace_min),
            expires: Tick::at(today, t.check_in_expire_hour, 0),
        };
        add_task(
            world,
            ctx,
            TaskKind::CheckIn,
            Some(id),
            Some(room),
            window,
            t.check_in_min,
        );
    }
}

fn next_arrival(world: &World, b: &Booking) -> Option<Day> {
    world
        .demand
        .bookings
        .values()
        .filter(|o| {
            o.id != b.id
                && o.room == b.room
                && o.status == BookingStatus::Confirmed
                && o.arrival >= b.departure()
        })
        .map(|o| o.arrival)
        .min()
}

fn plan_turnovers(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let leaving: Vec<(BookingId, RoomId, Day)> = world
        .demand
        .bookings
        .values()
        .filter(|b| {
            b.departure() == today
                && matches!(
                    b.status,
                    BookingStatus::CheckedIn | BookingStatus::CheckedOut
                )
        })
        .map(|b| {
            (
                b.id,
                b.room,
                next_arrival(world, b).unwrap_or(today.plus(1)),
            )
        })
        .collect();
    for (id, room, next) in leaving {
        let en_suite = world.house.room(room).is_some_and(|r| r.en_suite);
        let work = t.turnover_min + if en_suite { t.turnover_en_suite_min } else { 0 };
        let deadline = Tick::at(next, t.turnover_deadline_hour, 0);
        let window = Window {
            earliest: Tick::at(today, t.checkout_hour, 0),
            deadline,
            expires: Tick(deadline.0 + 2 * TICKS_PER_DAY as u64),
        };
        add_task(
            world,
            ctx,
            TaskKind::Turnover,
            Some(id),
            Some(room),
            window,
            work,
        );
    }
}

fn plan_refreshes(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let every = t.refresh_every_nights.max(1);
    let due: Vec<(BookingId, RoomId)> = world
        .demand
        .bookings
        .values()
        .filter(|b| {
            let d = b.arrival.days_until(today);
            b.status == BookingStatus::CheckedIn
                && b.nights >= every
                && d > 0
                && d % every as i64 == 0
                && today < b.departure()
        })
        .map(|b| (b.id, b.room))
        .collect();
    for (id, room) in due {
        let window = Window {
            earliest: Tick::at(today, t.refresh_window.0, 0),
            deadline: Tick::at(today, t.refresh_window.1, 0),
            expires: Tick::at(today, t.work_hours.1, 0),
        };
        add_task(
            world,
            ctx,
            TaskKind::MidStayRefresh,
            Some(id),
            Some(room),
            window,
            t.refresh_min,
        );
    }
}

/// 20 minutes of messages and admin on every day with bookings on the books.
fn plan_admin(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let active = world.demand.bookings.values().any(|b| {
        matches!(
            b.status,
            BookingStatus::Confirmed | BookingStatus::CheckedIn
        ) && b.departure() >= today
    });
    if !active || t.messages_per_day_min == 0 {
        return;
    }
    let window = Window {
        earliest: Tick::at(today, t.work_hours.0, 0),
        deadline: Tick::at(today, t.work_hours.1, 0),
        expires: Tick::at(today, t.work_hours.1, 0),
    };
    add_task(
        world,
        ctx,
        TaskKind::Messages,
        None,
        None,
        window,
        t.messages_per_day_min,
    );
}

/// 10 minutes of messages for each new booking, due within 12 hours.
pub fn new_messages(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let now = ctx.now();
    let fresh: Vec<BookingId> = world
        .demand
        .bookings
        .values()
        .filter(|b| {
            matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            ) && !world.ops.seen.contains(&b.id)
        })
        .map(|b| b.id)
        .collect();
    for id in fresh {
        world.ops.seen.insert(id);
        let deadline = plus_min(now, t.messages_reply_hours * 60);
        let window = Window {
            earliest: now,
            deadline,
            expires: Tick(deadline.0 + 2 * TICKS_PER_DAY as u64),
        };
        add_task(
            world,
            ctx,
            TaskKind::Messages,
            Some(id),
            None,
            window,
            t.messages_per_booking_min,
        );
    }
}

/// Shop (or order delivery) when the food will not cover tomorrow's breakfast or will be
/// too old by then.
fn plan_shopping(world: &mut World, ctx: &mut Ctx) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let stock = &world.ops.stock;
    let tomorrow = expected_breakfasts(world, today.plus(1));
    let left = stock
        .breakfast_portions
        .saturating_sub(expected_breakfasts(world, today));
    let stale = stock.breakfast_age_days + 1 > t.breakfast_shelf_days;
    let short_today = stock.breakfast_portions < expected_breakfasts(world, today);
    if world.ops.grocery_delivery {
        if (tomorrow > 0 && (left < tomorrow || stale)) || short_today {
            world.post(
                Account::Breakfast,
                -Cents(t.delivery_fee),
                "grocery_delivery",
            );
            buy_food(world, ctx, true);
        }
        return;
    }
    if tomorrow > 0 && (left < tomorrow || stale) && !has_open(world, TaskKind::Shopping) {
        let window = Window {
            earliest: Tick::at(today, t.shopping_window.0, 0),
            deadline: Tick::at(today, t.shopping_window.1, 0),
            expires: Tick::at(today, t.work_hours.1, 0),
        };
        add_task(
            world,
            ctx,
            TaskKind::Shopping,
            None,
            None,
            window,
            t.shopping_min,
        );
    }
}

/// Buy breakfast food for the mornings until it would spoil, and pay for it. `with_today`
/// includes this morning's breakfast if it has not been served yet.
pub fn buy_food(world: &mut World, ctx: &mut Ctx, with_today: bool) {
    let tuning = ctx.tuning;
    let t = &tuning.ops;
    let today = world.today();
    let breakfast_open = with_today
        || world
            .ops
            .tasks
            .values()
            .any(|k| k.kind == TaskKind::Breakfast && k.is_open() && k.earliest.day() == today);
    let from = if breakfast_open { 0 } else { 1 };
    let need: u32 = (from..=t.breakfast_shelf_days)
        .map(|d| expected_breakfasts(world, today.plus(d)))
        .sum();
    let stock = &mut world.ops.stock;
    let kept = if stock.breakfast_age_days + 1 > t.breakfast_shelf_days {
        0
    } else {
        stock.breakfast_portions
    };
    let amount = need.saturating_sub(kept);
    stock.breakfast_portions = kept + amount;
    stock.breakfast_age_days = 0;
    let tier = world.ops.breakfast_tier.level() as usize;
    let cost = Cents(t.breakfast_cost[tier.min(2)]) * amount as i64;
    if amount > 0 {
        world.post(Account::Breakfast, -cost, "breakfast_food");
    }
}

/// While the host is out, tell the player about new tasks only the host can do.
fn report_uncovered(world: &mut World, ctx: &mut Ctx, first_new: u32) {
    if !world.household.host_off_on(world.today()) {
        return;
    }
    let uncovered: Vec<TaskId> = world
        .ops
        .tasks
        .values()
        .filter(|k| k.id.0 >= first_new && k.is_open())
        .filter(|k| {
            candidates(world, k.kind)
                .into_iter()
                .all(|w| role_of(world, w) == Some(Role::Host))
        })
        .map(|k| k.id)
        .collect();
    for id in uncovered {
        ctx.emit(SimEventKind::Ops(OpsEvent::Uncovered(id)));
    }
}
