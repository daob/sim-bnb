//! Saves (SAV-1): a save and load anywhere in a game must not change how it continues, the
//! loaded world must hash like the saved one, the log must replay to it, and old save
//! versions must load through the migrations.

use narrator::harness::TextStore;
use narrator::{Narrator, TemplateBackend};
use proptest::prelude::*;
use sim_core::domain::guests::{Channel, DemandCommand};
use sim_core::domain::house::{FurnishItem, HouseCommand, RoomRole, Tier, Upgrade};
use sim_core::domain::rules::{ComplianceItem, RulesCommand};
use sim_core::money::Cents;
use sim_core::time::TICKS_PER_DAY;
use sim_core::{NewGameConfig, PlayerCommand, Tick, Tuning, World};
use sim_engine::Engine;
use sim_engine::save::{self, Prefs, SaveFile};

fn config(seed: u64) -> NewGameConfig {
    NewGameConfig {
        seed,
        ..NewGameConfig::default()
    }
}

/// A stateless player (so it behaves the same after a load): sets up the attic on day 0
/// like the starter bot and accepts every request from then on, permit or not.
fn act(w: &World) -> Vec<PlayerCommand> {
    let mut cmds = Vec::new();
    if w.today().0 == 0
        && let Some(attic) = w.house.rooms.iter().find(|r| r.key == "attic")
    {
        let room = attic.id;
        cmds.push(PlayerCommand::House(HouseCommand::SetRole {
            room,
            role: RoomRole::Guest,
        }));
        for item in [FurnishItem::Bed, FurnishItem::Linen, FurnishItem::Decor] {
            cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                room,
                item,
                tier: Tier::Good,
            }));
        }
        cmds.push(PlayerCommand::Demand(DemandCommand::SetPrice {
            room,
            nightly: Cents::euros(95),
            weekend: Some(Cents::euros(120)),
        }));
        cmds.push(PlayerCommand::Rules(RulesCommand::Complete(
            ComplianceItem::RegistrationNumber,
        )));
        cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
            upgrade: Upgrade::FireSafetyKit,
            room: None,
        }));
        cmds.push(PlayerCommand::Rules(RulesCommand::ApplyForPermit));
        for channel in [Channel::PlatformA, Channel::PlatformB] {
            cmds.push(PlayerCommand::Demand(DemandCommand::SetChannelListed {
                channel,
                listed: true,
            }));
        }
    }
    for r in &w.demand.requests {
        cmds.push(PlayerCommand::Demand(DemandCommand::Accept(r.id)));
    }
    cmds
}

/// Play until `until`, letting the player act at the start of every day.
fn play_until(e: &mut Engine, until: Tick) {
    while e.world().now() < until {
        if e.world().now().tick_of_day() == 0 {
            for cmd in act(e.world()) {
                e.submit(cmd);
            }
        }
        e.step();
    }
}

fn at(day: u32, tick: u32) -> Tick {
    Tick(u64::from(day * TICKS_PER_DAY + tick))
}

/// Save at `save_at`, load through the compressed format, then play both copies on to
/// `end`. Returns (straight, loaded) hashes, and checks the load and replay hashes on the way.
fn save_load_continue(seed: u64, save_at: Tick, end: Tick) -> (u64, u64) {
    let mut a = Engine::new_game(config(seed), Tuning::default());
    play_until(&mut a, save_at);
    let bytes =
        save::encode(&SaveFile::of(&a, &TextStore::default(), &Prefs::default())).expect("encode");
    let loaded = save::decode(&bytes).expect("decode");
    assert_eq!(loaded.state_hash, Some(a.state_hash()));
    save::verify_replay(&loaded).expect("replay reaches the saved hash");
    let (mut b, _, _) = loaded.into_engine();
    assert_eq!(b.state_hash(), a.state_hash(), "from_save hash");
    play_until(&mut a, end);
    play_until(&mut b, end);
    // The loaded game's log must also replay from a new game.
    let r = Engine::replay(config(seed), Tuning::default(), b.command_log(), end);
    assert_eq!(r.state_hash(), b.state_hash(), "replay of the loaded game");
    (a.state_hash(), b.state_hash())
}

#[test]
fn the_test_player_runs_a_busy_b_and_b() {
    // The save tests are only meaningful if stays open and close around the save points.
    let mut e = Engine::new_game(config(1), Tuning::default());
    play_until(&mut e, at(130, 0));
    let w = e.world();
    assert!(w.demand.bookings.len() >= 10, "{}", w.demand.bookings.len());
    assert!(!w.stay.reviews.is_empty());
}

#[test]
fn save_points_across_seeds_continue_identically() {
    for seed in [1, 2, 3, 17, 99] {
        for (day, tick) in [(0, 1), (2, 70), (14, 0), (31, 66), (45, 143), (90, 100)] {
            let save_at = at(day, tick);
            let (straight, loaded) = save_load_continue(seed, save_at, at(day + 40, 5));
            assert_eq!(
                straight, loaded,
                "seed {seed}, saved at day {day} tick {tick}"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    #[test]
    fn any_save_point_continues_identically(
        seed in 1u64..100_000,
        day in 0u32..150,
        tick in 0u32..TICKS_PER_DAY,
        more in 1u32..60,
    ) {
        let save_at = at(day, tick);
        let (straight, loaded) = save_load_continue(seed, save_at, at(day + more, tick));
        prop_assert_eq!(straight, loaded);
    }
}

#[test]
fn narrated_text_and_prefs_survive_a_reload() {
    let mut e = Engine::new_game(config(4), Tuning::default());
    let mut narrator = Narrator::new(TemplateBackend);
    play_until(&mut e, at(60, 0));
    for req in e.drain_narration() {
        narrator.request(req);
    }
    narrator.poll();
    assert!(!narrator.store().texts.is_empty(), "60 days produce text");
    let first = *narrator.store().texts.keys().next().expect("text");
    narrator.mark_seen(first);
    let prefs = Prefs { ai_guests: true };
    let bytes = save::encode(&SaveFile::of(&e, narrator.store(), &prefs)).expect("encode");
    let (b, text, prefs_back) = save::decode(&bytes).expect("decode").into_engine();
    assert_eq!(&text, narrator.store());
    assert!(text.texts[&first].seen);
    assert_eq!(prefs_back, prefs);
    assert_eq!(b.state_hash(), e.state_hash());
}

/// `tests/fixtures/save_v1.json` was written by the version-1 code (seed 11, attic set up,
/// saved at day 5 05:30). It has no narrator text, preferences or stored hash.
#[test]
fn version_1_fixture_migrates_and_plays_on() {
    let raw = include_str!("fixtures/save_v1.json");
    assert!(raw.starts_with(r#"{"version":1,"#));
    let s = save::decode(raw.as_bytes()).expect("v1 save loads");
    assert_eq!(s.version, sim_core::SAVE_VERSION);
    assert_eq!(s.world.version, sim_core::SAVE_VERSION);
    assert_eq!(s.world.now(), Tick(777));
    assert_eq!(s.world.config.seed, 11);
    assert_eq!(s.log.len(), 2);
    assert!(s.text.texts.is_empty());
    assert_eq!(s.prefs, Prefs::default());
    assert_eq!(s.state_hash, Some(s.world.state_hash()));
    // The migrated world re-saves and loads at the current version.
    let again = save::decode(&save::encode(&s).expect("encode")).expect("decode");
    assert_eq!(again, s);
    let (mut e, _, _) = s.into_engine();
    e.run_days(10);
    assert_eq!(e.world().today().0, 15);
}
