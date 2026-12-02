//! Starting house layouts and household presets (GDD "Setting: the Diemen house").

use sim_core::domain::house::{HouseState, HouseSystem, Room, RoomRole, SystemState};
use sim_core::domain::household::{Member, MemberRole, MemberTrait, Need};
use sim_core::ids::IdAlloc;
use std::collections::BTreeMap;

fn room(ids: &mut IdAlloc, key: &str, name: &str, floor: u8, area: f64, role: RoomRole) -> Room {
    Room {
        id: ids.room(),
        key: key.into(),
        name: name.into(),
        floor,
        area_m2: area,
        role,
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

/// The default terraced house in Diemen-Noord: 124 m² over three floors.
/// The attic starts as storage; the player converts it to guest room 1.
pub fn diemen_terraced(ids: &mut IdAlloc) -> HouseState {
    let rooms = vec![
        room(ids, "attic", "Attic room", 2, 15.0, RoomRole::Storage),
        room(
            ids,
            "small_bedroom",
            "Small bedroom",
            1,
            11.0,
            RoomRole::Family,
        ),
        room(ids, "study", "Study", 1, 8.0, RoomRole::Family),
        room(
            ids,
            "family_bathroom",
            "Family bathroom",
            1,
            6.0,
            RoomRole::Family,
        ),
        room(
            ids,
            "living_kitchen",
            "Living and kitchen",
            0,
            42.0,
            RoomRole::Family,
        ),
    ];
    let mut systems = BTreeMap::new();
    for s in HouseSystem::ALL {
        systems.insert(s, SystemState::default());
    }
    HouseState {
        layout: "diemen_terraced".into(),
        total_area_m2: 124.0,
        rooms,
        systems,
        ..HouseState::default()
    }
}

/// House layout by key. Only `"diemen_terraced"` exists so far; unknown keys fall back to it.
/// Add corner-house and apartment variants here (GDD "Run-to-run variation").
pub fn house(key: &str, ids: &mut IdAlloc) -> HouseState {
    let _ = key;
    diemen_terraced(ids)
}

fn member(
    ids: &mut IdAlloc,
    name: &str,
    role: MemberRole,
    age: u8,
    traits: Vec<MemberTrait>,
    harmony: f64,
) -> Member {
    Member {
        id: ids.member(),
        name: name.into(),
        role,
        age,
        traits,
        needs: Need::ALL.iter().map(|n| (*n, 70.0)).collect(),
        harmony,
    }
}

/// The default household: host, partner, teen (14), child (8); the cat is a flag.
/// Returns the members; the host is always first.
pub fn default_family(ids: &mut IdAlloc, start_harmony: f64) -> Vec<Member> {
    vec![
        member(ids, "You", MemberRole::Host, 42, vec![], start_harmony),
        member(
            ids,
            "Sam",
            MemberRole::Partner,
            43,
            vec![MemberTrait::Cook],
            start_harmony,
        ),
        member(
            ids,
            "Noor",
            MemberRole::Teen,
            14,
            vec![MemberTrait::Gamer],
            start_harmony,
        ),
        member(
            ids,
            "Pim",
            MemberRole::Child,
            8,
            vec![MemberTrait::Chatterbox],
            start_harmony,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diemen_house_matches_gdd() {
        let mut ids = IdAlloc::default();
        let h = diemen_terraced(&mut ids);
        assert_eq!(h.total_area_m2, 124.0);
        // B&B cap = min(30% × 124, 50) = 37.2 m²
        let cap = (0.30 * h.total_area_m2).min(50.0);
        assert!((cap - 37.2).abs() < 1e-9);
        assert!(
            h.rooms
                .iter()
                .any(|r| r.key == "attic" && r.area_m2 == 15.0)
        );
    }
}
