//! # sim-core
//!
//! The shared foundation of the SimBnB simulation. Every other simulation crate
//! depends on this one, and this crate depends on nothing game-specific.
//!
//! * [`time`]: the 10-minute tick clock, calendar dates and day phases.
//! * [`rng`]: seeded, serialisable random streams (one per subsystem) and sampling helpers.
//! * [`money`]: integer euro cents and the double-entry-ish [`money::Ledger`].
//! * [`ids`]: typed ids for guests, bookings, rooms and so on.
//! * [`domain`]: one module per feature team with that feature's state, commands,
//!   events and tuning. **Each team owns its own file in `domain/`.**
//! * [`world`]: the [`World`] aggregate that holds all state.
//! * [`command`], [`event`]: the player-command and simulation-event envelopes.
//! * [`narration`]: the facts-only cards the simulation hands to the narrator.
//! * [`subsystem`]: the [`Subsystem`] trait each feature crate implements.
//! * [`hash`]: stable state hashing for determinism tests.
//! * [`math`]: deterministic `ln`/`exp`/`pow`/`cos` (use these, not the `f64` methods).
//!
//! Golden rule: the simulation decides every number; the narrator only writes text.
//! Nothing in this crate may read the wall clock, the OS RNG or iterate a `HashMap`.

pub mod command;
pub mod domain;
pub mod event;
pub mod hash;
pub mod ids;
pub mod math;
pub mod money;
pub mod narration;
pub mod rng;
pub mod subsystem;
pub mod time;
pub mod tuning;
pub mod world;

pub use command::{CommandOutcome, PlayerCommand};
pub use event::{SimEvent, SimEventKind};
pub use money::{Account, Cents, Ledger};
pub use rng::{RngStreams, StreamId};
pub use subsystem::{Ctx, Subsystem, SubsystemId};
pub use time::{Date, Day, DayPhase, Tick, Weekday};
pub use tuning::Tuning;
pub use world::{NewGameConfig, World};

/// Save-format version of [`World`]. Bump when a serialized field changes meaning,
/// and add a migration in `sim-engine`.
pub const SAVE_VERSION: u32 = 1;
