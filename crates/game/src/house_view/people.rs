//! Who is where in the house, by day phase (GDD "Time model": Breakfast 06–10, Turnover
//! 10–15, Arrivals 15–20, Evening 20–23, Night 23–06; "The household (default)").
//!
//! This is presentation only: the simulation does not track positions, so the view places
//! people from the phase, the weekday, room roles, bookings and the task board.

use super::layout::SpaceKind;
use sim_core::World;
use sim_core::domain::guests::BookingStatus;
use sim_core::domain::house::RoomRole;
use sim_core::domain::household::MemberRole;
use sim_core::domain::ops::{TaskStatus, Worker};
use sim_core::ids::{BookingId, MemberId, RoomId};
use sim_core::time::{DayPhase, Weekday};

/// Identity of a sprite, stable between frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Who {
    /// A household member.
    Member(MemberId),
    /// The cat.
    Cat,
    /// Guest `n` of a booking's party.
    Guest(BookingId, u8),
}

/// How a sprite is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// The player.
    Host,
    /// Partner.
    Partner,
    /// Teenager.
    Teen,
    /// Young child.
    Child,
    /// The cat.
    Cat,
    /// A guest.
    Guest,
}

/// One person (or cat) and the space they are in now.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Who.
    pub who: Who,
    /// How to draw them.
    pub look: Look,
    /// Name for the hover list.
    pub name: String,
    /// Where they are.
    pub at: SpaceKind,
}

/// Rooms the view needs, looked up by layout key and role.
struct Spots {
    kitchen: SpaceKind,
    breakfast_room: Option<RoomId>,
    child_bed: SpaceKind,
    office: SpaceKind,
}

const MAIN_BEDROOM: SpaceKind = SpaceKind::Decor("main_bedroom");
const TEEN_ROOM: SpaceKind = SpaceKind::Decor("teen_room");
const HALL: SpaceKind = SpaceKind::Decor("hall");

fn family_room(w: &World, key: &str) -> Option<RoomId> {
    w.house
        .rooms
        .iter()
        .find(|r| r.key == key && matches!(r.role, RoomRole::Family | RoomRole::Shared))
        .map(|r| r.id)
}

fn spots(w: &World) -> Spots {
    let kitchen = family_room(w, "living_kitchen").map_or(HALL, SpaceKind::Room);
    Spots {
        kitchen,
        breakfast_room: w
            .house
            .rooms
            .iter()
            .find(|r| r.key == "living_kitchen" && r.role == RoomRole::Shared)
            .map(|r| r.id),
        // The child sleeps in the small bedroom while it is still theirs, else shares with
        // the teen (GDD: "Guest room 2, if the kids share").
        child_bed: w
            .house
            .rooms
            .iter()
            .find(|r| r.key == "small_bedroom" && r.role == RoomRole::Family)
            .map_or(TEEN_ROOM, |r| SpaceKind::Room(r.id)),
        office: family_room(w, "study").map_or(kitchen, SpaceKind::Room),
    }
}

/// The room a member is working in right now, from the task board.
fn working_in(w: &World, member: MemberId) -> Option<RoomId> {
    w.ops
        .tasks
        .values()
        .find(|t| t.status == TaskStatus::InProgress && t.assigned == Some(Worker::Member(member)))
        .and_then(|t| t.room)
}

/// Everyone in the house now. People who are out (work, school, sightseeing) are left out.
pub fn place(w: &World) -> Vec<Placed> {
    let now = w.now();
    let phase = now.phase();
    let hour = now.hour();
    let weekday = w.date().weekday();
    let weekend = matches!(weekday, Weekday::Sat | Weekday::Sun);
    // Partner works four days a week (GDD), Monday to Thursday here.
    let partner_works = matches!(
        weekday,
        Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu
    );
    let s = spots(w);
    let mut out = Vec::new();

    for m in &w.household.members {
        let at = match m.role {
            MemberRole::Host => working_in(w, m.id).map(SpaceKind::Room).or(match phase {
                DayPhase::Night => Some(MAIN_BEDROOM),
                DayPhase::Breakfast => Some(s.kitchen),
                DayPhase::Turnover => Some(s.office),
                DayPhase::Arrivals => Some(HALL),
                DayPhase::Evening => Some(s.kitchen),
            }),
            MemberRole::Partner => match phase {
                DayPhase::Night => Some(MAIN_BEDROOM),
                DayPhase::Breakfast => Some(s.kitchen),
                DayPhase::Turnover | DayPhase::Arrivals if partner_works && hour < 18 => None,
                DayPhase::Turnover => Some(s.office),
                DayPhase::Arrivals | DayPhase::Evening => Some(s.kitchen),
            },
            MemberRole::Teen => working_in(w, m.id).map(SpaceKind::Room).or(match phase {
                DayPhase::Night | DayPhase::Arrivals => Some(TEEN_ROOM),
                DayPhase::Breakfast | DayPhase::Evening => Some(s.kitchen),
                DayPhase::Turnover if weekend => Some(TEEN_ROOM),
                DayPhase::Turnover => None,
            }),
            MemberRole::Child => match phase {
                // Eight-year-olds go to bed at eight.
                DayPhase::Night | DayPhase::Evening => Some(s.child_bed),
                DayPhase::Breakfast | DayPhase::Arrivals => Some(s.kitchen),
                DayPhase::Turnover if weekend => Some(SpaceKind::Garden),
                DayPhase::Turnover => None,
            },
        };
        let look = match m.role {
            MemberRole::Host => Look::Host,
            MemberRole::Partner => Look::Partner,
            MemberRole::Teen => Look::Teen,
            MemberRole::Child => Look::Child,
        };
        if let Some(at) = at {
            out.push(Placed {
                who: Who::Member(m.id),
                look,
                name: m.name.clone(),
                at,
            });
        }
    }

    if w.household.cat {
        // The cat wanders every three hours.
        let rounds = [
            s.kitchen,
            SpaceKind::Garden,
            MAIN_BEDROOM,
            s.kitchen,
            TEEN_ROOM,
            HALL,
            s.child_bed,
            MAIN_BEDROOM,
        ];
        out.push(Placed {
            who: Who::Cat,
            look: Look::Cat,
            name: "Cat".into(),
            at: rounds[(hour / 3) as usize % rounds.len()],
        });
    }

    for b in w.demand.bookings.values() {
        if b.status != BookingStatus::CheckedIn {
            continue;
        }
        let at = match phase {
            DayPhase::Breakfast => Some(SpaceKind::Room(s.breakfast_room.unwrap_or(b.room))),
            // Out sightseeing while the house is turned over.
            DayPhase::Turnover => None,
            _ => Some(SpaceKind::Room(b.room)),
        };
        let Some(at) = at else { continue };
        let guest = w.demand.guests.get(&b.guest).map(|g| g.first_name.clone());
        for n in 0..b.party.clamp(1, 4) {
            out.push(Placed {
                who: Who::Guest(b.id, n),
                look: Look::Guest,
                name: match (&guest, n) {
                    (Some(g), 0) => g.clone(),
                    (Some(g), _) => format!("{g} (party)"),
                    (None, _) => "Guest".into(),
                },
                at,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::{Booking, CancellationPolicy, Channel};
    use sim_core::ids::{GuestId, RequestId};
    use sim_core::time::{Day, Tick};
    use sim_core::{NewGameConfig, Tuning};

    fn world() -> World {
        sim_engine::Engine::new_game(NewGameConfig::default(), Tuning::default())
            .world()
            .clone()
    }

    fn at_hour(w: &mut World, day: u32, hour: u32) {
        w.clock.now = Tick::at(Day(day), hour, 0);
    }

    fn room(w: &World, key: &str) -> RoomId {
        w.house
            .rooms
            .iter()
            .find(|r| r.key == key)
            .expect("room")
            .id
    }

    fn where_is(w: &World, look: Look) -> Option<SpaceKind> {
        place(w).into_iter().find(|p| p.look == look).map(|p| p.at)
    }

    fn check_in_guest(w: &mut World, room: RoomId, party: u8) -> BookingId {
        let id = BookingId(900);
        w.demand.bookings.insert(
            id,
            Booking {
                id,
                request: RequestId(0),
                guest: GuestId(0),
                room,
                arrival: Day(0),
                nights: 3,
                party,
                channel: Channel::OwnWebsite,
                prices: vec![],
                extras: Default::default(),
                policy: CancellationPolicy::Moderate,
                status: BookingStatus::CheckedIn,
                messages: vec![],
                ticket_warning: None,
                review_asked: false,
            },
        );
        id
    }

    #[test]
    fn family_sleeps_at_night_and_eats_in_the_kitchen_at_breakfast() {
        let mut w = world();
        assert!(!w.household.members.is_empty(), "preset family");
        let kitchen = SpaceKind::Room(room(&w, "living_kitchen"));
        at_hour(&mut w, 3, 2);
        assert_eq!(where_is(&w, Look::Host), Some(MAIN_BEDROOM));
        assert_eq!(where_is(&w, Look::Teen), Some(TEEN_ROOM));
        assert_eq!(
            where_is(&w, Look::Child),
            Some(SpaceKind::Room(room(&w, "small_bedroom")))
        );
        at_hour(&mut w, 3, 7);
        for look in [Look::Host, Look::Partner, Look::Teen, Look::Child] {
            assert_eq!(where_is(&w, look), Some(kitchen), "{look:?}");
        }
    }

    #[test]
    fn school_and_work_take_people_out_on_weekdays() {
        let mut w = world();
        // Day 0 is Friday 1 January 2027; day 3 is Monday.
        assert_eq!(w.clock.start.add_days(3).weekday(), Weekday::Mon);
        at_hour(&mut w, 3, 12);
        assert_eq!(where_is(&w, Look::Child), None);
        assert_eq!(where_is(&w, Look::Teen), None);
        assert_eq!(where_is(&w, Look::Partner), None);
        assert!(where_is(&w, Look::Host).is_some());
        // Saturday: everyone home.
        at_hour(&mut w, 1, 12);
        assert_eq!(where_is(&w, Look::Child), Some(SpaceKind::Garden));
        assert!(where_is(&w, Look::Partner).is_some());
    }

    #[test]
    fn guests_sleep_in_their_room_and_go_out_at_turnover() {
        let mut w = world();
        let attic = room(&w, "attic");
        let b = check_in_guest(&mut w, attic, 2);
        at_hour(&mut w, 1, 21);
        let guests: Vec<_> = place(&w)
            .into_iter()
            .filter(|p| p.look == Look::Guest)
            .collect();
        assert_eq!(guests.len(), 2);
        assert!(guests.iter().all(|g| g.at == SpaceKind::Room(attic)));
        assert_eq!(guests[0].who, Who::Guest(b, 0));
        at_hour(&mut w, 1, 12);
        assert_eq!(where_is(&w, Look::Guest), None);
        // Breakfast in the room unless the living room is shared.
        at_hour(&mut w, 1, 8);
        assert_eq!(where_is(&w, Look::Guest), Some(SpaceKind::Room(attic)));
        let living = room(&w, "living_kitchen");
        if let Some(r) = w.house.rooms.iter_mut().find(|r| r.id == living) {
            r.role = RoomRole::Shared;
        }
        assert_eq!(where_is(&w, Look::Guest), Some(SpaceKind::Room(living)));
    }

    #[test]
    fn child_moves_in_with_the_teen_when_the_small_bedroom_is_let() {
        let mut w = world();
        let small = room(&w, "small_bedroom");
        if let Some(r) = w.house.rooms.iter_mut().find(|r| r.id == small) {
            r.role = RoomRole::Guest;
        }
        at_hour(&mut w, 2, 2);
        assert_eq!(where_is(&w, Look::Child), Some(TEEN_ROOM));
    }

    #[test]
    fn the_cat_is_shown_only_when_there_is_one() {
        let mut w = world();
        w.household.cat = true;
        assert!(where_is(&w, Look::Cat).is_some());
        w.household.cat = false;
        assert!(where_is(&w, Look::Cat).is_none());
    }
}
