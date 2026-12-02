//! Determinism: the same seed and the same commands must give the same game.
//! If this test fails after your change, you introduced non-determinism (HashMap iteration,
//! wall-clock time, an unseeded RNG, or a command that is not logged).

use sim_core::domain::guests::DemandCommand;
use sim_core::domain::house::{HouseCommand, RoomRole};
use sim_core::money::Cents;
use sim_core::{NewGameConfig, PlayerCommand, Tuning};
use sim_engine::{Engine, save};

fn config(seed: u64) -> NewGameConfig {
    NewGameConfig {
        seed,
        ..NewGameConfig::default()
    }
}

/// A scripted player: converts the attic, prices it, then plays for 120 days.
fn scripted(seed: u64) -> Engine {
    let mut e = Engine::new_game(config(seed), Tuning::default());
    let attic = e
        .world()
        .house
        .rooms
        .iter()
        .find(|r| r.key == "attic")
        .expect("attic")
        .id;
    e.submit(PlayerCommand::House(HouseCommand::SetRole {
        room: attic,
        role: RoomRole::Guest,
    }));
    e.run_days(3);
    e.submit(PlayerCommand::Demand(DemandCommand::SetPrice {
        room: attic,
        nightly: Cents::euros(105),
        weekend: Some(Cents::euros(125)),
    }));
    e.run_days(117);
    e
}

#[test]
fn same_seed_same_game() {
    let a = scripted(42);
    let b = scripted(42);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.world(), b.world());
}

#[test]
fn replay_from_log_matches() {
    let a = scripted(7);
    let b = Engine::replay(
        config(7),
        Tuning::default(),
        a.command_log(),
        a.world().now(),
    );
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn replay_stops_at_until() {
    let a = scripted(5);
    let until = sim_core::Day(1).start();
    let b = Engine::replay(config(5), Tuning::default(), a.command_log(), until);
    assert_eq!(b.world().now(), until);
    assert_eq!(b.command_log().len(), 1);
}

#[test]
fn different_seed_different_game() {
    assert_ne!(scripted(1).state_hash(), scripted(2).state_hash());
}

#[test]
fn save_load_continue_matches() {
    let mut a = scripted(9);
    let json = save::to_json(a.world(), a.command_log(), a.tuning()).expect("save");
    let s = save::from_json(&json).expect("load");
    let mut b = Engine::from_save(s.world, s.log, s.tuning);
    a.run_days(30);
    b.run_days(30);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn new_game_has_house_and_family() {
    let e = Engine::new_game(config(1), Tuning::default());
    assert!(!e.world().house.rooms.is_empty());
    assert!(e.world().household.host.is_some());
    assert_eq!(e.world().cash(), Cents::euros(9000));
}
