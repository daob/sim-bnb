//! Golden seed (BAL-1): one 365-day game, Balanced strategy, seed 1, with the shipped tuning
//! (`sim_content::load_tuning`, i.e. the GDD defaults plus `data/tuning.ron`).
//!
//! The end-state hash pins the whole game. If a change moves it on purpose (a rule or a
//! tuning value), update the expected values here in the same PR and say why; the readable
//! numbers below show what moved. If it moves by accident, something broke determinism or
//! changed a rule.

use sim_engine::Engine;
use sim_runner::run;
use sim_runner::strategies::{Strategy, StrategyBot};
use sim_runner::summary::summarise;

const SEED: u64 = 1;
const DAYS: u32 = 365;

/// Expected end state of the golden game.
// Changed by SAV-1: SAVE_VERSION 1 → 2 is part of the hashed world; all game numbers are unchanged.
// Changed again by the Tasks tab fix: `OpsState::usual` (empty for the bot) is a new hashed
// field; all game numbers are unchanged.
// Changed again by the pacing rebalance: the instant-book rules (off by default) are a new
// hashed field; all game numbers are unchanged.
const HASH: u64 = 3_107_569_335_712_377_555;
const NIGHTS_SOLD: u32 = 324;
const RATING_X100: i64 = 872;
const CASH_CENTS: i64 = 2_106_466;
const HOST_HOURS: i64 = 1023;

#[test]
fn golden_balanced_seed_one_year() {
    let tuning = sim_content::load_tuning().expect("tuning.ron");
    let mut bot = StrategyBot::new(Strategy::balanced());
    let (engine, rows) = run(SEED, DAYS, &mut bot, &tuning);
    let w = engine.world();
    let year = &summarise(&rows, w)[0];
    let got = (
        engine.state_hash(),
        year.room_nights_sold,
        (year.rating_end * 100.0).round() as i64,
        w.cash().0,
        year.host_hours.round() as i64,
    );
    eprintln!("golden: {got:?}");
    assert_eq!(
        got,
        (HASH, NIGHTS_SOLD, RATING_X100, CASH_CENTS, HOST_HOURS),
        "(hash, nights sold, rating ×100, cash in cents, host hours)"
    );

    // The same commands replayed give the same game.
    let replayed = Engine::replay(
        sim_core::NewGameConfig {
            seed: SEED,
            ..sim_core::NewGameConfig::default()
        },
        tuning,
        engine.command_log(),
        w.now(),
    );
    assert_eq!(replayed.state_hash(), engine.state_hash());
}
