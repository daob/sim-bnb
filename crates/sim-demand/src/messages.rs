//! Pre-arrival messages, replies and ticket warnings (GDD "Pre-arrival messaging" and
//! "Warn about big attractions"; work breakdown DEM-2).
//!
//! A guest sends 0–4 messages by chattiness in the first half of the lead time. How the
//! host answers sets a reply tier for the booking, the worst over its messages so far:
//!
//! | Tier | Rule | Cancel rate | Host note at check-in |
//! |---|---|---|---|
//! | Personal | personal reply within 12 h | ×0.6 | +0.3 `FeltLikeFriend` |
//! | Saved | saved reply, or personal after 12 h, within 24 h | ×0.8 | +0.1 `FriendlyHost` |
//! | Slow | reply after 24 h, or none 24 h after the message | ×1.3 | −0.3 `SlowReplies` |
//!
//! A reply within 24 h reveals the wishlist (otherwise it is known at check-in). Once the
//! wishlist is known the host may send a ticket tip; at check-in the guest rolls the
//! miss-out table (5% / 25% / 50% / 15%). The host's minutes for replies and tips are
//! logged as admin work with `HostState::log_work` when the command runs (events from
//! commands are flushed at once, so OPS-1 cannot see them), and `HostMessageWork` tells the UI.

use sim_core::domain::guests::GuestMessage;
use sim_core::domain::guests::{
    Attraction, Booking, BookingStatus, DemandEvent, DemandTuning, MessageTopic, ReplyStyle,
};
use sim_core::domain::household::WorkKind;
use sim_core::domain::stay::FactTag;
use sim_core::ids::BookingId;
use sim_core::narration::{GuestFacts, NarrationCard, Priority};
use sim_core::rng::{chance, range_inclusive};
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{CommandOutcome, Ctx, Date, SimEventKind, StreamId, Tick, World};

/// How well the host has answered a booking's messages so far (worst message wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplyTier {
    /// No message due yet.
    None,
    /// Personal replies within 12 hours.
    Personal,
    /// Saved replies (or personal ones after 12 hours) within 24 hours.
    Saved,
    /// A reply after 24 hours, or no reply 24 hours after a message.
    Slow,
}

/// Ticks from `from` to `to` (0 if `to` is earlier).
fn ticks(from: Tick, to: Tick) -> u64 {
    to.0.saturating_sub(from.0)
}

fn hours_in_ticks(h: u32) -> u64 {
    h as u64 * TICKS_PER_HOUR as u64
}

/// The reply tier of `b` at `now`, from the messages that have arrived.
pub fn reply_tier(b: &Booking, now: Tick, t: &DemandTuning) -> ReplyTier {
    let slow = hours_in_ticks(t.reply_slow_hours);
    let personal = hours_in_ticks(t.reply_personal_hours);
    b.messages
        .iter()
        .filter(|m| m.at <= now)
        .map(|m| match m.reply {
            Some((_, at)) if ticks(m.at, at) > slow => ReplyTier::Slow,
            Some((ReplyStyle::Personal, at)) if ticks(m.at, at) <= personal => ReplyTier::Personal,
            Some(_) => ReplyTier::Saved,
            None if ticks(m.at, now) > slow => ReplyTier::Slow,
            None => ReplyTier::None,
        })
        .max()
        .unwrap_or(ReplyTier::None)
}

/// Cancel-rate multiplier for a reply tier.
pub fn cancel_mult(tier: ReplyTier, t: &DemandTuning) -> f64 {
    match tier {
        ReplyTier::None => 1.0,
        ReplyTier::Personal => t.reply_cancel_mult[0],
        ReplyTier::Saved => t.reply_cancel_mult[1],
        ReplyTier::Slow => t.reply_cancel_mult[2],
    }
}

/// Host stay note at check-in for a reply tier.
pub fn host_note(tier: ReplyTier, t: &DemandTuning) -> Option<(FactTag, f64)> {
    match tier {
        ReplyTier::None => None,
        ReplyTier::Personal => Some((FactTag::FeltLikeFriend, t.reply_host_delta[0])),
        ReplyTier::Saved => Some((FactTag::FriendlyHost, t.reply_host_delta[1])),
        ReplyTier::Slow => Some((FactTag::SlowReplies, t.reply_host_delta[2])),
    }
}

/// A scheduled message arrives: store it, ask the narrator for its text.
pub fn deliver(world: &mut World, ctx: &mut Ctx, id: BookingId, topic: MessageTopic) {
    let now = world.now();
    let Some(guest) = world
        .demand
        .bookings
        .get(&id)
        .and_then(|b| world.demand.guests.get(&b.guest))
    else {
        return;
    };
    let card = NarrationCard::GuestMessage {
        guest: GuestFacts {
            guest: guest.id,
            first_name: guest.first_name.clone(),
            archetype: guest.archetype,
            lang: guest.lang,
            party: guest.party,
            wishlist: guest.wishlist.clone(),
        },
        topic,
    };
    let due = Tick(now.0 + TICKS_PER_HOUR as u64);
    let text = world.request_narration(card, Priority::Soon, due);
    if let Some(b) = world.demand.bookings.get_mut(&id) {
        b.messages.push(GuestMessage {
            at: now,
            topic,
            reply: None,
            narration: Some(text),
        });
    }
    ctx.emit(SimEventKind::Demand(DemandEvent::MessageReceived(id)));
}

/// Finished stays (for the saved-replies unlock).
pub fn completed_stays(world: &World) -> u32 {
    world
        .demand
        .bookings
        .values()
        .filter(|b| b.status == BookingStatus::CheckedOut)
        .count() as u32
}

/// `DemandCommand::ReplyToMessage`: answer the oldest unanswered message.
pub fn reply(world: &mut World, ctx: &mut Ctx, id: BookingId, style: ReplyStyle) -> CommandOutcome {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let now = world.now();
    if style == ReplyStyle::Saved && completed_stays(world) < t.saved_replies_after_stays {
        return CommandOutcome::Rejected("saved_replies_locked".into());
    }
    let Some(b) = world.demand.bookings.get_mut(&id) else {
        return CommandOutcome::Rejected("unknown_booking".into());
    };
    if !matches!(
        b.status,
        BookingStatus::Confirmed | BookingStatus::CheckedIn
    ) {
        return CommandOutcome::Rejected("booking_not_live".into());
    }
    let Some(m) = b.messages.iter_mut().find(|m| m.reply.is_none()) else {
        return CommandOutcome::Rejected("no_message".into());
    };
    m.reply = Some((style, now));
    let in_time = ticks(m.at, now) <= hours_in_ticks(t.reply_slow_hours);
    let guest = b.guest;
    if in_time && let Some(g) = world.demand.guests.get_mut(&guest) {
        g.wishlist_known = true;
    }
    let minutes = match style {
        ReplyStyle::Personal => {
            let (lo, hi) = t.reply_minutes_personal;
            range_inclusive(world.rng.stream(StreamId::Demand), lo as i64, hi as i64) as u32
        }
        ReplyStyle::Saved => t.reply_minutes_saved,
    };
    host_work(world, ctx, id, minutes);
    CommandOutcome::Applied
}

/// `DemandCommand::SendTicketWarning`: the "book your tickets early" tip (2 minutes).
pub fn ticket_warning(world: &mut World, ctx: &mut Ctx, id: BookingId) -> CommandOutcome {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let today = world.today();
    let Some(b) = world.demand.bookings.get(&id) else {
        return CommandOutcome::Rejected("unknown_booking".into());
    };
    if b.status != BookingStatus::Confirmed {
        return CommandOutcome::Rejected("booking_not_upcoming".into());
    }
    if b.ticket_warning.is_some() {
        return CommandOutcome::Rejected("already_warned".into());
    }
    let Some(g) = world.demand.guests.get(&b.guest) else {
        return CommandOutcome::Rejected("unknown_guest".into());
    };
    if !g.wishlist_known {
        return CommandOutcome::Rejected("wishlist_unknown".into());
    }
    if !g.wishlist.iter().any(|a| t.ticket_attractions.contains(a)) {
        return CommandOutcome::Rejected("no_ticketed_attraction".into());
    }
    if let Some(b) = world.demand.bookings.get_mut(&id) {
        b.ticket_warning = Some(today);
    }
    host_work(world, ctx, id, t.ticket_warning_minutes);
    CommandOutcome::Applied
}

/// Log the host's minutes for a reply or tip as admin work, and tell the UI.
fn host_work(world: &mut World, ctx: &mut Ctx, id: BookingId, minutes: u32) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    if let Some(h) = world.household.host.as_mut() {
        h.log_work(minutes, WorkKind::Admin, &tuning.household);
    }
    ctx.emit(SimEventKind::Demand(DemandEvent::HostMessageWork {
        booking: id,
        minutes,
    }));
}

/// True if `date` is in peak ticket season (windows may wrap over the new year).
pub fn in_ticket_peak(t: &DemandTuning, date: Date) -> bool {
    let md = (date.month, date.day);
    t.ticket_peak_windows.iter().any(|&(a, b)| {
        if a <= b {
            md >= a && md <= b
        } else {
            md >= a || md <= b
        }
    })
}

/// A stay note: tag and score effect.
pub type Note = (FactTag, f64);

/// Miss-out chance from the GDD table, and the score effect if the guest gets in or not:
/// `(p_miss, note if they get in, note if they miss)`.
pub fn ticket_outcome(
    t: &DemandTuning,
    warned_days_before: Option<i64>,
    peak: bool,
) -> (f64, Option<Note>, Option<Note>) {
    match warned_days_before {
        Some(d) if d >= t.ticket_early_days as i64 => (
            t.ticket_miss[0],
            Some((FactTag::TicketTip, t.ticket_tip_delta)),
            None,
        ),
        Some(_) => (t.ticket_miss[1], None, None),
        None => {
            let p = if peak {
                t.ticket_miss[2]
            } else {
                t.ticket_miss[3]
            };
            (
                p,
                None,
                Some((FactTag::MissedAttraction, t.missed_attraction_delta)),
            )
        }
    }
}

/// The local-tip delight for a guest whose wishlist the host learned before arrival
/// (GDD "Why they come": a wish the guest fulfils with the host's help adds a delight, and
/// good tips raise Location). A Keukenhof wish in season gets the Keukenhof tip; any other
/// wishlist a general local tip. `None` for an empty wishlist.
pub fn local_tip(t: &DemandTuning, wishlist: &[Attraction], arrival: Date) -> Option<Note> {
    if wishlist.contains(&Attraction::Keukenhof) && crate::guests::in_keukenhof_season(t, arrival) {
        Some((FactTag::KeukenhofTip, t.local_tip_delta))
    } else if wishlist.is_empty() {
        None
    } else {
        Some((FactTag::GreatTip, t.local_tip_delta))
    }
}

/// Add check-in notes to stays that STY-1 has opened: `CheckInWait` for a fallback
/// check-in, the reply tier's Host note, a local tip when the wishlist was known before
/// arrival (personal or saved replies), and the ticket outcome. Notes wait until the stay
/// record exists (Stay runs after Demand in a tick); a booking that leaves first is dropped.
pub fn apply_due_notes(world: &mut World, ctx: &mut Ctx) {
    let due: Vec<BookingId> = world.demand.notes_due.iter().copied().collect();
    for id in due {
        let live = world
            .demand
            .bookings
            .get(&id)
            .is_some_and(|b| b.status == BookingStatus::CheckedIn);
        if !live {
            world.demand.notes_due.remove(&id);
        } else if world.stay.open.contains_key(&id) {
            world.demand.notes_due.remove(&id);
            checkin_notes(world, ctx, id);
        }
    }
}

fn checkin_notes(world: &mut World, ctx: &mut Ctx, id: BookingId) {
    let tuning: &sim_core::Tuning = ctx.tuning;
    let t = &tuning.demand;
    let now = world.now();
    let Some(b) = world.demand.bookings.get(&id) else {
        return;
    };
    let fallback = world
        .demand
        .plans
        .get(&id)
        .and_then(|p| p.fallback)
        .unwrap_or(false);
    let mut notes = Vec::new();
    if fallback {
        notes.push((FactTag::CheckInWait, t.checkin_wait_delta));
    }
    let tier = reply_tier(b, now, t);
    notes.extend(host_note(tier, t));
    let guest = world.demand.guests.get(&b.guest);
    if matches!(tier, ReplyTier::Personal | ReplyTier::Saved)
        && let Some(g) = guest
    {
        notes.extend(local_tip(t, &g.wishlist, world.clock.date_of(b.arrival)));
    }
    let ticketed =
        guest.is_some_and(|g| g.wishlist.iter().any(|a| t.ticket_attractions.contains(a)));
    let mut missed = false;
    if ticketed {
        let peak = in_ticket_peak(t, world.clock.date_of(b.arrival));
        let warned = b.ticket_warning.map(|d| d.days_until(b.arrival));
        let (p, got_in, miss) = ticket_outcome(t, warned, peak);
        missed = chance(world.rng.stream(StreamId::Demand), p);
        notes.extend(if missed { miss } else { got_in });
    }
    for (tag, delta) in notes {
        world.stay.note(id, tag, delta);
    }
    if let Some(p) = world.demand.plans.get_mut(&id) {
        p.notes_done = true;
    }
    if missed {
        ctx.emit(SimEventKind::Demand(DemandEvent::MissedAttraction(id)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::message_count;
    use sim_core::Day;
    use sim_core::domain::guests::{CancellationPolicy, Channel};
    use sim_core::ids::{GuestId, RequestId, RoomId};

    fn booking(messages: Vec<GuestMessage>) -> Booking {
        Booking {
            id: BookingId(1),
            request: RequestId(1),
            guest: GuestId(1),
            room: RoomId(1),
            arrival: Day(30),
            nights: 1,
            party: 2,
            channel: Channel::PlatformA,
            prices: vec![],
            extras: sim_core::Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status: BookingStatus::Confirmed,
            messages,
            ticket_warning: None,
            review_asked: false,
        }
    }

    fn msg(at_h: u64, reply: Option<(ReplyStyle, u64)>) -> GuestMessage {
        let h = TICKS_PER_HOUR as u64;
        GuestMessage {
            at: Tick(at_h * h),
            topic: MessageTopic::Plans,
            reply: reply.map(|(s, r)| (s, Tick(r * h))),
            narration: None,
        }
    }

    #[test]
    fn reply_tiers_follow_the_gdd_table() {
        let t = DemandTuning::default();
        let now = Tick(1000 * TICKS_PER_HOUR as u64);
        let tier = |m: Vec<GuestMessage>| reply_tier(&booking(m), now, &t);
        assert_eq!(tier(vec![]), ReplyTier::None);
        assert_eq!(
            tier(vec![msg(0, Some((ReplyStyle::Personal, 12)))]),
            ReplyTier::Personal
        );
        assert_eq!(
            tier(vec![msg(0, Some((ReplyStyle::Personal, 13)))]),
            ReplyTier::Saved
        );
        assert_eq!(
            tier(vec![msg(0, Some((ReplyStyle::Saved, 1)))]),
            ReplyTier::Saved
        );
        assert_eq!(
            tier(vec![msg(0, Some((ReplyStyle::Personal, 25)))]),
            ReplyTier::Slow
        );
        // Unanswered: pending for 24 hours, then slow.
        assert_eq!(tier(vec![msg(980, None)]), ReplyTier::None);
        assert_eq!(tier(vec![msg(900, None)]), ReplyTier::Slow);
        // The worst message wins; messages from the future do not count.
        let mixed = vec![
            msg(0, Some((ReplyStyle::Personal, 1))),
            msg(10, Some((ReplyStyle::Saved, 11))),
            msg(2000, None),
        ];
        assert_eq!(tier(mixed), ReplyTier::Saved);
        assert_eq!(cancel_mult(ReplyTier::Personal, &t), 0.6);
        assert_eq!(cancel_mult(ReplyTier::Saved, &t), 0.8);
        assert_eq!(cancel_mult(ReplyTier::Slow, &t), 1.3);
        assert_eq!(cancel_mult(ReplyTier::None, &t), 1.0);
        assert_eq!(
            host_note(ReplyTier::Personal, &t),
            Some((FactTag::FeltLikeFriend, 0.3))
        );
        assert_eq!(
            host_note(ReplyTier::Slow, &t),
            Some((FactTag::SlowReplies, -0.3))
        );
    }

    #[test]
    fn local_tip_for_a_known_wishlist() {
        let t = DemandTuning::default();
        let april = Date::new(2027, 4, 10);
        let june = Date::new(2027, 6, 10);
        let tip = |w: &[Attraction], d| local_tip(&t, w, d);
        assert_eq!(tip(&[], april), None);
        assert_eq!(
            tip(&[Attraction::CentreCanals, Attraction::Keukenhof], april),
            Some((FactTag::KeukenhofTip, 0.3))
        );
        // Out of season the Keukenhof wish gets the general tip.
        assert_eq!(
            tip(&[Attraction::Keukenhof], june),
            Some((FactTag::GreatTip, 0.3))
        );
        assert_eq!(
            tip(&[Attraction::DiemerparkMuiden], june),
            Some((FactTag::GreatTip, 0.3))
        );
    }

    #[test]
    fn ticket_table() {
        let t = DemandTuning::default();
        assert_eq!(
            ticket_outcome(&t, Some(28), true),
            (0.05, Some((FactTag::TicketTip, 0.2)), None)
        );
        assert_eq!(ticket_outcome(&t, Some(27), true), (0.25, None, None));
        let miss = Some((FactTag::MissedAttraction, -0.5));
        assert_eq!(ticket_outcome(&t, None, true), (0.5, None, miss));
        assert_eq!(ticket_outcome(&t, None, false), (0.15, None, miss));
    }

    #[test]
    fn peak_windows_wrap_over_new_year() {
        let t = DemandTuning::default();
        assert!(in_ticket_peak(&t, Date::new(2027, 4, 20)));
        assert!(in_ticket_peak(&t, Date::new(2027, 7, 1)));
        assert!(in_ticket_peak(&t, Date::new(2027, 12, 28)));
        assert!(in_ticket_peak(&t, Date::new(2028, 1, 3)));
        assert!(!in_ticket_peak(&t, Date::new(2027, 10, 18)));
        assert!(!in_ticket_peak(&t, Date::new(2027, 6, 10)));
    }

    #[test]
    fn message_count_by_chattiness() {
        let t = DemandTuning::default();
        assert_eq!(message_count(&t, 0.0), 0);
        assert_eq!(message_count(&t, 0.5), 2);
        assert_eq!(message_count(&t, 0.99), 4);
        assert_eq!(message_count(&t, 1.0), 4);
        assert_eq!(message_count(&t, f64::NAN), 0);
    }
}
