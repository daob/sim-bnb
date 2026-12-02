//! Building: room roles under the floor-area cap, furnishing and upgrades
//! (GDD "Setting: the Diemen house", "House, rooms and upgrades").

use sim_core::domain::guests::BookingStatus;
use sim_core::domain::house::{FurnishItem, HouseEvent, HouseSystem, RoomRole, Tier, Upgrade};
use sim_core::ids::RoomId;
use sim_core::{Account, Cents, CommandOutcome, Ctx, SimEventKind, World};

fn reject(key: &str) -> CommandOutcome {
    CommandOutcome::Rejected(key.into())
}

/// True if paying `cost` keeps cash at or above the overdraft limit (GDD "Cash and failure").
pub fn can_afford(world: &World, ctx: &Ctx, cost: Cents) -> bool {
    world.cash() - cost >= ctx.tuning.finance.overdraft_limit
}

/// B&B area if `room` had counted area `new_counted` instead of its current one.
fn area_with(world: &World, ctx: &Ctx, room: RoomId, new_counted: f64) -> (f64, f64) {
    let t = &ctx.tuning.house;
    let old = world.house.area_used(t);
    let current = world.house.room(room).map_or(0.0, |r| r.counted_area(t));
    (old, old - current + new_counted)
}

/// Checks the area cap for a change that takes the B&B area from `old` to `new`.
/// Returns `Some(rejection)` when the change is refused. Emits `AreaCapExceeded` whenever
/// the change goes over the cap, even if risky build lets it through.
fn check_cap(world: &World, ctx: &mut Ctx, old: f64, new: f64) -> Option<CommandOutcome> {
    let cap = world.house.area_cap(&ctx.tuning.house);
    if new > cap + 1e-9 && new > old + 1e-9 {
        ctx.emit(SimEventKind::House(HouseEvent::AreaCapExceeded));
        if !world.house.risky_build {
            return Some(reject("area_cap_exceeded"));
        }
    }
    None
}

/// True if a room has a confirmed or in-house booking for today or later.
fn has_live_bookings(world: &World, room: RoomId) -> bool {
    let today = world.today();
    world.demand.bookings.values().any(|b| {
        b.room == room
            && matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            )
            && b.departure() > today
    })
}

/// `HouseCommand::SetRole`.
pub fn set_role(world: &mut World, ctx: &mut Ctx, room: RoomId, role: RoomRole) -> CommandOutcome {
    let Some(r) = world.house.room(room) else {
        return reject("unknown_room");
    };
    if r.role == role {
        return CommandOutcome::Applied;
    }
    if r.role == RoomRole::Guest && has_live_bookings(world, room) {
        return reject("room_has_bookings");
    }
    let new_counted = r.counted_area_as(role, &ctx.tuning.house);
    let (old, new) = area_with(world, ctx, room, new_counted);
    if let Some(no) = check_cap(world, ctx, old, new) {
        return no;
    }
    if let Some(r) = world.house.room_mut(room) {
        r.role = role;
    }
    ctx.emit(SimEventKind::House(HouseEvent::RoleChanged { room, role }));
    CommandOutcome::Applied
}

/// `HouseCommand::Furnish`. Beds reset bed condition to 100; linen is cost only.
pub fn furnish(
    world: &mut World,
    ctx: &mut Ctx,
    room: RoomId,
    item: FurnishItem,
    tier: Tier,
) -> CommandOutcome {
    let Some(cost) = ctx.tuning.house.furnish_cost(item, tier) else {
        return reject("unknown_item");
    };
    let house_wide = item == FurnishItem::BreakfastSetup;
    if !house_wide && world.house.room(room).is_none() {
        return reject("unknown_room");
    }
    if !can_afford(world, ctx, cost) {
        return reject("insufficient_funds");
    }
    if house_wide {
        world.house.breakfast_setup = Some(tier);
    } else if let Some(r) = world.house.room_mut(room) {
        match item {
            FurnishItem::Bed => {
                r.bed_tier = Some(tier);
                r.bed_condition = 100.0;
            }
            FurnishItem::Decor => r.decor_tier = Some(tier),
            FurnishItem::Linen | FurnishItem::BreakfastSetup => {}
        }
    }
    world.post(
        Account::Upgrades,
        Cents(-cost.0),
        format!("furnish {item:?} {tier:?}"),
    );
    ctx.emit(SimEventKind::House(HouseEvent::Furnished {
        room: (!house_wide).then_some(room),
        item,
        tier,
    }));
    CommandOutcome::Applied
}

/// `HouseCommand::BuyUpgrade`.
pub fn buy_upgrade(
    world: &mut World,
    ctx: &mut Ctx,
    upgrade: Upgrade,
    room: Option<RoomId>,
) -> CommandOutcome {
    let Some(cost) = ctx.tuning.house.upgrade_cost(upgrade) else {
        return reject("unknown_upgrade");
    };
    if upgrade.is_per_room() {
        let Some(id) = room else {
            return reject("room_required");
        };
        let Some(r) = world.house.room(id) else {
            return reject("unknown_room");
        };
        let owned = match upgrade {
            Upgrade::EnSuite => r.en_suite,
            Upgrade::Soundproofing => r.soundproofed,
            Upgrade::AirConditioning => r.ac,
            _ => r.desk,
        };
        if owned {
            return reject("already_owned");
        }
        if upgrade == Upgrade::EnSuite {
            let t = &ctx.tuning.house;
            let new_counted = (r.area_m2 + t.en_suite_area_m2) * r.role.area_weight(t);
            let (old, new) = area_with(world, ctx, id, new_counted);
            if let Some(no) = check_cap(world, ctx, old, new) {
                return no;
            }
        }
        if !can_afford(world, ctx, cost) {
            return reject("insufficient_funds");
        }
        if let Some(r) = world.house.room_mut(id) {
            match upgrade {
                Upgrade::EnSuite => r.en_suite = true,
                Upgrade::Soundproofing => r.soundproofed = true,
                Upgrade::AirConditioning => r.ac = true,
                _ => r.desk = true,
            }
        }
    } else {
        if upgrade == Upgrade::GuestBike {
            if !world.house.has_upgrade(Upgrade::BikeShed) {
                return reject("needs_bike_shed");
            }
        } else if world.house.has_upgrade(upgrade) {
            return reject("already_owned");
        }
        if !can_afford(world, ctx, cost) {
            return reject("insufficient_funds");
        }
        match upgrade {
            Upgrade::GuestBike => world.house.bikes = world.house.bikes.saturating_add(1),
            Upgrade::FireSafetyKit => {
                // The kit includes new detectors.
                let fresh = ctx.tuning.house.replace_condition;
                if let Some(s) = world.house.systems.get_mut(&HouseSystem::SmokeDetectors) {
                    s.condition = fresh.clamp(0.0, 100.0);
                    s.broken_since = None;
                }
            }
            _ => {}
        }
    }
    world.house.upgrades.insert(upgrade);
    world.post(
        Account::Upgrades,
        Cents(-cost.0),
        format!("upgrade {upgrade:?}"),
    );
    ctx.emit(SimEventKind::House(HouseEvent::UpgradeBought(upgrade)));
    CommandOutcome::Applied
}
