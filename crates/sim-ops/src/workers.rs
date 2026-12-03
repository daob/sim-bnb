//! Who can do which task, who is free right now, and how well and fast they work.
//! GDD: "Operations" (Task list, Skills, Energy and stress, Help).

use sim_core::domain::household::{MemberRole, MemberTrait, OpeningChoice, Skill, WorkKind};
use sim_core::domain::ops::{HelpKind, OpsTuning, TaskKind, Worker};
use sim_core::{Tick, Weekday, World};

/// The kinds of worker the task table distinguishes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The player.
    Host,
    /// The partner (free; depends on mood).
    Partner,
    /// The teen (pocket-money deal).
    Teen,
    /// A hired cleaner.
    Cleaner,
    /// A hired innsitter.
    Innsitter,
}

/// The host skill a task uses.
pub fn skill_for(kind: TaskKind) -> Skill {
    use TaskKind::*;
    match kind {
        Breakfast | Shopping => Skill::Cooking,
        BreakfastChat | CheckIn => Skill::Hospitality,
        Turnover | Laundry | MidStayRefresh | HygieneClean | LegionellaFlush => Skill::Cleaning,
        Messages | Paperwork => Skill::Admin,
        Maintenance(_) => Skill::Diy,
    }
}

/// How a task drains energy.
pub fn work_kind(kind: TaskKind) -> WorkKind {
    use TaskKind::*;
    match kind {
        BreakfastChat | CheckIn => WorkKind::GuestContact,
        Messages | Paperwork => WorkKind::Admin,
        _ => WorkKind::Physical,
    }
}

/// The GDD "Who can do it" column.
pub fn can_do(role: Role, kind: TaskKind) -> bool {
    use TaskKind::*;
    match role {
        Role::Host => true,
        Role::Partner => matches!(
            kind,
            Breakfast | BreakfastChat | CheckIn | Turnover | Shopping
        ),
        Role::Teen => matches!(kind, Turnover | Laundry),
        Role::Cleaner => matches!(kind, Turnover | MidStayRefresh | HygieneClean),
        Role::Innsitter => matches!(kind, Breakfast | CheckIn),
    }
}

/// The role of a worker, if it is a member or helper the board knows.
pub fn role_of(world: &World, worker: Worker) -> Option<Role> {
    match worker {
        Worker::Member(id) => match world.household.member(id)?.role {
            MemberRole::Host => Some(Role::Host),
            MemberRole::Partner => Some(Role::Partner),
            MemberRole::Teen => Some(Role::Teen),
            MemberRole::Child => None,
        },
        Worker::Staff(id) => world
            .ops
            .staff
            .iter()
            .find(|s| s.id == id)
            .map(|s| match s.kind {
                HelpKind::Cleaner => Role::Cleaner,
                HelpKind::Innsitter => Role::Innsitter,
            }),
        Worker::Service => None,
    }
}

fn member_with(world: &World, role: MemberRole) -> Option<Worker> {
    world
        .household
        .members
        .iter()
        .find(|m| m.role == role)
        .map(|m| Worker::Member(m.id))
}

fn has_trait(world: &World, worker: Worker, t: MemberTrait) -> bool {
    match worker {
        Worker::Member(id) => world
            .household
            .member(id)
            .is_some_and(|m| m.traits.contains(&t)),
        _ => false,
    }
}

/// Workers who may do `kind`, best first: the player's usual choice for this kind, then
/// paid staff, the teen (on a deal), the host, the partner. A partner with the Cook trait
/// goes before the host on breakfast.
pub fn candidates(world: &World, kind: TaskKind) -> Vec<Worker> {
    let mut out: Vec<Worker> = world
        .ops
        .staff
        .iter()
        .map(|s| Worker::Staff(s.id))
        .filter(|&w| role_of(world, w).is_some_and(|r| can_do(r, kind)))
        .collect();
    let teen = member_with(world, MemberRole::Teen).filter(|_| can_do(Role::Teen, kind));
    let host = member_with(world, MemberRole::Host);
    let partner = member_with(world, MemberRole::Partner).filter(|_| can_do(Role::Partner, kind));
    let cook_first = kind == TaskKind::Breakfast
        && partner.is_some_and(|p| has_trait(world, p, MemberTrait::Cook));
    out.extend(teen);
    if cook_first {
        out.extend(partner);
        out.extend(host);
    } else {
        out.extend(host);
        out.extend(partner);
    }
    if let Some(&u) = world.ops.usual.get(&kind)
        && role_of(world, u).is_some_and(|r| can_do(r, kind))
    {
        out.retain(|&w| w != u);
        out.insert(0, u);
    }
    out
}

fn within(hours: (u32, u32), hour: u32) -> bool {
    hour >= hours.0 && hour < hours.1
}

/// Why a worker cannot pick up work right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    /// Outside working hours (asleep or off for the evening).
    OffHours,
    /// The host's day off, burnout, or weekly hours limit.
    HostOff,
    /// The partner is at their job.
    AtJob,
    /// Harmony is too low: the partner refuses, or helps only when asked directly.
    Unwilling,
    /// The teen has no paid deal, or skips today.
    NoDeal,
    /// The teen is at school.
    AtSchool,
    /// A helper did not show up today.
    NoShow,
    /// Not a person who can do tasks (a child, or someone who left).
    Unknown,
}

/// `None` if `worker` can work at `now`, otherwise the reason they cannot. `pinned` means
/// the player asked them directly (a partner between 40 and 70 harmony helps only when
/// asked).
pub fn busy_reason(
    world: &World,
    t: &OpsTuning,
    worker: Worker,
    now: Tick,
    pinned: bool,
) -> Option<Busy> {
    let hour = now.hour();
    let day = now.day();
    let weekday = world.clock.date_of(day).weekday();
    let weekend = matches!(weekday, Weekday::Sat | Weekday::Sun);
    let Some(role) = role_of(world, worker) else {
        return Some(Busy::Unknown);
    };
    let hh = &world.household;
    let check = |ok: bool, why: Busy| if ok { None } else { Some(why) };
    match role {
        Role::Host => check(within(t.work_hours, hour), Busy::OffHours).or(check(
            !hh.host_off_on(day)
                && hh.host.as_ref().is_some_and(|h| {
                    hh.host_hours_free_week
                        .is_none_or(|limit| h.hours_week < limit)
                }),
            Busy::HostOff,
        )),
        Role::Partner => {
            let harmony = match worker {
                Worker::Member(id) => hh.member(id).map_or(0.0, |m| m.harmony),
                _ => 0.0,
            };
            let (volunteer, refuse) = t.partner_harmony;
            let job_day = !weekend
                && (hh.opening != Some(OpeningChoice::PartnerPartTime)
                    || (weekday.index() as u32) < t.partner_part_time_days);
            check(within(t.work_hours, hour), Busy::OffHours)
                .or(check(
                    harmony >= refuse && (pinned || harmony >= volunteer),
                    Busy::Unwilling,
                ))
                .or(check(
                    !(job_day && within(t.partner_job_hours, hour)),
                    Busy::AtJob,
                ))
        }
        Role::Teen => check(within(t.work_hours, hour), Busy::OffHours)
            .or(check(
                hh.teen_deal_cents.is_some() && !world.ops.teen_absent,
                Busy::NoDeal,
            ))
            .or(check(
                weekend || !within(t.teen_school_hours, hour),
                Busy::AtSchool,
            )),
        Role::Cleaner | Role::Innsitter => {
            let id = match worker {
                Worker::Staff(id) => id,
                _ => return Some(Busy::Unknown),
            };
            let hours = if role == Role::Innsitter {
                t.work_hours
            } else {
                t.staff_hours
            };
            check(!world.ops.absent.contains(&id), Busy::NoShow)
                .or(check(within(hours, hour), Busy::OffHours))
        }
    }
}

/// True if `worker` can work at `now`. `pinned` means the player asked them directly (a
/// partner between 40 and 70 harmony helps only when asked).
pub fn available(world: &World, t: &OpsTuning, worker: Worker, now: Tick, pinned: bool) -> bool {
    busy_reason(world, t, worker, now, pinned).is_none()
}

/// Skill level 1–5 of `worker` for `kind`.
pub fn skill_level(world: &World, t: &OpsTuning, worker: Worker, kind: TaskKind) -> u8 {
    let [partner, cook, teen, entrepreneur, service] = t.helper_skill;
    let level = match role_of(world, worker) {
        Some(Role::Host) => world
            .household
            .host
            .as_ref()
            .map_or(1, |h| h.skill(skill_for(kind))),
        Some(Role::Partner) => {
            if kind == TaskKind::Breakfast && has_trait(world, worker, MemberTrait::Cook) {
                cook
            } else {
                partner
            }
        }
        Some(Role::Teen) => {
            if has_trait(world, worker, MemberTrait::Entrepreneur) {
                entrepreneur
            } else {
                teen
            }
        }
        Some(Role::Cleaner | Role::Innsitter) => match worker {
            Worker::Staff(id) => world
                .ops
                .staff
                .iter()
                .find(|s| s.id == id)
                .map_or(1, |s| s.skill),
            _ => 1,
        },
        None => service,
    };
    level.clamp(1, 5)
}

/// Base minutes of work done per 10-minute tick: each skill level above 1 cuts the time
/// by `skill_time_cut` (8%), and a host under 50 energy slows down.
pub fn work_rate(level: u8, skill_time_cut: f64, energy: Option<f64>, t: &OpsTuning) -> f64 {
    let time_share = (1.0 - skill_time_cut * (level.saturating_sub(1)) as f64).max(0.2);
    let mut rate = sim_core::time::MINUTES_PER_TICK as f64 / time_share;
    if let Some(e) = energy {
        rate *= energy_factor(e, t);
    }
    rate
}

/// Speed multiplier from energy: 1 at or above the threshold, down to 1 − slowdown at 0.
pub fn energy_factor(energy: f64, t: &OpsTuning) -> f64 {
    let (below, slow) = t.energy_slowdown;
    if below <= 0.0 {
        return 1.0;
    }
    1.0 - slow * ((below - energy) / below).clamp(0.0, 1.0)
}

/// Task quality 0–10 from skill: 7.0 at level 1, +0.6 per level.
pub fn skill_quality(level: u8, t: &OpsTuning) -> f64 {
    let (base, per) = t.quality_skill;
    (base + per * (level.saturating_sub(1)) as f64).clamp(0.0, 10.0)
}

/// Mistake chance: 2% plus 0.3% per energy point under 50.
pub fn mistake_chance(energy: f64, t: &OpsTuning) -> f64 {
    let (base, per_point) = t.error_chance;
    sim_core::math::clamp_finite(
        base + per_point * (t.mistake_energy_below - energy).max(0.0),
        0.0,
        1.0,
        base,
    )
}
