//! House panel: room roles under the floor-area budget, furnishing, upgrades, and systems
//! with condition bars and repairs (GDD "Setting: the Diemen house", "House, rooms and
//! upgrades"). Every purchase shows its cost and the cash after it; role changes show the
//! B&B area they would leave; furnishing shows the new room quality q.

use super::common::{self, BAD, GOOD, WARN, buy_button};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::house::{
    FurnishItem, HouseCommand, HouseState, HouseSystem, HouseTuning, Room, RoomRole, Tier, Upgrade,
};
use sim_core::ids::RoomId;
use sim_core::{PlayerCommand, World};

/// Form state: the room whose details are open.
#[derive(Debug, Default)]
pub struct Form {
    selected: Option<RoomId>,
}

impl Form {
    /// Open `room`'s details (the house view's click hook).
    pub fn select(&mut self, room: RoomId) {
        self.selected = Some(room);
    }
}

const ROLES: [(RoomRole, &str); 4] = [
    (RoomRole::Guest, "Guest room"),
    (RoomRole::Shared, "Shared"),
    (RoomRole::Family, "Family"),
    (RoomRole::Storage, "Storage"),
];

const TIERS: [Tier; 3] = [Tier::Basic, Tier::Good, Tier::Premium];

/// House-wide upgrades offered in the panel, with their GDD effect.
const HOUSE_UPGRADES: [(Upgrade, &str); 9] = [
    (Upgrade::SmartLock, "Self check-in, saves 30 min; Host −0.3"),
    (Upgrade::MeshWifi, "Fixes the weak attic Wi-Fi"),
    (Upgrade::FireSafetyKit, "Detectors, extinguisher, blanket"),
    (Upgrade::WasherDryer, "Laundry time −30%"),
    (Upgrade::FamilyDoorbell, "Family privacy +5"),
    (Upgrade::BikeShed, "Needed for guest bikes"),
    (Upgrade::GuestBike, "Rent at €12/day (needs a shed)"),
    (Upgrade::GardenTerrace, "Breakfast outside in summer"),
    (Upgrade::FamilyLounge, "Family harmony, not revenue"),
];

/// Per-room upgrades with their GDD effect.
const ROOM_UPGRADES: [(Upgrade, &str); 4] = [
    (Upgrade::EnSuite, "q +0.1; uses 4 m² of the budget"),
    (Upgrade::Soundproofing, "Quiet +2, fewer clashes"),
    (
        Upgrade::AirConditioning,
        "Comfort holds in heatwaves; q +0.05 with no desk",
    ),
    (Upgrade::Desk, "q +0.05 with no AC"),
];

/// B&B area if `room` took `role` (the role-change preview).
pub fn area_if(house: &HouseState, t: &HouseTuning, room: &Room, role: RoomRole) -> f64 {
    house.area_used(t) - room.counted_area(t) + room.counted_area_as(role, t)
}

/// Draw the panel.
pub fn show(ui: &mut egui::Ui, game: &GameState, form: &mut Form, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let tuning = game.engine.tuning();
    let t = &tuning.house;
    let limit = tuning.finance.overdraft_limit;

    // Area budget meter (GDD: a live counter).
    let used = w.house.area_used(t);
    let cap = w.house.area_cap(t);
    ui.heading("Floor-area budget");
    ui.horizontal(|ui| {
        let color = if used > cap + 1e-9 {
            BAD
        } else if used > 0.8 * cap {
            WARN
        } else {
            GOOD
        };
        common::meter(
            ui,
            if cap > 0.0 { used / cap } else { 1.0 },
            format!("B&B area {used:.1} / {cap:.1} m²"),
            color,
        );
        let mut risky = w.house.risky_build;
        if ui
            .checkbox(&mut risky, "Risky build")
            .on_hover_text("Allows building over the cap; raises inspection odds")
            .changed()
        {
            cmds.push(PlayerCommand::House(HouseCommand::SetRiskyBuild(risky)));
        }
    });
    ui.weak("Guest rooms count fully (plus 4 m² for an en-suite), shared spaces half, family and storage zero.");

    ui.add_space(8.0);
    ui.heading("Rooms");
    if form.selected.is_none() {
        form.selected = w.house.rooms.first().map(|r| r.id);
    }
    egui::Grid::new("rooms")
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for h in ["Space", "Floor", "Size", "Role", "Quality", "State"] {
                ui.strong(h);
            }
            ui.end_row();
            for room in &w.house.rooms {
                ui.radio_value(&mut form.selected, Some(room.id), &room.name);
                ui.label(room.floor.to_string());
                ui.label(format!("{:.0} m²", room.gross_area_m2(t)));
                role_combo(ui, w, t, room, cmds);
                if room.role == RoomRole::Guest {
                    ui.label(format!("q {:.2}", room.quality()));
                } else {
                    ui.label("");
                }
                ui.label(room_state(w, room));
                ui.end_row();
            }
        });

    if let Some(room) = form.selected.and_then(|id| w.house.room(id)) {
        ui.add_space(8.0);
        room_details(ui, w, tuning, room, cmds);
    }

    ui.add_space(8.0);
    ui.heading("House upgrades");
    egui::Grid::new("house_upgrades")
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (u, effect) in HOUSE_UPGRADES {
                let Some(cost) = t.upgrade_cost(u) else {
                    continue;
                };
                ui.label(labels::upgrade(u));
                ui.weak(effect);
                let owned = u != Upgrade::GuestBike && w.house.has_upgrade(u);
                if owned {
                    ui.colored_label(GOOD, "owned");
                } else if buy_button(ui, w, limit, "Buy", cost, effect) {
                    cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                        upgrade: u,
                        room: None,
                    }));
                }
                if u == Upgrade::GuestBike {
                    ui.label(format!("{} bikes", w.house.bikes));
                }
                ui.end_row();
            }
            ui.label("Breakfast set-up");
            ui.weak(match w.house.breakfast_setup {
                None => "none: sets the breakfast tier ceiling".to_string(),
                Some(tier) => labels::tier(tier).to_string(),
            });
            ui.horizontal(|ui| {
                for tier in TIERS {
                    let Some(cost) = t.furnish_cost(FurnishItem::BreakfastSetup, tier) else {
                        continue;
                    };
                    if buy_button(ui, w, limit, labels::tier(tier), cost, "Breakfast set-up") {
                        // The room is ignored for the house-wide breakfast set-up.
                        let room = w.house.rooms.first().map_or(RoomId(0), |r| r.id);
                        cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                            room,
                            item: FurnishItem::BreakfastSetup,
                            tier,
                        }));
                    }
                }
            });
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.heading("Systems");
    systems(ui, w, tuning, cmds);
}

fn role_combo(
    ui: &mut egui::Ui,
    w: &World,
    t: &HouseTuning,
    room: &Room,
    cmds: &mut Vec<PlayerCommand>,
) {
    let cap = w.house.area_cap(t);
    let current = ROLES
        .iter()
        .find(|(r, _)| *r == room.role)
        .map_or("?", |(_, l)| l);
    egui::ComboBox::from_id_salt(("role", room.id.0))
        .selected_text(current)
        .width(110.0)
        .show_ui(ui, |ui| {
            for (role, label) in ROLES {
                let after = area_if(&w.house, t, room, role);
                let over = after > cap + 1e-9 && role != room.role;
                let text = format!(
                    "{label}: B&B area {after:.1} / {cap:.1} m²{}",
                    if over { " (over cap)" } else { "" }
                );
                let text = if over {
                    egui::RichText::new(text).color(BAD)
                } else {
                    egui::RichText::new(text)
                };
                if ui.selectable_label(role == room.role, text).clicked() && role != room.role {
                    cmds.push(PlayerCommand::House(HouseCommand::SetRole {
                        room: room.id,
                        role,
                    }));
                }
            }
        });
}

fn room_state(w: &World, room: &Room) -> String {
    let today = w.today();
    if let Some(d) = room.closed_until
        && d > today
    {
        return format!("closed for {} days", today.days_until(d));
    }
    if room.role != RoomRole::Guest {
        return String::new();
    }
    match room.bed_tier {
        None => "needs a bed".into(),
        Some(_) => format!(
            "clean {:.0}/10, bed {:.0}%",
            room.cleanliness, room.bed_condition
        ),
    }
}

fn room_details(
    ui: &mut egui::Ui,
    w: &World,
    tuning: &sim_core::Tuning,
    room: &Room,
    cmds: &mut Vec<PlayerCommand>,
) {
    let t = &tuning.house;
    let limit = tuning.finance.overdraft_limit;
    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.strong(&room.name);
            ui.label(format!(
                "q {:.2}: bed {}, decor {}{}{}{}{}",
                room.quality(),
                room.bed_tier.map_or("none", labels::tier),
                room.decor_tier.map_or("none", labels::tier),
                if room.en_suite { ", en-suite" } else { "" },
                if room.desk { ", desk" } else { "" },
                if room.ac { ", AC" } else { "" },
                if room.soundproofed {
                    ", soundproofed"
                } else {
                    ""
                },
            ));
        });
        if room.role != RoomRole::Guest {
            ui.weak("Furnishing and room upgrades raise q only once this is a guest room.");
        }
        egui::Grid::new(("furnish", room.id.0))
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (item, label) in [
                    (FurnishItem::Bed, "Bed and mattress"),
                    (FurnishItem::Linen, "Linen (3 sets)"),
                    (FurnishItem::Decor, "Decor and furniture"),
                ] {
                    ui.label(label);
                    ui.horizontal(|ui| {
                        for tier in TIERS {
                            let Some(cost) = t.furnish_cost(item, tier) else {
                                continue;
                            };
                            let mut after = room.clone();
                            match item {
                                FurnishItem::Bed => after.bed_tier = Some(tier),
                                FurnishItem::Decor => after.decor_tier = Some(tier),
                                _ => {}
                            }
                            let effect = if after.quality() != room.quality() {
                                format!("q {:.2} -> {:.2}", room.quality(), after.quality())
                            } else {
                                String::new()
                            };
                            if buy_button(ui, w, limit, labels::tier(tier), cost, &effect) {
                                cmds.push(PlayerCommand::House(HouseCommand::Furnish {
                                    room: room.id,
                                    item,
                                    tier,
                                }));
                            }
                        }
                    });
                    ui.end_row();
                }
                for (u, effect) in ROOM_UPGRADES {
                    let Some(cost) = t.upgrade_cost(u) else {
                        continue;
                    };
                    ui.label(labels::upgrade(u));
                    let owned = match u {
                        Upgrade::EnSuite => room.en_suite,
                        Upgrade::Soundproofing => room.soundproofed,
                        Upgrade::AirConditioning => room.ac,
                        _ => room.desk,
                    };
                    if owned {
                        ui.colored_label(GOOD, "owned");
                    } else {
                        let mut after = room.clone();
                        match u {
                            Upgrade::EnSuite => after.en_suite = true,
                            Upgrade::AirConditioning => after.ac = true,
                            Upgrade::Desk => after.desk = true,
                            _ => {}
                        }
                        let mut detail = format!(
                            "{effect}. q {:.2} -> {:.2}",
                            room.quality(),
                            after.quality()
                        );
                        if u == Upgrade::EnSuite {
                            let cap = w.house.area_cap(t);
                            let new =
                                w.house.area_used(t) - room.counted_area(t) + after.counted_area(t);
                            detail.push_str(&format!(". B&B area -> {new:.1} / {cap:.1} m²"));
                        }
                        if buy_button(ui, w, limit, "Buy", cost, &detail) {
                            cmds.push(PlayerCommand::House(HouseCommand::BuyUpgrade {
                                upgrade: u,
                                room: Some(room.id),
                            }));
                        }
                    }
                    ui.weak(effect);
                    ui.end_row();
                }
            });
    });
}

fn systems(ui: &mut egui::Ui, w: &World, tuning: &sim_core::Tuning, cmds: &mut Vec<PlayerCommand>) {
    let t = &tuning.house;
    let limit = tuning.finance.overdraft_limit;
    egui::Grid::new("systems")
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for sys in HouseSystem::ALL {
                let Some(state) = w.house.systems.get(&sys) else {
                    continue;
                };
                let Some(spec) = t.system(sys) else {
                    continue;
                };
                ui.label(labels::system(sys));
                let broken = state.broken_since.is_some();
                let text = if broken {
                    "BROKEN".to_string()
                } else {
                    format!("{:.0}", state.condition)
                };
                let color = if broken {
                    BAD
                } else {
                    common::condition_color(state.condition)
                };
                common::meter(ui, state.condition / 100.0, text, color);
                let p = t.p_fail(sys, state.condition);
                ui.weak(if p > 0.0 {
                    format!("{:.2}% a day", p * 100.0)
                } else {
                    "no failures".into()
                });
                ui.horizontal(|ui| {
                    if !broken && spec.wear_per_day > 0.0 {
                        let detail = format!(
                            "Condition {:.0} -> {:.0}; failure odds {:.2}% -> {:.2}% a day",
                            state.condition,
                            state.condition.max(t.maintain_condition),
                            p * 100.0,
                            t.p_fail(sys, t.maintain_condition) * 100.0
                        );
                        if buy_button(ui, w, limit, "Maintain", spec.maintain_cost, &detail) {
                            cmds.push(PlayerCommand::House(HouseCommand::Maintain(sys)));
                        }
                    } else if broken {
                        let detail = format!(
                            "Condition -> {:.0}",
                            state.condition.max(t.repair_condition)
                        );
                        if buy_button(ui, w, limit, "Repair", spec.repair_cost, &detail) {
                            cmds.push(PlayerCommand::House(HouseCommand::Repair {
                                system: sys,
                                replace: false,
                            }));
                        }
                    }
                    let detail = format!("New: condition -> {:.0}", t.replace_condition);
                    if buy_button(ui, w, limit, "Replace", spec.replace_cost, &detail) {
                        cmds.push(PlayerCommand::House(HouseCommand::Repair {
                            system: sys,
                            replace: true,
                        }));
                    }
                });
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::ids::IdAlloc;

    #[test]
    fn attic_as_guest_room_fits_the_diemen_cap() {
        let t = HouseTuning::default();
        let house = sim_content::presets::diemen_terraced(&mut IdAlloc::default());
        let attic = house
            .rooms
            .iter()
            .find(|r| r.key == "attic")
            .expect("attic");
        assert!((area_if(&house, &t, attic, RoomRole::Guest) - 15.0).abs() < 1e-9);
        assert!((house.area_cap(&t) - 37.2).abs() < 1e-9);
        let living = house
            .rooms
            .iter()
            .find(|r| r.key == "living_kitchen")
            .expect("living");
        // 42 m² as a guest room would break the 37.2 m² cap.
        assert!(area_if(&house, &t, living, RoomRole::Guest) > house.area_cap(&t));
        // Shared counts half.
        assert!((area_if(&house, &t, living, RoomRole::Shared) - 21.0).abs() < 1e-9);
    }
}
