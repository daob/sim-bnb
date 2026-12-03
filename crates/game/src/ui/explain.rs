//! Explanations for feed lines: why something happened, what it does to the game, and what
//! the player can do about it. The feed shows one short line per event; clicking the line
//! opens the explanation from [`explain`].
//!
//! The words follow the simulation rules in the feature crates, so when a rule changes,
//! change its explanation here too. Numbers come from [`Tuning`] where that is easy.

use super::labels;
use sim_core::domain::calendar::CalendarEvent as C;
use sim_core::domain::events::EventsEvent as E;
use sim_core::domain::guests::DemandEvent as D;
use sim_core::domain::house::HouseEvent as H;
use sim_core::domain::household::HouseholdEvent as F;
use sim_core::domain::ops::{OpsEvent as O, TaskKind, Worker};
use sim_core::domain::progress::{FailState, ProgressEvent as P};
use sim_core::domain::rules::RulesEvent as R;
use sim_core::domain::stay::StayEvent as S;
use sim_core::ids::TaskId;
use sim_core::{SimEventKind, Tuning, World};
use sim_ops::workers::{Role, mistake_chance, role_of};

/// Why an event happened, what it does, and what the player can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    /// The cause.
    pub why: String,
    /// The consequence for the game.
    pub effect: String,
    /// What the player can do now or next time. Empty when there is nothing to do.
    pub fix: String,
}

fn ex(why: impl Into<String>, effect: impl Into<String>, fix: impl Into<String>) -> Explanation {
    Explanation {
        why: why.into(),
        effect: effect.into(),
        fix: fix.into(),
    }
}

/// Who did a task, in words.
fn worker_name(w: &World, worker: Worker) -> String {
    match worker {
        Worker::Member(id) => match role_of(w, worker) {
            Some(Role::Host) => "You".into(),
            _ => w
                .household
                .member(id)
                .map_or_else(|| "A family member".into(), |m| m.name.clone()),
        },
        Worker::Staff(id) => w
            .ops
            .staff
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| "A helper".into(), |s| s.name.clone()),
        Worker::Service => "An outside service".into(),
    }
}

fn task_kind(w: &World, id: TaskId) -> Option<TaskKind> {
    w.ops.tasks.get(&id).map(|t| t.kind)
}

/// What a worse task result does to guests, by task kind.
fn quality_effect(kind: Option<TaskKind>) -> &'static str {
    match kind {
        Some(TaskKind::Breakfast) => {
            "Every guest at that breakfast scores it lower, and breakfast is part of their \
             review. On a guest's last morning it counts extra."
        }
        Some(TaskKind::BreakfastChat | TaskKind::Messages | TaskKind::CheckIn) => {
            "The guest scores you lower as a host, which shows up in their review."
        }
        Some(TaskKind::Turnover | TaskKind::MidStayRefresh) => {
            "The room is less clean, and the guests who sleep there score cleanliness lower \
             in their review."
        }
        _ => "The task was done less well than it could have been.",
    }
}

/// The explanation for an event, or `None` when the line says it all.
pub fn explain(w: &World, t: &Tuning, kind: &SimEventKind) -> Option<Explanation> {
    let hh = &t.household;
    let e = match kind {
        SimEventKind::Ops(o) => match o {
            O::Mistake {
                task,
                worker,
                energy,
            } => {
                let who = worker_name(w, *worker);
                let base = t.ops.error_chance.0 * 100.0;
                let below = t.ops.mistake_energy_below;
                let why = match energy {
                    Some(e) if *e < below => format!(
                        "Anyone can slip up: every finished task has a {base:.0}% chance of a \
                         mistake. Tiredness raises it. You were at {e:.0} energy, under \
                         {below:.0}, so your chance was {:.0}%.",
                        mistake_chance(*e, &t.ops) * 100.0
                    ),
                    Some(e) => format!(
                        "Bad luck. Every finished task has a {base:.0}% chance of a mistake. \
                         You were rested ({e:.0} energy), so the chance was as low as it gets."
                    ),
                    None => format!(
                        "Bad luck. {who} did this task, and every finished task has a \
                         {base:.0}% chance of a mistake."
                    ),
                };
                let fix = match energy {
                    Some(e) if *e < below => format!(
                        "Keep your energy above {below:.0}. Sleep restores it overnight, but \
                         late check-ins cut your sleep. Plan a day off in Family, or hand \
                         tasks to family or paid help in Tasks."
                    ),
                    Some(_) => "Nothing you could have done. Rested hosts rarely slip up.".into(),
                    None => "Nothing you could have done. Higher-skilled help does better work \
                             overall, but a small mistake chance always remains."
                        .into(),
                };
                ex(
                    why,
                    format!(
                        "The task lost {:.0} quality points (of 10). {}",
                        t.ops.mistake_penalty,
                        quality_effect(task_kind(w, *task))
                    ),
                    fix,
                )
            }
            O::TaskOverdue(id) => ex(
                "Nobody finished this task before its deadline. Either nobody was free to do \
                 it, or the person doing it was too slow (low energy slows the host down).",
                format!(
                    "Late work loses {:.1} quality points, and each overdue task adds {:.0} to \
                     your stress. {}",
                    t.ops.late_penalty,
                    hh.stress_per_overdue,
                    quality_effect(task_kind(w, *id))
                ),
                "Open Tasks and assign it now. If tasks pile up often, hire help or take fewer \
                 bookings on busy days.",
            ),
            O::StockOut(k) if k == "linen" => ex(
                "A room had to be made up, but there were no clean linen sets. Dirty sets \
                 only come back after laundry is done.",
                format!(
                    "The room was made up badly: {:.0} quality points lost, so the next guests \
                     score cleanliness lower.",
                    t.ops.stockout_penalty
                ),
                "Make sure the laundry task gets done between turnovers, or switch on the \
                 laundry service under \"Help, menu and supplies\" in Tasks.",
            ),
            O::StockOut(_) => ex(
                "Breakfast started without enough food for every guest. Food is bought by the \
                 shopping task and keeps a few days.",
                format!(
                    "Breakfast lost {:.0} quality points, so every guest at the table scores \
                     breakfast lower.",
                    t.ops.stockout_penalty
                ),
                "Make sure someone does the shopping task before a busy morning, or switch on \
                 grocery delivery under \"Help, menu and supplies\" in Tasks.",
            ),
            O::NoShowStaff(_) => ex(
                "Paid help is not perfectly reliable. Each helper has a daily chance to stay \
                 away, shown as their reliability when you hire them.",
                "Their tasks go back to whoever else is free today, often you.",
                "Check today's board in Tasks. Hiring a more reliable helper, or a second one, \
                 lowers the risk.",
            ),
            O::Uncovered(_) => ex(
                "You are out today (a day off or burnout), and only you can do this task.",
                "If nobody does it, it is missed and the guest notices.",
                "Hire an innsitter in Tasks: they can do check-ins and breakfast while you \
                 are out.",
            ),
            O::TaskCreated(_) | O::TaskDone { .. } | O::CheckedIn(_) => return None,
        },
        SimEventKind::Household(f) => match f {
            F::StressWarning => ex(
                format!(
                    "Your stress passed {:.0}. Stress rises with overdue tasks, working while \
                     tired and incidents, and falls a little each night.",
                    hh.stress_warning.0
                ),
                format!(
                    "If your stress stays at {:.0} or more for {} days in a row, you burn out \
                     and are out for {}–{} days.",
                    hh.burnout_threshold.0,
                    hh.burnout_threshold.1,
                    hh.burnout_days.0,
                    hh.burnout_days.1
                ),
                format!(
                    "Plan a day off in Family (−{:.0} stress), spend family time, and hand \
                     tasks to helpers in Tasks.",
                    hh.stress_day_off
                ),
            ),
            F::Burnout { .. } => ex(
                format!(
                    "Your stress stayed at {:.0} or more for {} days in a row.",
                    hh.burnout_threshold.0, hh.burnout_threshold.1
                ),
                "You cannot work until you recover. Tasks only you can do will be missed, and \
                 repeated burnouts can end in doctor's orders that close the B&B.",
                "Hire an innsitter in Tasks to keep guests looked after, and close rooms in \
                 Prices & calendar. Next time, act on the stress warning with a day off.",
            ),
            F::FamilyCrisis => ex(
                "The household's harmony fell very low. Guests cost the family privacy, sleep \
                 and attention, and B&B work takes time away from them.",
                "A family crisis card follows. If harmony stays this low, the family may \
                 close the B&B.",
                "Open Family: plan family time, set quiet hours, and take fewer guests for a \
                 while.",
            ),
            F::HarmonyBand { band, .. } if *band < 40 => ex(
                "This family member's needs (sleep, privacy, attention and more) have been \
                 low for a while, and harmony follows them.",
                "Low harmony across the family can lead to a crisis, and in the end to the \
                 family closing the B&B.",
                "Open Family to see which need is low, then plan family time or quiet hours.",
            ),
            F::HarmonyBand { .. } | F::SkillUp(..) => return None,
        },
        SimEventKind::Demand(d) => match d {
            D::RequestExpired(_) => ex(
                format!(
                    "Booking requests wait {} hours for an answer. Nobody accepted or declined \
                     this one in time.",
                    t.demand.request_ttl_hours
                ),
                "The guest booked elsewhere. You lost the booking.",
                "Answer requests in the Inbox soon after they arrive.",
            ),
            D::CounterRejected(_) => ex(
                "Your counter-offer was above what this guest was willing to pay.",
                "The request is gone.",
                "Counter closer to the price they asked for, or lower your prices in Prices \
                 & calendar.",
            ),
            D::BookingCancelled { late, .. } => ex(
                "Some guests cancel. The chance depends on your cancellation policy, and goes \
                 down when you answer their messages quickly and personally.",
                if *late {
                    "It was inside the late-cancel window, so you keep part of the payment \
                     under your policy."
                } else {
                    "The room is free again for these nights."
                },
                "Answer guest messages within 12 hours. A stricter cancellation policy in \
                 Prices & calendar cuts cancellations but scares off some guests.",
            ),
            D::NoShow(_) => ex(
                format!(
                    "About {:.0}% of guests never turn up. It is pure chance.",
                    t.demand.no_show_rate * 100.0
                ),
                "The first night is still charged to their card.",
                "",
            ),
            D::DoubleBooking { .. } => ex(
                "You are listed on more than one channel without a channel manager, so two \
                 channels sold the same room.",
                "The guest was moved to another room, or the booking was cancelled if none \
                 was free. Host cancellations hurt your standing with the platform.",
                "Switch on a channel manager in Prices & calendar, or list on fewer \
                 channels.",
            ),
            D::BookingMoved { .. } => ex(
                "Their room could not be used (closed for repairs, or double booked), so they \
                 were moved to a free room.",
                "The guest may like the new room less.",
                "Keep house systems maintained in House so rooms do not close.",
            ),
            D::HostCancelled { .. } => ex(
                "There was no room for this guest (a closed room or a double booking).",
                "The guest is gone, and a host cancellation hurts your reputation.",
                "Maintain house systems in House, and use a channel manager (Prices & \
                 calendar) when on several channels.",
            ),
            D::LateCheckIn(_) => ex(
                "Nobody was free to check the guest in when they arrived, so they waited at \
                 the door.",
                "The guest scores you lower as a host, the night register has a gap, and late \
                 nights cut your sleep.",
                "Keep someone free in the arrival window (afternoon to evening), or hire an \
                 innsitter in Tasks.",
            ),
            D::NoiseComplaint(_) => ex(
                "A noisy guest kept the neighbours awake. Party guests are noisier, and more \
                 so on event nights.",
                "The neighbours' goodwill drops and a complaint is on file. Too many \
                 complaints draw the attention of the city.",
                "Buy soundproofing for guest rooms in House, and decline requests from \
                 party groups on busy nights.",
            ),
            D::MissedAttraction(_) => ex(
                "The guest wanted a ticketed attraction, but it was sold out.",
                "The guest is a little less happy with the stay.",
                "Send the guest a ticket tip well before arrival when they want an \
                 attraction, especially in peak season.",
            ),
            _ => return None,
        },
        SimEventKind::House(h) => match h {
            H::SystemWorn(_) => ex(
                "Every house system wears a little each day.",
                "A worn system breaks down much more often.",
                "Maintain it in House before it breaks. Maintenance is far cheaper than \
                 repair.",
            ),
            H::SystemFailed(_) => ex(
                "House systems can break down any day. The more worn they are, the more \
                 likely.",
                "Guests notice, and a plumbing failure closes a room for a few days.",
                "Repair or replace it in House. Maintain systems before they get worn.",
            ),
            H::RoomClosed { .. } => ex(
                "A plumbing failure caused a leak in this room.",
                "No guests can stay there until it reopens. Guests booked in it are moved or \
                 cancelled.",
                "Repair the plumbing in House, and keep it maintained.",
            ),
            H::AreaCapExceeded => ex(
                "The B&B part of the house is bigger than the floor area the rules allow.",
                "An inspection would count this as a violation.",
                "Change a room's role in House until you are under the cap.",
            ),
            _ => return None,
        },
        SimEventKind::Rules(r) => match r {
            R::InspectionDone { violations, .. } if !violations.is_empty() => ex(
                "The inspector found rules you were breaking.",
                "You pay the fine. Serious violations count toward losing your permit.",
                "Open Permits to see what each rule needs.",
            ),
            R::ComplaintOpened(_) => ex(
                "A neighbour was bothered by your B&B.",
                "Neighbour goodwill drops. Too many complaints can bring an inspection.",
                "Soundproof guest rooms in House, and be careful with noisy party groups.",
            ),
            R::KorWarning | R::KorEnded => ex(
                "Small businesses under a yearly turnover limit can skip VAT (the KOR). Your \
                 turnover this year is near or over that limit.",
                "Once over it, you charge VAT on your rooms from then on.",
                "Raise prices a little to cover the VAT, or keep turnover under the limit.",
            ),
            R::BankMeeting => ex(
                "Your account went too far into overdraft, or stayed overdrawn too long.",
                "Several bank meetings while overdrawn lead to bankruptcy.",
                "Open Money: cut costs, raise prices, or take more bookings to get back above \
                 zero.",
            ),
            R::Delisted(_) => ex(
                "You were listed on a platform without a registration number, and the grace \
                 period ran out.",
                "The platform took your listing down. No new bookings come from it.",
                "Get a registration number in Permits, then list again.",
            ),
            R::UnpermittedStay(_) => ex(
                "A guest stayed while you had no permit.",
                "It counts as a violation if the city finds out.",
                "Apply for a permit in Permits.",
            ),
            R::PermitWithdrawn => ex(
                "Too many serious violations.",
                "You may not take guests. You can appeal once.",
                "",
            ),
            _ => return None,
        },
        SimEventKind::Progress(p) => match p {
            P::Warning { fail, .. } | P::Failed(fail) => {
                let (why, fix) = match fail {
                    FailState::Bankruptcy => (
                        "Your money is in trouble: deep in overdraft, or overdrawn after a \
                         bank meeting.",
                        "Open Money and get back above zero.",
                    ),
                    FailState::PermitWithdrawn => (
                        "You are one serious violation away from losing your permit, or have \
                         lost it.",
                        "Open Permits and fix the rules you are breaking.",
                    ),
                    FailState::FamilyClosed => (
                        "The household's harmony is very low.",
                        "Open Family: plan family time and take fewer guests for a while.",
                    ),
                    FailState::DoctorsOrders => (
                        "You burned out, and more burnouts soon would make the doctor close \
                         the B&B.",
                        "Keep stress down with days off and help in Tasks.",
                    ),
                };
                ex(
                    why,
                    format!(
                        "If nothing changes, {} can happen from the date shown.",
                        labels::fail(*fail)
                    ),
                    fix,
                )
            }
            P::DoctorsOrders { .. } => ex(
                "Too many burnouts in a short time.",
                "The B&B is closed until the date shown.",
                "Next time, act on stress warnings early.",
            ),
            _ => return None,
        },
        SimEventKind::Stay(S::ReviewPublished(id)) => {
            let r = w.stay.reviews.iter().find(|r| r.id == *id)?;
            if r.score >= 8.5 {
                return None;
            }
            ex(
                "A review sums up the stay: room, cleanliness, breakfast, you as a host, and \
                 anything that went wrong.",
                "Your rating moves toward the new score, which changes how many guests find \
                 and book you.",
                "Open Reviews to see what this guest liked and did not like, and reply.",
            )
        }
        SimEventKind::Events(E::CardResolved { risk_hit: true, .. }) => ex(
            "You took a risky option on an event card, and the risk came true.",
            "The bad outcome of that option applies.",
            "",
        ),
        SimEventKind::Calendar(C::HeatwaveStarted) => ex(
            "A spell of very hot weather.",
            "Guests in rooms without air conditioning score the room lower while it lasts.",
            "Buy air conditioning for guest rooms in House.",
        ),
        _ => return None,
    };
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::ids::{MemberId, StaffId};
    use sim_core::{NewGameConfig, Tuning};

    #[test]
    fn a_tired_host_mistake_says_energy_and_chance() {
        let t = Tuning::default();
        let w = World::new(NewGameConfig::default(), &t);
        let host = w.household.members.first().map_or(MemberId(0), |m| m.id);
        let k = SimEventKind::Ops(O::Mistake {
            task: TaskId(1),
            worker: Worker::Member(host),
            energy: Some(20.0),
        });
        let e = explain(&w, &t, &k).expect("explained");
        assert!(e.why.contains("20 energy"), "{}", e.why);
        assert!(e.why.contains("11%"), "{}", e.why);
        assert!(e.fix.contains("energy"), "{}", e.fix);
    }

    #[test]
    fn a_helper_mistake_is_bad_luck() {
        let t = Tuning::default();
        let w = World::new(NewGameConfig::default(), &t);
        let k = SimEventKind::Ops(O::Mistake {
            task: TaskId(1),
            worker: Worker::Staff(StaffId(9)),
            energy: None,
        });
        let e = explain(&w, &t, &k).expect("explained");
        assert!(e.why.starts_with("Bad luck"), "{}", e.why);
    }

    #[test]
    fn warnings_have_a_cause_and_a_fix() {
        let t = Tuning::default();
        let w = World::new(NewGameConfig::default(), &t);
        for k in [
            SimEventKind::Household(F::StressWarning),
            SimEventKind::Ops(O::StockOut("linen".into())),
            SimEventKind::Demand(D::LateCheckIn(sim_core::ids::BookingId(1))),
        ] {
            let e = explain(&w, &t, &k).expect("explained");
            assert!(!e.why.is_empty() && !e.effect.is_empty() && !e.fix.is_empty());
        }
    }
}
