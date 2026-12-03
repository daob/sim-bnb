//! Save files (ticket SAV-1): the world snapshot, the command log, the tuning, the narrator's
//! accepted text and the player's UI preferences.
//!
//! * **Format.** A [`SaveFile`] is JSON. [`encode`] compresses it with DEFLATE behind a short
//!   header (`SBNB` and a container byte); [`decode`] also reads plain JSON, so exported
//!   saves from before compression still load.
//! * **Versions.** [`SaveFile::version`] is [`sim_core::SAVE_VERSION`] when written. On load,
//!   [`migrate`] lifts an older save step by step on the JSON tree before it is parsed, so
//!   old saves keep loading after the format changes. A save from a newer game is refused.
//! * **Verification.** A save stores the world's [`World::state_hash`]. [`decode`] refuses a
//!   save whose world does not hash the same after loading, and [`verify_replay`] checks
//!   that replaying the log from a new game reaches the same hash.
//! * **What is not saved.** The engine's UI feed and the narration outbox (the frontend
//!   drains it every frame). Scan cursors marked `#[serde(skip)]` in `World` are rebuilt by
//!   their subsystems; `tests/save.rs` checks that a save and load anywhere in a game does not
//!   change how it continues.

use crate::Engine;
use narrator::harness::TextStore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sim_core::command::CommandEnvelope;
use sim_core::{Tuning, World};
use std::fmt;

/// First bytes of a compressed save.
pub const MAGIC: &[u8; 4] = b"SBNB";

/// Container format after [`MAGIC`]: 1 = DEFLATE (raw, no zlib header) of the JSON.
pub const CONTAINER_DEFLATE: u8 = 1;

/// DEFLATE level (0–10). 6 is the usual speed/size balance.
const DEFLATE_LEVEL: u8 = 6;

/// Largest JSON a save may inflate to (guards against a corrupt or hostile file).
pub const MAX_JSON_BYTES: usize = 256 * 1024 * 1024;

/// Player preferences kept with the game. They are not part of [`World`], never hashed and
/// never affect the simulation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The "AI guests" switch (NAR-2): write guest text with the local model.
    pub ai_guests: bool,
}

/// A save file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    /// Save format version ([`sim_core::SAVE_VERSION`] when written).
    pub version: u32,
    /// World snapshot.
    pub world: World,
    /// Command log since the start of the game.
    pub log: Vec<CommandEnvelope>,
    /// Tuning the game was played with (a later balance pass must not change old saves).
    pub tuning: Tuning,
    /// Narrator text by request id, so a loaded game shows the same words (GDD "Saved text").
    #[serde(default)]
    pub text: TextStore,
    /// UI preferences.
    #[serde(default)]
    pub prefs: Prefs,
    /// [`World::state_hash`] at save time. `None` only in saves from before version 2.
    #[serde(default)]
    pub state_hash: Option<u64>,
}

impl SaveFile {
    /// Snapshot a running game with the narrator's text and the UI preferences.
    pub fn of(engine: &Engine, text: &TextStore, prefs: &Prefs) -> SaveFile {
        SaveFile {
            version: sim_core::SAVE_VERSION,
            world: engine.world().clone(),
            log: engine.command_log().to_vec(),
            tuning: engine.tuning().clone(),
            text: text.clone(),
            prefs: prefs.clone(),
            state_hash: Some(engine.state_hash()),
        }
    }

    /// Resume the game: an engine with the saved world, log and tuning.
    pub fn into_engine(self) -> (Engine, TextStore, Prefs) {
        let engine = Engine::from_save(self.world, self.log, self.tuning);
        (engine, self.text, self.prefs)
    }
}

/// Why a save could not be read.
#[derive(Debug)]
pub enum SaveError {
    /// Not a save (wrong header or not JSON).
    NotASave,
    /// Unknown container byte after the header.
    UnknownContainer(u8),
    /// The compressed data is damaged, or inflates past [`MAX_JSON_BYTES`].
    Corrupt(String),
    /// The JSON does not match the save format.
    Json(serde_json::Error),
    /// Written by a newer game than this one.
    TooNew {
        /// The save's version.
        found: u32,
    },
    /// No migration from this version.
    NoMigration {
        /// The save's version.
        found: u32,
    },
    /// The loaded world does not hash to the value stored in the save.
    HashMismatch {
        /// Hash stored in the save.
        saved: u64,
        /// Hash of the loaded world.
        loaded: u64,
    },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::NotASave => write!(f, "not a SimBnB save"),
            SaveError::UnknownContainer(b) => write!(f, "unknown save container {b}"),
            SaveError::Corrupt(e) => write!(f, "damaged save: {e}"),
            SaveError::Json(e) => write!(f, "save format: {e}"),
            SaveError::TooNew { found } => write!(
                f,
                "save version {found} is newer than this game ({})",
                sim_core::SAVE_VERSION
            ),
            SaveError::NoMigration { found } => write!(f, "no migration from save version {found}"),
            SaveError::HashMismatch { saved, loaded } => write!(
                f,
                "loaded world hash {loaded:#018x} differs from saved {saved:#018x}"
            ),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<serde_json::Error> for SaveError {
    fn from(e: serde_json::Error) -> Self {
        SaveError::Json(e)
    }
}

/// Serialise a save without narrator text or preferences (tools and tests).
pub fn to_json(
    world: &World,
    log: &[CommandEnvelope],
    tuning: &Tuning,
) -> Result<String, serde_json::Error> {
    serde_json::to_string(&SaveFile {
        version: sim_core::SAVE_VERSION,
        world: world.clone(),
        log: log.to_vec(),
        tuning: tuning.clone(),
        text: TextStore::default(),
        prefs: Prefs::default(),
        state_hash: Some(world.state_hash()),
    })
}

/// Parse a JSON save, migrating it to the current version.
pub fn from_json(s: &str) -> Result<SaveFile, SaveError> {
    parse(serde_json::from_str(s)?)
}

/// Compress a save: [`MAGIC`], [`CONTAINER_DEFLATE`], then DEFLATE of the JSON.
pub fn encode(save: &SaveFile) -> Result<Vec<u8>, SaveError> {
    let json = serde_json::to_vec(save)?;
    let mut out = Vec::with_capacity(json.len() / 4 + 8);
    out.extend_from_slice(MAGIC);
    out.push(CONTAINER_DEFLATE);
    out.extend(miniz_oxide::deflate::compress_to_vec(&json, DEFLATE_LEVEL));
    Ok(out)
}

/// Read a save written by [`encode`] (or plain JSON), migrate it and check its hash.
pub fn decode(bytes: &[u8]) -> Result<SaveFile, SaveError> {
    let value: Value = if let Some(rest) = bytes.strip_prefix(MAGIC.as_slice()) {
        match rest.split_first() {
            Some((&CONTAINER_DEFLATE, data)) => {
                let json = miniz_oxide::inflate::decompress_to_vec_with_limit(data, MAX_JSON_BYTES)
                    .map_err(|e| SaveError::Corrupt(e.to_string()))?;
                serde_json::from_slice(&json)?
            }
            Some((&b, _)) => return Err(SaveError::UnknownContainer(b)),
            None => return Err(SaveError::NotASave),
        }
    } else if bytes.trim_ascii_start().first() == Some(&b'{') {
        serde_json::from_slice(bytes)?
    } else {
        return Err(SaveError::NotASave);
    };
    parse(value)
}

/// Migrate, parse, then check the stored hash (or fill it in for old saves).
fn parse(value: Value) -> Result<SaveFile, SaveError> {
    let mut save: SaveFile = serde_json::from_value(migrate(value)?)?;
    let loaded = save.world.state_hash();
    match save.state_hash {
        Some(saved) if saved != loaded => return Err(SaveError::HashMismatch { saved, loaded }),
        _ => save.state_hash = Some(loaded),
    }
    Ok(save)
}

/// The version a save JSON tree declares (0 if it has none).
fn version_of(v: &Value) -> u32 {
    v.get("version")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

/// Lift a save JSON tree to [`sim_core::SAVE_VERSION`], one version at a time.
///
/// Add one arm per format change: bump `SAVE_VERSION`, write `vN_to_vN+1` on the JSON tree,
/// and add a fixture of the old format to `tests/fixtures/` with a test that loads it.
pub fn migrate(mut v: Value) -> Result<Value, SaveError> {
    loop {
        let found = version_of(&v);
        if found == sim_core::SAVE_VERSION {
            return Ok(v);
        }
        if found > sim_core::SAVE_VERSION {
            return Err(SaveError::TooNew { found });
        }
        match found {
            1 => v1_to_v2(&mut v),
            _ => return Err(SaveError::NoMigration { found }),
        }
    }
}

/// Version 1 → 2: adds the narrator text, the UI preferences and the stored hash. The world
/// format is unchanged apart from its version number.
fn v1_to_v2(v: &mut Value) {
    if let Some(obj) = v.as_object_mut() {
        obj.entry("text").or_insert_with(|| json!({ "texts": {} }));
        obj.entry("prefs")
            .or_insert_with(|| json!({ "ai_guests": false }));
        obj.insert("state_hash".into(), Value::Null);
        obj.insert("version".into(), json!(2));
        if let Some(world) = obj.get_mut("world").and_then(Value::as_object_mut) {
            world.insert("version".into(), json!(2));
        }
    }
}

/// Replay the save's command log from a new game up to the saved time and compare hashes.
/// Returns the replayed hash on a mismatch. Cost: as long as playing the game headless.
pub fn verify_replay(save: &SaveFile) -> Result<(), u64> {
    let replayed = Engine::replay(
        save.world.config.clone(),
        save.tuning.clone(),
        &save.log,
        save.world.now(),
    );
    let hash = replayed.state_hash();
    if hash == save.world.state_hash() {
        Ok(())
    } else {
        Err(hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::NewGameConfig;

    fn game() -> Engine {
        let mut e = Engine::new_game(NewGameConfig::default(), Tuning::default());
        e.run_days(3);
        e
    }

    #[test]
    fn encode_decode_roundtrips() {
        let e = game();
        let prefs = Prefs { ai_guests: true };
        let save = SaveFile::of(&e, &TextStore::default(), &prefs);
        let bytes = encode(&save).expect("encode");
        assert!(bytes.starts_with(MAGIC));
        let back = decode(&bytes).expect("decode");
        assert_eq!(back, save);
        assert_eq!(back.state_hash, Some(e.state_hash()));
        let json = serde_json::to_vec(&save).expect("json");
        assert!(
            bytes.len() * 3 < json.len(),
            "{} vs {}",
            bytes.len(),
            json.len()
        );
    }

    #[test]
    fn plain_json_still_loads() {
        let e = game();
        let json = to_json(e.world(), e.command_log(), e.tuning()).expect("json");
        let s = decode(format!("\n {json}").as_bytes()).expect("decode");
        assert_eq!(s.world.state_hash(), e.state_hash());
    }

    #[test]
    fn rejects_garbage_and_damage() {
        assert!(matches!(decode(b"hello"), Err(SaveError::NotASave)));
        assert!(matches!(decode(b"SBNB"), Err(SaveError::NotASave)));
        assert!(matches!(
            decode(b"SBNB\x09xx"),
            Err(SaveError::UnknownContainer(9))
        ));
        let mut bytes = encode(&SaveFile::of(
            &game(),
            &TextStore::default(),
            &Prefs::default(),
        ))
        .expect("encode");
        bytes.truncate(bytes.len() / 2);
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn tampered_world_fails_the_hash_check() {
        let e = game();
        let mut save = SaveFile::of(&e, &TextStore::default(), &Prefs::default());
        save.world.ids = Default::default();
        let bytes = encode(&save).expect("encode");
        assert!(matches!(
            decode(&bytes),
            Err(SaveError::HashMismatch { .. })
        ));
    }

    #[test]
    fn newer_and_unknown_versions_are_refused() {
        let mut v = json!({ "version": sim_core::SAVE_VERSION + 1 });
        assert!(matches!(migrate(v.clone()), Err(SaveError::TooNew { .. })));
        v["version"] = json!(0);
        assert!(matches!(
            migrate(v),
            Err(SaveError::NoMigration { found: 0 })
        ));
    }

    #[test]
    fn prefs_are_not_in_the_world_hash() {
        let e = game();
        let a = SaveFile::of(&e, &TextStore::default(), &Prefs { ai_guests: false });
        let b = SaveFile::of(&e, &TextStore::default(), &Prefs { ai_guests: true });
        assert_eq!(a.state_hash, b.state_hash);
    }
}
