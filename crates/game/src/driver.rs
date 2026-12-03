//! Runs the engine at the chosen speed and feeds the narrator.

use bevy::prelude::*;
use narrator::Narrator;
use narrator_webllm::{GpuShare, WebLlmBackend};
use sim_core::domain::ops::OpsEvent;
use sim_core::ids::RequestId;
use sim_core::time::TICKS_PER_DAY;
use sim_core::{CommandOutcome, NewGameConfig, PlayerCommand, SimEventKind, World};
use sim_engine::Engine;

/// Real seconds per game day at 1×. Faster speeds divide it (GDD "Time model").
pub const SECS_PER_DAY_1X: f32 = 60.0;

/// Game days per real second when skipping ahead.
pub const SKIP_DAYS_PER_SEC: f32 = 2.0;

/// Game speed. 1× is a game day per real minute; 2× and 4× divide that. Skip runs about
/// two days per second until something needs the player (GDD "Time model").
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
    /// Skip ahead until something needs the player: a decision card, a booking request,
    /// or a task running late.
    Fast,
}

impl Speed {
    /// Ticks per real second.
    pub fn ticks_per_sec(self) -> f32 {
        let day = TICKS_PER_DAY as f32;
        match self {
            Speed::Paused => 0.0,
            Speed::X1 => day / SECS_PER_DAY_1X,
            Speed::X2 => 2.0 * day / SECS_PER_DAY_1X,
            Speed::X4 => 4.0 * day / SECS_PER_DAY_1X,
            Speed::Fast => SKIP_DAYS_PER_SEC * day,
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
    /// Pause when a new booking request arrives (on by default). A request expires after
    /// 24 game hours, which is a minute at 1× and 15 seconds at 4×. Skip always stops.
    pub pause_on_request: bool,
    /// Set when a new request arrived since the UI last looked; the UI clears it.
    pub new_request: bool,
    /// Requests that were in the inbox at the last check.
    known_requests: Vec<RequestId>,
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
            pause_on_request: true,
            new_request: false,
            known_requests: Vec::new(),
        }
    }

    /// Submit a player command (the only way the UI changes the game). Returns the outcome
    /// so the UI can show why a command was refused.
    pub fn submit(&mut self, cmd: PlayerCommand) -> CommandOutcome {
        self.engine.submit(cmd)
    }
}

/// True if the inbox holds a request that was not there at the last check. Updates `known`.
pub fn note_new_requests(w: &World, known: &mut Vec<RequestId>) -> bool {
    let now: Vec<RequestId> = w.demand.requests.iter().map(|r| r.id).collect();
    let new = now.iter().any(|id| !known.contains(id));
    *known = now;
    new
}

/// True if skipping should stop for `kind`: a task is running late. (Decision cards and
/// requests are checked separately, because they stop every speed.)
pub fn stops_skip(kind: &SimEventKind) -> bool {
    matches!(kind, SimEventKind::Ops(OpsEvent::TaskOverdue(_)))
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
        let events = game.engine.step();
        let skipping = game.speed == Speed::Fast;
        let mut stop = !game.engine.world().events.pending.is_empty();
        if note_new_requests(game.engine.world(), &mut game.known_requests) {
            game.new_request = true;
            stop |= game.pause_on_request || skipping;
        }
        stop |= skipping && events.iter().any(|e| stops_skip(&e.kind));
        if stop {
            game.speed = Speed::Paused;
            game.carry = 0.0;
            break;
        }
    }
    for req in game.engine.drain_narration() {
        game.narrator.request(req);
    }
    let game_paused = game.speed == Speed::Paused;
    game.gpu
        .update(&mut game.narrator, time.delta_secs(), game_paused);
    game.narrator.poll();
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::{BookingRequest, Channel};
    use sim_core::ids::{GuestId, RoomId};
    use sim_core::{Cents, Day, Tick, Tuning};

    fn request(id: u32) -> BookingRequest {
        BookingRequest {
            id: RequestId(id),
            guest: GuestId(id),
            room: RoomId(1),
            arrival: Day(3),
            nights: 1,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(90)],
            wtp: Cents::euros(100),
            expires: Tick(144),
        }
    }

    #[test]
    fn speeds_take_a_minute_per_day_at_1x() {
        let secs_per_day = |s: Speed| TICKS_PER_DAY as f32 / s.ticks_per_sec();
        assert!((secs_per_day(Speed::X1) - 60.0).abs() < 1e-3);
        assert!((secs_per_day(Speed::X2) - 30.0).abs() < 1e-3);
        assert!((secs_per_day(Speed::X4) - 15.0).abs() < 1e-3);
        assert!((secs_per_day(Speed::Fast) - 0.5).abs() < 1e-3);
        assert_eq!(Speed::Paused.ticks_per_sec(), 0.0);
    }

    #[test]
    fn skip_stops_for_late_tasks_only() {
        use sim_core::ids::TaskId;
        assert!(stops_skip(&SimEventKind::Ops(OpsEvent::TaskOverdue(
            TaskId(1)
        ))));
        assert!(!stops_skip(&SimEventKind::Ops(OpsEvent::TaskCreated(
            TaskId(1)
        ))));
    }

    #[test]
    fn only_requests_not_seen_before_count_as_new() {
        let mut w = World::new(NewGameConfig::default(), &Tuning::default());
        let mut known = Vec::new();
        assert!(!note_new_requests(&w, &mut known));
        w.demand.requests.push(request(1));
        assert!(note_new_requests(&w, &mut known));
        assert!(!note_new_requests(&w, &mut known));
        // One expires, none arrives: nothing new.
        w.demand.requests.clear();
        assert!(!note_new_requests(&w, &mut known));
        w.demand.requests.push(request(2));
        assert!(note_new_requests(&w, &mut known));
    }
}
