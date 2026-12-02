//! Where each space sits in the cutaway (GDD "Setting: the Diemen house"), and the mapping
//! between screen points and house coordinates. Pure functions, no Bevy systems.
//!
//! House coordinates: x to the right, y up, origin at the left end of the ground floor.
//! One unit is drawn as one logical pixel at scale 1.

use bevy::math::{Rect, Vec2};
use sim_core::domain::house::{HouseState, RoomRole};
use sim_core::ids::RoomId;

/// Inside width of the house.
pub const HOUSE_W: f32 = 600.0;
/// Height of one floor.
pub const FLOOR_H: f32 = 110.0;
/// Width of the stair column at the right end of every floor.
pub const STAIR_W: f32 = 64.0;
/// Height of the roof above the top floor.
pub const ROOF_H: f32 = 100.0;
/// Width of the back garden to the left of the house.
pub const GARDEN_W: f32 = 200.0;
/// Gap between spaces (drawn as wall).
pub const WALL: f32 = 6.0;

/// What a space in the cutaway is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpaceKind {
    /// A room from the house state; clickable.
    Room(RoomId),
    /// A family space the simulation does not model (main bedroom, stairs).
    Decor(&'static str),
    /// The back garden, outside.
    Garden,
}

/// One space and its rectangle in house coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    /// What it is.
    pub kind: SpaceKind,
    /// Display name.
    pub name: String,
    /// Role (decor spaces count as family).
    pub role: RoomRole,
    /// Floor, 0 = ground.
    pub floor: u8,
    /// Inside rectangle.
    pub rect: Rect,
    /// Closed (leak, works).
    pub closed: bool,
}

/// A family space the presets do not model, drawn so the cutaway reads as a whole house.
struct Decor {
    key: &'static str,
    name: &'static str,
    floor: u8,
    area_m2: f32,
    /// Placed left of the modelled rooms on its floor.
    first: bool,
}

/// Unmodelled spaces of the Diemen terraced house: the parents' bedroom on the first floor
/// and the teen's room next to the attic. Stairs are added on every floor.
const DIEMEN_DECOR: [Decor; 2] = [
    Decor {
        key: "main_bedroom",
        name: "Main bedroom",
        floor: 1,
        area_m2: 14.0,
        first: true,
    },
    Decor {
        key: "teen_room",
        name: "Teen's room",
        floor: 2,
        area_m2: 12.0,
        first: false,
    },
];

/// Number of floors drawn (at least the three floors of the Diemen house).
pub fn floors(house: &HouseState) -> u8 {
    house
        .rooms
        .iter()
        .map(|r| r.floor + 1)
        .max()
        .unwrap_or(0)
        .max(3)
}

/// Bottom y of a floor.
pub fn floor_y(floor: u8) -> f32 {
    f32::from(floor) * FLOOR_H
}

/// The house's bounding box including roof, garden and a margin.
pub fn bounds(house: &HouseState) -> Rect {
    let top = floor_y(floors(house)) + ROOF_H;
    Rect::new(-GARDEN_W - 30.0, -30.0, HOUSE_W + 30.0, top + 20.0)
}

/// Lay the house out: per floor, modelled rooms (in id order) and decor spaces side by side
/// with widths proportional to their area, then the stairs; plus the garden.
pub fn spaces(house: &HouseState, today: sim_core::time::Day) -> Vec<Space> {
    let mut out = Vec::new();
    for floor in 0..floors(house) {
        // (kind, name, role, area, closed)
        let mut row: Vec<(SpaceKind, String, RoomRole, f32, bool)> = Vec::new();
        let decor = DIEMEN_DECOR
            .iter()
            .filter(|d| d.floor == floor && house.layout == "diemen_terraced");
        let mut rooms: Vec<_> = house.rooms.iter().filter(|r| r.floor == floor).collect();
        rooms.sort_by_key(|r| r.id);
        for d in decor.clone().filter(|d| d.first) {
            row.push(decor_entry(d));
        }
        for r in rooms {
            let closed = r.closed_until.is_some_and(|d| d > today);
            row.push((
                SpaceKind::Room(r.id),
                r.name.clone(),
                r.role,
                r.area_m2.max(1.0) as f32,
                closed,
            ));
        }
        for d in decor.filter(|d| !d.first) {
            row.push(decor_entry(d));
        }
        let total: f32 = row.iter().map(|e| e.3).sum();
        let usable = HOUSE_W - STAIR_W - WALL * row.len() as f32;
        let y0 = floor_y(floor) + WALL;
        let y1 = floor_y(floor + 1);
        let mut x = 0.0;
        for (kind, name, role, area, closed) in row {
            let w = if total > 0.0 {
                usable * area / total
            } else {
                0.0
            };
            out.push(Space {
                kind,
                name,
                role,
                floor,
                rect: Rect::new(x, y0, x + w, y1),
                closed,
            });
            x += w + WALL;
        }
        out.push(Space {
            kind: SpaceKind::Decor(if floor == 0 { "hall" } else { "landing" }),
            name: if floor == 0 { "Hall" } else { "Landing" }.into(),
            role: RoomRole::Family,
            floor,
            rect: Rect::new(x, y0, HOUSE_W, y1),
            closed: false,
        });
    }
    out.push(Space {
        kind: SpaceKind::Garden,
        name: "Garden".into(),
        role: RoomRole::Family,
        floor: 0,
        rect: Rect::new(-GARDEN_W, 0.0, -WALL * 2.0, FLOOR_H * 0.45),
        closed: false,
    });
    out
}

fn decor_entry(d: &Decor) -> (SpaceKind, String, RoomRole, f32, bool) {
    (
        SpaceKind::Decor(d.key),
        d.name.into(),
        RoomRole::Family,
        d.area_m2,
        false,
    )
}

/// x of the stair column's centre.
pub fn stair_x() -> f32 {
    HOUSE_W - STAIR_W / 2.0
}

/// Maps between a screen rectangle (logical points, y down) and house coordinates, fitting
/// `bounds` inside the screen rectangle. The house camera uses the same fit
/// (`ScalingMode::AutoMin` over the bounds), so both agree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Screen rectangle, logical points.
    pub screen: Rect,
    /// House area shown.
    pub bounds: Rect,
}

impl Fit {
    /// Screen points per house unit.
    pub fn scale(self) -> f32 {
        let s = self.screen.size() / self.bounds.size();
        s.x.min(s.y)
    }
    /// Screen point to house coordinates.
    pub fn to_house(self, p: Vec2) -> Vec2 {
        let d = (p - self.screen.center()) / self.scale();
        Vec2::new(self.bounds.center().x + d.x, self.bounds.center().y - d.y)
    }
    /// House coordinates to a screen point.
    pub fn to_screen(self, h: Vec2) -> Vec2 {
        let d = (h - self.bounds.center()) * self.scale();
        Vec2::new(self.screen.center().x + d.x, self.screen.center().y - d.y)
    }
}

/// The space under a house point.
pub fn hit(spaces: &[Space], p: Vec2) -> Option<&Space> {
    spaces.iter().find(|s| s.rect.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::ids::IdAlloc;
    use sim_core::time::Day;

    fn diemen() -> HouseState {
        sim_content::presets::diemen_terraced(&mut IdAlloc::default())
    }

    #[test]
    fn diemen_has_three_floors_and_every_room() {
        let house = diemen();
        let sp = spaces(&house, Day(0));
        assert_eq!(floors(&house), 3);
        for r in &house.rooms {
            let s = sp
                .iter()
                .find(|s| s.kind == SpaceKind::Room(r.id))
                .expect("room drawn");
            assert_eq!(s.floor, r.floor);
            assert!(s.rect.min.y >= floor_y(r.floor) && s.rect.max.y <= floor_y(r.floor + 1));
        }
        // Stairs on every floor, the garden outside.
        assert_eq!(
            sp.iter()
                .filter(|s| matches!(s.kind, SpaceKind::Decor("hall" | "landing")))
                .count(),
            3
        );
        assert!(sp.iter().any(|s| s.kind == SpaceKind::Garden));
    }

    #[test]
    fn spaces_do_not_overlap_and_stay_inside_the_house() {
        let sp = spaces(&diemen(), Day(0));
        let inside: Vec<_> = sp.iter().filter(|s| s.kind != SpaceKind::Garden).collect();
        for (i, a) in inside.iter().enumerate() {
            assert!(a.rect.min.x >= -1e-3 && a.rect.max.x <= HOUSE_W + 1e-3);
            assert!(a.rect.width() > 10.0, "{} too narrow", a.name);
            for b in &inside[i + 1..] {
                let o = a.rect.intersect(b.rect);
                assert!(o.is_empty(), "{} overlaps {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn widths_follow_area_on_a_floor() {
        let house = diemen();
        let sp = spaces(&house, Day(0));
        let w = |key: &str| {
            let id = house.rooms.iter().find(|r| r.key == key).expect("room").id;
            sp.iter()
                .find(|s| s.kind == SpaceKind::Room(id))
                .expect("space")
                .rect
                .width()
        };
        // Small bedroom 11 m², study 8 m², bathroom 6 m².
        assert!((w("small_bedroom") / w("study") - 11.0 / 8.0).abs() < 1e-3);
        assert!(w("study") > w("family_bathroom"));
    }

    #[test]
    fn closed_rooms_are_marked() {
        let mut house = diemen();
        house.rooms[0].closed_until = Some(Day(3));
        let sp = spaces(&house, Day(1));
        let id = house.rooms[0].id;
        assert!(sp.iter().any(|s| s.kind == SpaceKind::Room(id) && s.closed));
        let sp = spaces(&house, Day(3));
        assert!(
            sp.iter()
                .any(|s| s.kind == SpaceKind::Room(id) && !s.closed)
        );
    }

    #[test]
    fn fit_round_trips_and_centres() {
        let fit = Fit {
            screen: Rect::new(100.0, 50.0, 700.0, 650.0),
            bounds: bounds(&diemen()),
        };
        let p = Vec2::new(321.0, 456.0);
        assert!((fit.to_screen(fit.to_house(p)) - p).length() < 1e-3);
        assert!((fit.to_house(fit.screen.center()) - fit.bounds.center()).length() < 1e-3);
        // Up on screen is up in the house.
        assert!(fit.to_house(Vec2::new(400.0, 60.0)).y > fit.to_house(Vec2::new(400.0, 600.0)).y);
        // The whole house fits.
        let lo = fit.to_screen(Vec2::new(fit.bounds.min.x, fit.bounds.max.y));
        let hi = fit.to_screen(Vec2::new(fit.bounds.max.x, fit.bounds.min.y));
        assert!(lo.x >= 100.0 - 1e-3 && lo.y >= 50.0 - 1e-3);
        assert!(hi.x <= 700.0 + 1e-3 && hi.y <= 650.0 + 1e-3);
    }

    #[test]
    fn clicking_the_attic_hits_the_attic() {
        let house = diemen();
        let sp = spaces(&house, Day(0));
        let attic = house
            .rooms
            .iter()
            .find(|r| r.key == "attic")
            .expect("attic");
        let fit = Fit {
            screen: Rect::new(0.0, 0.0, 800.0, 600.0),
            bounds: bounds(&house),
        };
        let s = sp
            .iter()
            .find(|s| s.kind == SpaceKind::Room(attic.id))
            .expect("space");
        let click = fit.to_screen(s.rect.center());
        let got = hit(&sp, fit.to_house(click)).expect("hit");
        assert_eq!(got.kind, SpaceKind::Room(attic.id));
        // A click on the sky hits nothing.
        assert!(hit(&sp, fit.to_house(Vec2::new(5.0, 5.0))).is_none());
    }
}
