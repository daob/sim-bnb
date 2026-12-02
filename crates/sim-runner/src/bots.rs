//! Scripted strategies. Foundation ships two simple ones; ticket BOT-1 adds the GDD five.

use crate::Bot;
use sim_core::domain::guests::{Channel, DemandCommand};
use sim_core::domain::house::{FurnishItem, HouseCommand, RoomRole, Tier};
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

/// What the starter bot buys for its guest room, all at `Tier::Good` (€3,230 in all).
const STARTER_FURNISHING: [FurnishItem; 3] =
    [FurnishItem::Bed, FurnishItem::Linen, FurnishItem::Decor];

/// Converts the attic on day 0, furnishes it (good bed, linen and decor), prices it at
/// €105/€125, lists on platform A, and accepts every request.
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
                // A guest room needs a bed to be bookable (`Room::bookable_on`).
                for item in STARTER_FURNISHING {
                    cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                        room: attic.id,
                        item,
                        tier: Tier::Good,
                    }));
                }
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
