//! Player commands. Everything the player does goes through a [`PlayerCommand`], is
//! logged with its tick, and can be replayed. The UI and bots only ever submit commands.

use crate::domain::events::EventsCommand;
use crate::domain::guests::DemandCommand;
use crate::domain::house::HouseCommand;
use crate::domain::household::HouseholdCommand;
use crate::domain::ops::OpsCommand;
use crate::domain::rules::RulesCommand;
use crate::domain::stay::StayCommand;
use crate::time::Tick;
use serde::{Deserialize, Serialize};

/// A player command, grouped by the feature that handles it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlayerCommand {
    /// Prices, calendar, channels, requests, messages.
    Demand(DemandCommand),
    /// Rooms, furnishing, upgrades, repairs.
    House(HouseCommand),
    /// Family, host, opening choice.
    Household(HouseholdCommand),
    /// Tasks, help, breakfast.
    Ops(OpsCommand),
    /// Review replies.
    Stay(StayCommand),
    /// Permit, compliance, loans.
    Rules(RulesCommand),
    /// Event-card choices.
    Events(EventsCommand),
}

/// A command with the tick it was applied at (the replay log entry).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandEnvelope {
    /// Tick it was applied at (before that tick's subsystems ran).
    pub at: Tick,
    /// Command.
    pub cmd: PlayerCommand,
}

/// Result of offering a command to a subsystem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandOutcome {
    /// Not this subsystem's command.
    NotHandled,
    /// Applied.
    Applied,
    /// Understood but refused, with a player-facing reason key.
    Rejected(String),
}
