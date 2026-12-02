//! Opening and closing stay records (shared contract "Stay records").
//!
//! Every tick, bookings are scanned in id order: a `CheckedIn` booking without a record gets
//! one; a `CheckedOut` booking with a record is scored and its record closed. A booking that
//! leaves the house any other way (cancelled, host-cancelled) loses its record unscored.
//! The scan starts at [`StayState::scan_from`](sim_core::domain::stay::StayState), the lowest
//! booking id that is not yet finished, so it stays cheap over a long game.

use crate::reviews;
use sim_core::domain::guests::BookingStatus;
use sim_core::domain::stay::StayRecord;
use sim_core::ids::BookingId;
use sim_core::{Ctx, World};

/// What to do with one booking this tick.
enum Step {
    Open(BookingId),
    Score(BookingId),
    Drop(BookingId),
}

/// True once a booking can no longer open a stay.
fn finished(status: BookingStatus) -> bool {
    !matches!(status, BookingStatus::Confirmed | BookingStatus::CheckedIn)
}

/// Tick hook: open, score and drop stay records.
pub fn scan(world: &mut World, ctx: &mut Ctx) {
    let mut steps = Vec::new();
    let mut cursor: Option<u32> = None;
    let from = world.stay.scan_from;
    for (id, b) in world.demand.bookings.range(BookingId(from)..) {
        let open = world.stay.open.contains_key(id);
        match b.status {
            BookingStatus::CheckedIn if !open => steps.push(Step::Open(*id)),
            BookingStatus::CheckedOut if open => steps.push(Step::Score(*id)),
            s if finished(s) && open => steps.push(Step::Drop(*id)),
            _ => {}
        }
        if cursor.is_none() && !finished(b.status) {
            cursor = Some(id.0);
        }
    }
    // A record whose booking is gone (or below the cursor, so finished) is closed unscored.
    for id in world.stay.open.keys() {
        if id.0 < from || !world.demand.bookings.contains_key(id) {
            steps.push(Step::Drop(*id));
        }
    }
    world.stay.scan_from = match cursor {
        Some(c) => c,
        None => world
            .demand
            .bookings
            .keys()
            .next_back()
            .map_or(from, |k| k.0.saturating_add(1).max(from)),
    };
    for step in steps {
        match step {
            Step::Open(id) => {
                world.stay.open.insert(id, StayRecord::default());
            }
            Step::Score(id) => {
                if let Some(rec) = world.stay.open.remove(&id) {
                    reviews::checkout(world, ctx, id, rec);
                }
            }
            Step::Drop(id) => {
                world.stay.open.remove(&id);
            }
        }
    }
}
