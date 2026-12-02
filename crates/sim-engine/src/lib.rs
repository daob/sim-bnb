//! # sim-engine
//!
//! Composes the feature subsystems into one deterministic game loop.
//!
//! * [`Engine::new_game`] builds a [`World`] and lets every subsystem set it up.
//! * [`Engine::submit`] applies a [`PlayerCommand`] now and records it in the command log.
//! * [`Engine::step`] advances one 10-minute tick, calling subsystem hooks in
//!   [`SubsystemId`](sim_core::SubsystemId) order (see `sim_core::subsystem` for the hook order).
//! * [`Engine::replay`] rebuilds a game from its config and command log; a replay must give
//!   the same [`World::state_hash`] as the original (tested in `tests/replay.rs`).
//!
//! The engine has no I/O and no wall clock. The frontend decides how many ticks to run
//! per frame; the headless runner runs as fast as it can.

pub mod progress;
pub mod save;

use sim_core::command::CommandEnvelope;
use sim_core::time::{TICKS_PER_DAY, Weekday};
use sim_core::{
    CommandOutcome, Ctx, NewGameConfig, PlayerCommand, SimEvent, Subsystem, Tick, Tuning, World,
};
use std::collections::VecDeque;

/// How many recent events the engine keeps for the UI feed.
pub const FEED_LEN: usize = 500;

/// The standard subsystem set, in execution order.
pub fn default_systems() -> Vec<Box<dyn Subsystem>> {
    let systems: Vec<Box<dyn Subsystem>> = vec![
        Box::new(sim_calendar::CalendarSystem),
        Box::new(sim_house::HouseSystemRules),
        Box::new(sim_household::HouseholdSystem),
        Box::new(sim_demand::DemandSystem),
        Box::new(sim_ops::OpsSystem),
        Box::new(sim_stay::StaySystem),
        Box::new(sim_rules::RulesSystem),
        Box::new(sim_events::EventsSystem),
        Box::new(progress::ProgressSystem),
    ];
    debug_assert!(systems.windows(2).all(|w| w[0].id() < w[1].id()));
    systems
}

/// A running game.
pub struct Engine {
    world: World,
    tuning: Tuning,
    systems: Vec<Box<dyn Subsystem>>,
    log: Vec<CommandEnvelope>,
    step_events: Vec<SimEvent>,
    feed: VecDeque<SimEvent>,
}

impl Engine {
    /// Start a new game with the standard subsystems.
    pub fn new_game(config: NewGameConfig, tuning: Tuning) -> Engine {
        Engine::new_game_with(config, tuning, default_systems())
    }

    /// Start a new game with a custom subsystem set (tests, tools).
    pub fn new_game_with(
        config: NewGameConfig,
        tuning: Tuning,
        systems: Vec<Box<dyn Subsystem>>,
    ) -> Engine {
        let world = World::new(config, &tuning);
        let mut engine = Engine {
            world,
            tuning,
            systems,
            log: Vec::new(),
            step_events: Vec::new(),
            feed: VecDeque::new(),
        };
        let now = engine.world.now();
        let mut ctx = Ctx::new(&engine.tuning, now, &mut engine.step_events);
        for s in &engine.systems {
            s.on_new_game(&mut engine.world, &mut ctx);
        }
        engine.flush_feed();
        engine
    }

    /// Resume from a saved world and its command log. Use the tuning stored in the save
    /// (`save::SaveFile::tuning`) so the game continues under the same numbers.
    pub fn from_save(world: World, log: Vec<CommandEnvelope>, tuning: Tuning) -> Engine {
        Engine {
            world,
            tuning,
            systems: default_systems(),
            log,
            step_events: Vec::new(),
            feed: VecDeque::new(),
        }
    }

    /// Read-only snapshot of the state.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// Mutable world access for tests and tools only. Game code must use commands.
    #[doc(hidden)]
    pub fn world_mut_for_tests(&mut self) -> &mut World {
        &mut self.world
    }

    /// Tuning in use.
    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The command log so far.
    pub fn command_log(&self) -> &[CommandEnvelope] {
        &self.log
    }

    /// Recent events, oldest first.
    pub fn feed(&self) -> impl Iterator<Item = &SimEvent> {
        self.feed.iter()
    }

    /// Apply a command at the current tick. Every submitted command is logged (even rejected
    /// ones) so a replay offers exactly the same commands in the same order.
    pub fn submit(&mut self, cmd: PlayerCommand) -> CommandOutcome {
        let now = self.world.now();
        self.log.push(CommandEnvelope {
            at: now,
            cmd: cmd.clone(),
        });
        self.apply(&cmd)
    }

    fn apply(&mut self, cmd: &PlayerCommand) -> CommandOutcome {
        let now = self.world.now();
        let mut ctx = Ctx::new(&self.tuning, now, &mut self.step_events);
        let mut outcome = CommandOutcome::NotHandled;
        for s in &self.systems {
            outcome = s.handle_command(&mut self.world, cmd, &mut ctx);
            if outcome != CommandOutcome::NotHandled {
                break;
            }
        }
        self.flush_feed();
        outcome
    }

    /// Advance one tick. Returns the events emitted during it.
    pub fn step(&mut self) -> Vec<SimEvent> {
        let now = self.world.now();
        let mut ctx = Ctx::new(&self.tuning, now, &mut self.step_events);
        let w = &mut self.world;
        if now.tick_of_day() == 0 {
            for s in &self.systems {
                s.on_day_start(w, &mut ctx);
            }
        }
        for s in &self.systems {
            s.on_tick(w, &mut ctx);
        }
        if now.tick_of_day() == TICKS_PER_DAY - 1 {
            let date = w.clock.date_of(now.day());
            for s in &self.systems {
                s.on_day_end(w, &mut ctx);
            }
            if date.weekday() == Weekday::Sun {
                for s in &self.systems {
                    s.on_week_end(w, &mut ctx);
                }
            }
            if date.is_month_end() {
                for s in &self.systems {
                    s.on_month_end(w, &mut ctx);
                }
            }
            if date.is_quarter_end() {
                for s in &self.systems {
                    s.on_quarter_end(w, &mut ctx);
                }
            }
            if date.is_year_end() {
                for s in &self.systems {
                    s.on_year_end(w, &mut ctx);
                }
            }
        }
        w.clock.now = now.next();
        let out = self.step_events.clone();
        self.flush_feed();
        out
    }

    /// Advance `n` ticks.
    pub fn run_ticks(&mut self, n: u64) {
        for _ in 0..n {
            self.step();
        }
    }

    /// Advance to the start of the day `n` days from now.
    pub fn run_days(&mut self, n: u32) {
        let target = self.world.today().plus(n).start();
        self.run_until(target);
    }

    /// Advance until `tick` (exclusive: stops with `world.now() == tick`).
    pub fn run_until(&mut self, tick: Tick) {
        while self.world.now() < tick {
            self.step();
        }
    }

    /// Rebuild a game from its config and command log, up to `until`.
    pub fn replay(
        config: NewGameConfig,
        tuning: Tuning,
        log: &[CommandEnvelope],
        until: Tick,
    ) -> Engine {
        let mut e = Engine::new_game(config, tuning);
        for env in log.iter().take_while(|env| env.at <= until) {
            e.run_until(env.at);
            e.submit(env.cmd.clone());
        }
        e.run_until(until);
        e
    }

    /// Take the narration requests emitted since the last call.
    pub fn drain_narration(&mut self) -> Vec<sim_core::narration::NarrationRequest> {
        std::mem::take(&mut self.world.narration.pending)
    }

    /// Stable state hash.
    pub fn state_hash(&self) -> u64 {
        self.world.state_hash()
    }

    fn flush_feed(&mut self) {
        for e in self.step_events.drain(..) {
            if self.feed.len() == FEED_LEN {
                self.feed.pop_front();
            }
            self.feed.push_back(e);
        }
    }
}
