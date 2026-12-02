//! Runs the engine at the chosen speed and feeds the narrator.

use bevy::prelude::*;
use narrator::Narrator;
use narrator_webllm::{GpuShare, WebLlmBackend};
use sim_core::time::TICKS_PER_DAY;
use sim_core::{CommandOutcome, NewGameConfig, PlayerCommand};
use sim_engine::Engine;

/// Game speed. 1× is one tick per real second (a game day in 2.4 minutes, GDD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    /// Paused.
    Paused,
    /// 1×.
    X1,
    /// 2×.
    X2,
    /// 4×.
    X4,
    /// Developer fast-forward: one day per second.
    Fast,
}

impl Speed {
    /// Ticks per real second.
    pub fn ticks_per_sec(self) -> f32 {
        match self {
            Speed::Paused => 0.0,
            Speed::X1 => 1.0,
            Speed::X2 => 2.0,
            Speed::X4 => 4.0,
            Speed::Fast => TICKS_PER_DAY as f32,
        }
    }
}

/// The running game as a Bevy resource.
#[derive(Resource)]
pub struct GameState {
    /// The simulation.
    pub engine: Engine,
    /// The narrator. Templates until the player switches "AI guests" on (WebLLM, browser only).
    pub narrator: Narrator<WebLlmBackend>,
    /// Holds model work back while frame time is over budget (GPU sharing).
    pub gpu: GpuShare,
    /// Speed.
    pub speed: Speed,
    /// Fractional ticks carried between frames.
    pub carry: f32,
}

impl GameState {
    /// A new default game. Seed is fixed for now; the new-game screen (UI-1) chooses it.
    pub fn new_default() -> Self {
        let tuning = sim_content::load_tuning().unwrap_or_default();
        GameState {
            engine: Engine::new_game(NewGameConfig::default(), tuning),
            narrator: Narrator::new(WebLlmBackend::from_page()),
            gpu: GpuShare::default(),
            speed: Speed::Paused,
            carry: 0.0,
        }
    }

    /// Submit a player command (the only way the UI changes the game). Returns the outcome
    /// so the UI can show why a command was refused.
    pub fn submit(&mut self, cmd: PlayerCommand) -> CommandOutcome {
        self.engine.submit(cmd)
    }
}

/// Bevy system: advance the engine and pump the narrator.
pub fn advance(time: Res<Time>, mut game: ResMut<GameState>) {
    let game = &mut *game;
    // Auto-pause on decision cards (GDD).
    if !game.engine.world().events.pending.is_empty() {
        game.speed = Speed::Paused;
    }
    game.carry += time.delta_secs() * game.speed.ticks_per_sec();
    let n = game.carry.floor() as u64;
    game.carry -= n as f32;
    // Cap work per frame to keep the frame rate up.
    for _ in 0..n.min(TICKS_PER_DAY as u64) {
        game.engine.step();
    }
    for req in game.engine.drain_narration() {
        game.narrator.request(req);
    }
    let game_paused = game.speed == Speed::Paused;
    game.gpu
        .update(&mut game.narrator, time.delta_secs(), game_paused);
    game.narrator.poll();
}
