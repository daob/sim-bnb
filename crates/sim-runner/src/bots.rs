//! Scripted strategies. Foundation ships two simple ones; ticket BOT-1 adds the GDD five.

use crate::Bot;
use sim_core::domain::guests::{Channel, DemandCommand};
use sim_core::domain::house::{HouseCommand, RoomRole};
use sim_core::money::Cents;
use sim_core::{PlayerCommand, World};

/// Does nothing. Baseline: the household without a B&B.
#[derive(Debug, Default)]
pub struct IdleBot;

impl Bot for IdleBot {
    fn name(&self) -> &'static str {
        "idle"
    }
    fn act(&mut self, _world: &World) -> Vec<PlayerCommand> {
        Vec::new()
    }
}

/// Converts the attic on day 0, prices it at €105/€125, lists on platform A, and accepts
/// every request.
#[derive(Debug, Default)]
pub struct StarterBot {
    set_up: bool,
}

impl Bot for StarterBot {
    fn name(&self) -> &'static str {
        "starter"
    }
    fn act(&mut self, world: &World) -> Vec<PlayerCommand> {
        let mut cmds = Vec::new();
        if !self.set_up {
            self.set_up = true;
            if let Some(attic) = world.house.rooms.iter().find(|r| r.key == "attic") {
                cmds.push(PlayerCommand::House(HouseCommand::SetRole {
                    room: attic.id,
                    role: RoomRole::Guest,
                }));
                cmds.push(PlayerCommand::Demand(DemandCommand::SetPrice {
                    room: attic.id,
                    nightly: Cents::euros(105),
                    weekend: Some(Cents::euros(125)),
                }));
                cmds.push(PlayerCommand::Demand(DemandCommand::SetChannelListed {
                    channel: Channel::PlatformA,
                    listed: true,
                }));
            }
        }
        for r in &world.demand.requests {
            cmds.push(PlayerCommand::Demand(DemandCommand::Accept(r.id)));
        }
        cmds
    }
}

/// Bot by name.
pub fn by_name(name: &str) -> Option<Box<dyn Bot>> {
    match name {
        "idle" => Some(Box::new(IdleBot)),
        "starter" => Some(Box::new(StarterBot::default())),
        _ => None,
    }
}
