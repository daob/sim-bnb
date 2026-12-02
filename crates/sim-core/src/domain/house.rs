//! The house: spaces, guest rooms, furnishing, systems and upgrades. Owner: `sim-house`.
//! GDD: "Setting: the Diemen house", "House, rooms and upgrades".

use crate::ids::RoomId;
use crate::money::Cents;
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a space is used for. Sets how it counts in the floor-area budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RoomRole {
    /// Guest room: counts fully toward the B&B area.
    Guest,
    /// Shared with guests (bathroom, breakfast corner): counts half.
    Shared,
    /// Family only: counts zero.
    Family,
    /// Storage: counts zero.
    Storage,
}

/// Furnishing / quality tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tier {
    /// t = 0.
    Basic,
    /// t = 1.
    Good,
    /// t = 2.
    Premium,
}

impl Tier {
    /// Numeric tier 0–2 used in the quality formula.
    pub fn level(self) -> u8 {
        self as u8
    }
}

/// A space in the house.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Room {
    /// Id.
    pub id: RoomId,
    /// Stable key from the house layout, e.g. `"attic"`, `"small_bedroom"`.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Floor (0 = ground).
    pub floor: u8,
    /// Floor area in m².
    pub area_m2: f64,
    /// Current role.
    pub role: RoomRole,
    /// Has its own shower room.
    pub en_suite: bool,
    /// Bed tier, if furnished as a bedroom.
    pub bed_tier: Option<Tier>,
    /// Decor tier, if furnished.
    pub decor_tier: Option<Tier>,
    /// Desk present.
    pub desk: bool,
    /// Air conditioning present.
    pub ac: bool,
    /// Soundproofed.
    pub soundproofed: bool,
    /// Bed condition 0–100 (−1 per 10 nights).
    pub bed_condition: f64,
    /// Cleanliness 0–10; set by turnover, lowered by guests.
    pub cleanliness: f64,
    /// Closed (leak, works) until this day, exclusive.
    pub closed_until: Option<Day>,
    /// Nights slept since the last linen change (for turnover / refresh).
    pub nights_since_turnover: u32,
}

impl Room {
    /// Room quality q in 0.8–1.3 (GDD "Room quality q"):
    /// q = 0.8 + 0.1·t_bed + 0.1·[en-suite] + 0.05·t_decor + 0.05·[size ≥ 14 m²] + 0.05·[desk or AC],
    /// clamped to 1.3. Unfurnished counts as tier 0.
    pub fn quality(&self) -> f64 {
        let t_bed = self.bed_tier.map_or(0, Tier::level) as f64;
        let t_decor = self.decor_tier.map_or(0, Tier::level) as f64;
        let q = 0.8
            + 0.1 * t_bed
            + if self.en_suite { 0.1 } else { 0.0 }
            + 0.05 * t_decor
            + if self.area_m2 >= 14.0 { 0.05 } else { 0.0 }
            + if self.desk || self.ac { 0.05 } else { 0.0 };
        q.min(1.3)
    }

    /// True if the room can take guests on `day` (guest role, furnished with a bed, not closed).
    pub fn bookable_on(&self, day: Day) -> bool {
        self.role == RoomRole::Guest
            && self.bed_tier.is_some()
            && self.closed_until.is_none_or(|d| day >= d)
    }
}

/// A house system with a condition (GDD table "House systems").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HouseSystem {
    /// Hot water.
    Boiler,
    /// Wi-Fi signal per floor.
    Wifi,
    /// Bathrooms usable.
    Plumbing,
    /// Heating and cooling.
    Heating,
    /// Noise between rooms (no failure).
    Insulation,
    /// Fire safety.
    SmokeDetectors,
}

impl HouseSystem {
    /// All systems.
    pub const ALL: [HouseSystem; 6] = [
        HouseSystem::Boiler,
        HouseSystem::Wifi,
        HouseSystem::Plumbing,
        HouseSystem::Heating,
        HouseSystem::Insulation,
        HouseSystem::SmokeDetectors,
    ];
}

/// State of one system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemState {
    /// Condition 0–100.
    pub condition: f64,
    /// Broken since this day, if broken.
    pub broken_since: Option<Day>,
    /// Day of last maintenance.
    pub last_maintained: Option<Day>,
}

impl Default for SystemState {
    fn default() -> Self {
        SystemState {
            condition: 80.0,
            broken_since: None,
            last_maintained: None,
        }
    }
}

/// One-off upgrades (GDD table "Upgrades"). Per-room upgrades are flags on [`Room`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Upgrade {
    /// En-suite shower room (per room; also sets `Room::en_suite`).
    EnSuite,
    /// Soundproofing (per room).
    Soundproofing,
    /// Smart lock and self check-in.
    SmartLock,
    /// Air conditioning (per room).
    AirConditioning,
    /// Guest bike (each).
    GuestBike,
    /// Bike shed (needed for bikes).
    BikeShed,
    /// Washer-dryer.
    WasherDryer,
    /// Mesh Wi-Fi.
    MeshWifi,
    /// Private family doorbell.
    FamilyDoorbell,
    /// Garden terrace.
    GardenTerrace,
    /// Desk (per room).
    Desk,
    /// Fire-safety kit (detectors, extinguisher, blanket).
    FireSafetyKit,
    /// Family lounge (family-side).
    FamilyLounge,
    /// Teen room makeover (family-side).
    TeenRoomMakeover,
}

/// Furnishing items (GDD table "Furnishing tiers").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FurnishItem {
    /// Bed and mattress.
    Bed,
    /// Three linen sets.
    Linen,
    /// Decor and furniture.
    Decor,
    /// Breakfast set-up (house-wide; sets the breakfast tier ceiling).
    BreakfastSetup,
}

/// Saved house state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HouseState {
    /// Scenario key of the layout, e.g. `"diemen_terraced"`.
    pub layout: String,
    /// Total living area in m² (sets the 30% cap).
    pub total_area_m2: f64,
    /// All spaces.
    pub rooms: Vec<Room>,
    /// System conditions.
    pub systems: BTreeMap<HouseSystem, SystemState>,
    /// House-wide upgrades owned (per-room ones are also flagged on the room).
    pub upgrades: BTreeSet<Upgrade>,
    /// Number of guest bikes.
    pub bikes: u8,
    /// Breakfast set-up tier (ceiling for breakfast quality).
    pub breakfast_setup: Option<Tier>,
    /// "Risky build" toggle: allows building over the area cap, raises inspection odds.
    pub risky_build: bool,
}

impl HouseState {
    /// Room by id.
    pub fn room(&self, id: RoomId) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }
    /// Mutable room by id.
    pub fn room_mut(&mut self, id: RoomId) -> Option<&mut Room> {
        self.rooms.iter_mut().find(|r| r.id == id)
    }
    /// Guest rooms.
    pub fn guest_rooms(&self) -> impl Iterator<Item = &Room> {
        self.rooms.iter().filter(|r| r.role == RoomRole::Guest)
    }
}

/// Player commands for the house.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HouseCommand {
    /// Change a space's role (e.g. attic storage → guest room).
    SetRole {
        /// Room.
        room: RoomId,
        /// New role.
        role: RoomRole,
    },
    /// Buy a furnishing item for a room (or the house, for breakfast set-up).
    Furnish {
        /// Room (ignored for `BreakfastSetup`).
        room: RoomId,
        /// Item.
        item: FurnishItem,
        /// Tier.
        tier: Tier,
    },
    /// Buy an upgrade, per room where it applies.
    BuyUpgrade {
        /// Upgrade.
        upgrade: Upgrade,
        /// Room for per-room upgrades.
        room: Option<RoomId>,
    },
    /// Schedule maintenance on a system (creates an ops task).
    Maintain(HouseSystem),
    /// Repair a broken system; `replace` buys new (boiler €2,800 vs €350 repair).
    Repair {
        /// System.
        system: HouseSystem,
        /// Replace instead of repair.
        replace: bool,
    },
    /// Toggle risky build.
    SetRiskyBuild(bool),
}

/// Events emitted by the house.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HouseEvent {
    /// A system failed.
    SystemFailed(HouseSystem),
    /// A system was repaired or replaced.
    SystemRepaired(HouseSystem),
    /// Condition is low; failure odds high.
    SystemWorn(HouseSystem),
    /// A room changed role.
    RoleChanged {
        /// Room.
        room: RoomId,
        /// New role.
        role: RoomRole,
    },
    /// Upgrade bought.
    UpgradeBought(Upgrade),
    /// Room closed until a day.
    RoomClosed {
        /// Room.
        room: RoomId,
        /// Reopens on this day.
        until: Day,
    },
    /// The area cap blocks a build.
    AreaCapExceeded,
}

/// Per-system tuning row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemSpec {
    /// System.
    pub system: HouseSystem,
    /// Base daily failure odds p₀.
    pub p0: f64,
    /// Condition lost per day.
    pub wear_per_day: f64,
    /// Repair cost.
    pub repair_cost: Cents,
    /// Replace cost.
    pub replace_cost: Cents,
}

/// House tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HouseTuning {
    /// B&B area cap as share of the house (0.30).
    pub area_cap_share: f64,
    /// Absolute area cap in m² (50).
    pub area_cap_max_m2: f64,
    /// System table.
    pub systems: Vec<SystemSpec>,
    /// Cost per (item, tier): Basic/Good/Premium.
    pub furnish_costs: Vec<(FurnishItem, [Cents; 3])>,
    /// Upgrade costs.
    pub upgrade_costs: Vec<(Upgrade, Cents)>,
    /// Area an en-suite adds to a room.
    pub en_suite_area_m2: f64,
}

impl Default for HouseTuning {
    fn default() -> Self {
        use HouseSystem::*;
        let s = |system, p0, wear_per_day, repair: i64, replace: i64| SystemSpec {
            system,
            p0,
            wear_per_day,
            repair_cost: Cents::euros(repair),
            replace_cost: Cents::euros(replace),
        };
        let e = Cents::euros;
        HouseTuning {
            area_cap_share: 0.30,
            area_cap_max_m2: 50.0,
            systems: vec![
                s(Boiler, 0.0008, 0.06, 350, 2800),
                s(Wifi, 0.002, 0.05, 60, 250),
                s(Plumbing, 0.0005, 0.04, 250, 1500),
                s(Heating, 0.0006, 0.05, 300, 2500),
                s(Insulation, 0.0, 0.0, 0, 1800),
                s(SmokeDetectors, 0.001, 0.05, 20, 140),
            ],
            furnish_costs: vec![
                (FurnishItem::Bed, [e(600), e(1400), e(2600)]),
                (FurnishItem::Linen, [e(180), e(330), e(600)]),
                (FurnishItem::Decor, [e(800), e(1500), e(2400)]),
                (FurnishItem::BreakfastSetup, [e(300), e(700), e(1500)]),
            ],
            upgrade_costs: vec![
                (Upgrade::EnSuite, e(12_000)),
                (Upgrade::Soundproofing, e(1800)),
                (Upgrade::SmartLock, e(250)),
                (Upgrade::AirConditioning, e(1200)),
                (Upgrade::GuestBike, e(300)),
                (Upgrade::BikeShed, e(900)),
                (Upgrade::WasherDryer, e(900)),
                (Upgrade::MeshWifi, e(250)),
                (Upgrade::FamilyDoorbell, e(150)),
                (Upgrade::GardenTerrace, e(2000)),
                (Upgrade::Desk, e(250)),
                (Upgrade::FireSafetyKit, e(140)),
                (Upgrade::FamilyLounge, e(3000)),
                (Upgrade::TeenRoomMakeover, e(1500)),
            ],
            en_suite_area_m2: 4.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(area: f64) -> Room {
        Room {
            id: RoomId(1),
            key: "attic".into(),
            name: "Attic".into(),
            floor: 2,
            area_m2: area,
            role: RoomRole::Guest,
            en_suite: false,
            bed_tier: None,
            decor_tier: None,
            desk: false,
            ac: false,
            soundproofed: false,
            bed_condition: 100.0,
            cleanliness: 8.0,
            closed_until: None,
            nights_since_turnover: 0,
        }
    }

    #[test]
    fn quality_matches_gdd_examples() {
        // Basic room with a shared bathroom scores 0.8.
        let mut r = room(11.0);
        r.bed_tier = Some(Tier::Basic);
        r.decor_tier = Some(Tier::Basic);
        assert!((r.quality() - 0.8).abs() < 1e-9);
        // Premium en-suite attic scores 1.3.
        let mut a = room(19.0);
        a.bed_tier = Some(Tier::Premium);
        a.decor_tier = Some(Tier::Premium);
        a.en_suite = true;
        a.desk = true;
        assert!((a.quality() - 1.3).abs() < 1e-9);
    }
}
