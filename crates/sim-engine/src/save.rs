//! Save files: the world snapshot, the command log and the tuning, as JSON (ticket SAV-1 adds
//! compression, narration text and migrations).

use serde::{Deserialize, Serialize};
use sim_core::command::CommandEnvelope;
use sim_core::{Tuning, World};

/// A save file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    /// Save format version (`sim_core::SAVE_VERSION`).
    pub version: u32,
    /// World snapshot.
    pub world: World,
    /// Command log since the start of the game.
    pub log: Vec<CommandEnvelope>,
    /// Tuning the game was played with (a later balance pass must not change old saves).
    pub tuning: Tuning,
}

/// Serialise a save.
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
    })
}

/// Parse a save. Version migrations go here.
pub fn from_json(s: &str) -> Result<SaveFile, serde_json::Error> {
    serde_json::from_str(s)
}
