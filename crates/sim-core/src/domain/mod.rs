//! Feature domains. **One file per feature team.** Each file holds that feature's:
//!
//! * `…State`: the saved state that lives in [`World`](crate::World),
//! * `…Command`: player commands the feature handles,
//! * `…Event`: simulation events the feature emits,
//! * `…Tuning`: every tunable number, with GDD defaults in `Default`.
//!
//! Shared types that several features read (guests, bookings, rooms, fact tags) live in
//! the file of the feature that writes them. Other features may read them freely, and may
//! write them only where the "Who writes what" table in `docs/work-breakdown.md` allows.
//!
//! Enums here are **append-only**: add variants at the end, never reorder or rename,
//! because saves and command logs refer to them.

pub mod calendar;
pub mod events;
pub mod finance;
pub mod guests;
pub mod house;
pub mod household;
pub mod ops;
pub mod progress;
pub mod rules;
pub mod stay;
