//! The [`Subsystem`] trait: how a feature crate plugs into the engine.
//!
//! Subsystems are stateless rule sets. All state lives in [`World`]. The engine calls the
//! hooks in a fixed order every tick (see `sim-engine`), so the game is deterministic as
//! long as each hook only uses `world`, `ctx` and the seeded streams in `world.rng`.
//!
//! Hook order per tick: (first tick of a day) `on_day_start` for every subsystem, then
//! `on_tick` for every subsystem; (last tick of a day) `on_day_end`, then `on_week_end`
//! (Sundays), `on_month_end`, `on_quarter_end`, `on_year_end` as they apply.

use crate::command::{CommandOutcome, PlayerCommand};
use crate::event::{SimEvent, SimEventKind};
use crate::time::Tick;
use crate::tuning::Tuning;
use crate::world::World;

/// Subsystem ids, in engine execution order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubsystemId {
    /// Weather and market calendar.
    Calendar,
    /// House state and systems.
    House,
    /// Family and host.
    Household,
    /// Requests and bookings.
    Demand,
    /// Task board.
    Ops,
    /// Stays and reviews.
    Stay,
    /// Regulation, tax, money flows.
    Rules,
    /// Event deck and storyteller.
    Events,
    /// Progression and Life score.
    Progress,
}

/// Per-call context: tuning and the event outbox.
pub struct Ctx<'a> {
    /// Tuning (read-only).
    pub tuning: &'a Tuning,
    now: Tick,
    events: &'a mut Vec<SimEvent>,
}

impl<'a> Ctx<'a> {
    /// Build a context. Used by the engine and by subsystem unit tests.
    pub fn new(tuning: &'a Tuning, now: Tick, events: &'a mut Vec<SimEvent>) -> Self {
        Ctx {
            tuning,
            now,
            events,
        }
    }
    /// Current tick.
    pub fn now(&self) -> Tick {
        self.now
    }
    /// Emit an event.
    pub fn emit(&mut self, kind: SimEventKind) {
        self.events.push(SimEvent { at: self.now, kind });
    }
    /// Events emitted so far in this engine step (earlier subsystems' events are visible
    /// to later ones in the same tick).
    pub fn emitted(&self) -> &[SimEvent] {
        self.events
    }
}

/// A feature's rules. Every hook has an empty default, so implement only what you need.
#[allow(unused_variables)]
pub trait Subsystem: Send + Sync {
    /// Which subsystem this is.
    fn id(&self) -> SubsystemId;
    /// Called once when a new game starts, in execution order. Build initial state here.
    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called at 00:00 of each day before `on_tick`.
    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called every tick.
    fn on_tick(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called after the last tick of each day.
    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called after `on_day_end` on Sundays.
    fn on_week_end(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called after the last day of a month.
    fn on_month_end(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called after the last day of a quarter (after `on_month_end`).
    fn on_quarter_end(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Called after 31 December (after `on_quarter_end`).
    fn on_year_end(&self, world: &mut World, ctx: &mut Ctx) {}
    /// Offer a player command. Return [`CommandOutcome::NotHandled`] if it is not yours.
    fn handle_command(
        &self,
        world: &mut World,
        cmd: &PlayerCommand,
        ctx: &mut Ctx,
    ) -> CommandOutcome {
        CommandOutcome::NotHandled
    }
}
