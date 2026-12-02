//! Campaign progression, Life score and fail states. Owner: `sim-engine` (progress module,
//! ticket PRG-1). GDD: "Progression, goals and endings", "Family and household"
//! (Thresholds), "Economy" (Cash and failure).
//!
//! Read-only API for other crates (UI, bots, balance report):
//!
//! * [`ProgressState::life_score`]: the Life score total, 0–100, updated every day end.
//! * [`ProgressState::life`]: its five parts ([`LifeScore`]), each 0–100.
//! * [`ProgressState::chapter`] and [`ProgressState::goals`]: the current chapter's goals.
//! * [`ProgressState::warnings`]: active fail-state warnings with the earliest day each
//!   fail state can hit.
//! * [`ProgressState::ended`] / [`ProgressState::game_over`]: the fail state that ended the
//!   campaign, if any; [`ProgressState::ending`]: the ending once the campaign is finished.
//! * [`ProgressState::closed_on`]: true while a doctor's-orders closure is in force.

use crate::ids::GuestId;
use crate::money::Cents;
use crate::time::Day;
use serde::{Deserialize, Serialize};

/// Campaign chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Chapter {
    /// Months 1–3.
    SpareRoom,
    /// To the end of summer.
    FirstSeason,
    /// End of year one.
    KorDecision,
    /// Year two.
    SecondRoom,
    /// Year three.
    HomeThatWorks,
    /// Campaign over.
    Finished,
}

impl Chapter {
    /// The chapter after this one (`Finished` stays `Finished`).
    pub fn next(self) -> Chapter {
        match self {
            Chapter::SpareRoom => Chapter::FirstSeason,
            Chapter::FirstSeason => Chapter::KorDecision,
            Chapter::KorDecision => Chapter::SecondRoom,
            Chapter::SecondRoom => Chapter::HomeThatWorks,
            Chapter::HomeThatWorks | Chapter::Finished => Chapter::Finished,
        }
    }

    /// Index 0–4 of a playable chapter (5 for `Finished`).
    pub fn index(self) -> usize {
        self as usize
    }

    /// Player-facing key, e.g. `"spare_room"`.
    pub fn key(self) -> &'static str {
        match self {
            Chapter::SpareRoom => "spare_room",
            Chapter::FirstSeason => "first_season",
            Chapter::KorDecision => "kor_decision",
            Chapter::SecondRoom => "second_room",
            Chapter::HomeThatWorks => "home_that_works",
            Chapter::Finished => "finished",
        }
    }
}

/// The five Life-score parts, each 0–100 (GDD "Life score").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LifeScore {
    /// Net-worth growth vs the no-B&B baseline (50 = same as without the B&B).
    pub money: f64,
    /// Weighted household harmony.
    pub family: f64,
    /// Rating (weighted by how many reviews back it) and repeat guests.
    pub reputation: f64,
    /// Neighbour goodwill and municipality attitude.
    pub community: f64,
    /// Clean record: 100 minus fading penalties for violations and a withdrawn permit.
    pub compliance: f64,
}

impl LifeScore {
    /// L = 0.30 money + 0.30 family + 0.20 reputation + 0.10 community + 0.10 compliance.
    pub fn total(&self) -> f64 {
        0.30 * self.money
            + 0.30 * self.family
            + 0.20 * self.reputation
            + 0.10 * self.community
            + 0.10 * self.compliance
    }

    /// Parts rounded to whole points, in the order of the formula (for narration cards).
    pub fn parts_u8(&self) -> [u8; 5] {
        [
            self.money,
            self.family,
            self.reputation,
            self.community,
            self.compliance,
        ]
        .map(|p| crate::math::clamp_finite(p, 0.0, 100.0, 0.0).round() as u8)
    }
}

/// Fail states (each warned at least two weeks ahead).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FailState {
    /// Bank meeting failed twice in 6 months.
    Bankruptcy,
    /// Third serious violation (and the one appeal lost or used).
    PermitWithdrawn,
    /// Harmony under 10 for 14 days.
    FamilyClosed,
    /// Two burnouts in 6 months (closed one season, not game over).
    DoctorsOrders,
}

impl FailState {
    /// All fail states, in check order.
    pub const ALL: [FailState; 4] = [
        FailState::Bankruptcy,
        FailState::PermitWithdrawn,
        FailState::FamilyClosed,
        FailState::DoctorsOrders,
    ];

    /// True if reaching this fail state ends the campaign (all but doctor's orders).
    pub fn ends_game(self) -> bool {
        self != FailState::DoctorsOrders
    }

    /// Player-facing key, e.g. `"bankruptcy"`.
    pub fn key(self) -> &'static str {
        match self {
            FailState::Bankruptcy => "bankruptcy",
            FailState::PermitWithdrawn => "permit_withdrawn",
            FailState::FamilyClosed => "family_closed",
            FailState::DoctorsOrders => "doctors_orders",
        }
    }

    /// Who writes the warning letter (narration `Letter::from`).
    pub fn sender(self) -> &'static str {
        match self {
            FailState::Bankruptcy => "bank",
            FailState::PermitWithdrawn => "municipality",
            FailState::FamilyClosed => "family",
            FailState::DoctorsOrders => "doctor",
        }
    }
}

/// An active fail-state warning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    /// Which fail state.
    pub fail: FailState,
    /// Day the warning was given.
    pub since: Day,
    /// Earliest day the fail state can hit (`since` + the warning days, 14).
    pub earliest: Day,
}

/// A chapter goal (GDD "Campaign chapters"). Thresholds are whole numbers so goals compare
/// exactly: ratings in tenths, shares in basis points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Goal {
    /// The B&B permit is granted.
    PermitGranted,
    /// The registration number is done.
    RegistrationNumber,
    /// A guest room has a bed.
    RoomFurnished,
    /// At least this many published reviews.
    Reviews(u32),
    /// Displayed rating at least this many tenths (85 = 8.5), with at least one review.
    RatingAtLeast(u32),
    /// No burnout during the chapter (judged at the chapter's end).
    NoBurnout,
    /// At the chapter's end, either still on KOR or committed to growth (two guest rooms).
    KorChoice,
    /// At least this many furnished guest rooms.
    GuestRooms(u8),
    /// Paid help is hired.
    HiredHelp,
    /// Share of the chapter's bookings made direct (own website, host network), in bp.
    DirectShareBp(u32),
    /// Life score at least this much at the chapter's end.
    LifeAtLeast(u32),
}

impl Goal {
    /// True for goals judged only when the chapter ends (the others count once reached).
    pub fn judged_at_end(self) -> bool {
        matches!(
            self,
            Goal::NoBurnout | Goal::KorChoice | Goal::LifeAtLeast(_)
        )
    }
}

/// A goal and the day it was met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalStatus {
    /// Goal.
    pub goal: Goal,
    /// Day it was met, if it was.
    pub met: Option<Day>,
}

/// A finished chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterResult {
    /// Chapter.
    pub chapter: Chapter,
    /// First day.
    pub started: Day,
    /// Last day.
    pub ended: Day,
    /// Goals and whether they were met.
    pub goals: Vec<GoalStatus>,
    /// Life score at the end.
    pub life: LifeScore,
}

/// Ending profile (GDD "Endings"), named by the Life-score profile, not just the total.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Ending {
    /// "The cosy two-room B&B": two guest rooms and a happy family.
    CosyTwoRoom,
    /// "The tireless entrepreneur": rich, tired family.
    TirelessEntrepreneur,
    /// "Friends all over the world": strong reputation, modest money.
    FriendsAllOverTheWorld,
    /// "We got our house back": closed well, no shame (no guest room at the end).
    HouseBack,
    /// "A home that works": none of the sharper profiles fits.
    HomeThatWorks,
}

impl Ending {
    /// Player-facing key.
    pub fn key(self) -> &'static str {
        match self {
            Ending::CosyTwoRoom => "ending_cosy_two_room",
            Ending::TirelessEntrepreneur => "ending_tireless_entrepreneur",
            Ending::FriendsAllOverTheWorld => "ending_friends_all_over_the_world",
            Ending::HouseBack => "ending_house_back",
            Ending::HomeThatWorks => "ending_home_that_works",
        }
    }
}

/// The one permit appeal (GDD fail states: "One appeal, needing a clean 90 days").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appeal {
    /// The withdrawal this appeal is against (`PermitStatus::Withdrawn::since`).
    pub withdrawn_since: Day,
    /// Day the appeal is decided if the record stays clean.
    pub decision: Day,
    /// Violations on record when the appeal opened.
    pub violations_at_open: usize,
    /// Unpermitted stays on record when the appeal opened.
    pub unpermitted_at_open: usize,
    /// `Some(true)` granted, `Some(false)` lost, `None` pending.
    pub outcome: Option<bool>,
}

/// Saved progression state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgressState {
    /// Current chapter.
    pub chapter: Chapter,
    /// First day of the current chapter.
    pub chapter_started: Day,
    /// The current chapter's goals.
    pub goals: Vec<GoalStatus>,
    /// Finished chapters.
    pub history: Vec<ChapterResult>,
    /// Latest Life score parts (updated at each day end).
    pub life: LifeScore,
    /// Life score at each year end, oldest first.
    pub year_scores: Vec<LifeScore>,
    /// Active warnings, in [`FailState`] order.
    pub warnings: Vec<Warning>,
    /// The fail state that ended the campaign, if one did.
    pub ended: Option<FailState>,
    /// Ending, once the campaign is finished.
    pub ending: Option<Ending>,
    /// Doctor's orders: the B&B is closed until this day.
    pub closed_until: Option<Day>,
    /// Burnouts on or before this day were already punished by doctor's orders.
    pub burnouts_consumed_until: Option<Day>,
    /// The permit appeal, once used.
    pub appeal: Option<Appeal>,
    /// Month ends seen since the start (chapter clock).
    pub months: u32,
    /// What the household would have without the B&B: opening cash plus each month's
    /// partner income at the full rate minus household costs, minus house repairs paid
    /// while there was no guest room.
    pub baseline: Cents,
    /// Capital spent on upgrades and furnishing (ledger `Upgrades` lines).
    pub capital_spent: Cents,
    /// Ledger lines already read for `capital_spent`.
    pub ledger_cursor: u64,
    /// Guests whose `repeat_of` was already counted (guest ids are allocated in order).
    pub guest_cursor: Option<GuestId>,
    /// Repeat guests seen so far.
    pub repeat_guests: u32,
}

impl Default for ProgressState {
    fn default() -> Self {
        ProgressState {
            chapter: Chapter::SpareRoom,
            chapter_started: Day(0),
            goals: Vec::new(),
            history: Vec::new(),
            life: LifeScore::default(),
            year_scores: Vec::new(),
            warnings: Vec::new(),
            ended: None,
            ending: None,
            closed_until: None,
            burnouts_consumed_until: None,
            appeal: None,
            months: 0,
            baseline: Cents::ZERO,
            capital_spent: Cents::ZERO,
            ledger_cursor: 0,
            guest_cursor: None,
            repeat_guests: 0,
        }
    }
}

impl ProgressState {
    /// The Life score total, 0–100 (GDD "Life score"). Updated at each day end.
    pub fn life_score(&self) -> f64 {
        self.life.total()
    }

    /// The active warning for `fail`, if any.
    pub fn warning(&self, fail: FailState) -> Option<&Warning> {
        self.warnings.iter().find(|w| w.fail == fail)
    }

    /// True once a fail state has ended the campaign.
    pub fn game_over(&self) -> bool {
        self.ended.is_some()
    }

    /// True while doctor's orders keep the B&B closed on `day`. DEM and OPS may read it.
    pub fn closed_on(&self, day: Day) -> bool {
        self.closed_until.is_some_and(|d| day < d)
    }
}

/// Events emitted by progression, for the UI feed and the narrator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProgressEvent {
    /// A fail state is now possible; it cannot hit before `earliest`.
    Warning {
        /// Which fail state.
        fail: FailState,
        /// Earliest day it can hit.
        earliest: Day,
    },
    /// The danger has passed; the warning is withdrawn.
    WarningLifted(FailState),
    /// A fail state hit. Ends the campaign if [`FailState::ends_game`].
    Failed(FailState),
    /// Doctor's orders: closed until this day.
    DoctorsOrders {
        /// Reopens on this day.
        until: Day,
    },
    /// The permit appeal opened; decided on this day if the record stays clean.
    AppealOpened {
        /// Decision day.
        decision: Day,
    },
    /// The permit appeal was decided. On `granted`, RUL may reinstate the permit.
    AppealDecided {
        /// Granted.
        granted: bool,
    },
    /// A chapter goal was met.
    GoalMet(Goal),
    /// A chapter ended.
    ChapterEnded {
        /// Chapter.
        chapter: Chapter,
        /// Goals met.
        met: u32,
        /// Goals in all.
        of: u32,
    },
    /// A chapter started.
    ChapterStarted(Chapter),
    /// A year was scored; Life score total rounded.
    YearScored {
        /// Year number (1, 2, 3…).
        year: u32,
        /// Life score.
        life: u8,
    },
    /// The campaign finished with this ending.
    CampaignEnded(Ending),
}

/// Progression tuning (GDD "Progression, goals and endings"; non-GDD scales are marked).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgressTuning {
    /// Days of warning before any fail state (GDD: two weeks, 14).
    pub warning_days: u32,
    /// Month ends after which each chapter ends, from the start (3, 9, 12, 24, 36): the
    /// spare room is months 1–3, the first season runs to the end of summer, then year
    /// ends.
    pub chapter_end_months: [u32; 5],
    /// Goals per chapter (GDD "Campaign chapters").
    pub chapter_goals: Vec<(Chapter, Vec<Goal>)>,
    /// Money part: net-worth gap to the baseline that moves Money from 50 to 100
    /// (not GDD; €20,000).
    pub money_scale: Cents,
    /// Share of capital spend (furnishing, upgrades) kept as house value in net worth, bp
    /// (not GDD; 5000).
    pub asset_share_bp: i64,
    /// Reputation: rating mapped to 0 and 100 (6.0, 9.5).
    pub rating_range: (f64, f64),
    /// Reviews at which the rating counts in full (10, the Trusted tier).
    pub reputation_full_reviews: u32,
    /// Weight of repeat guests in Reputation (0.2) and the count that scores 100 (5).
    pub repeat: (f64, u32),
    /// Community weights of goodwill and municipality attitude (0.5, 0.5).
    pub community_weights: (f64, f64),
    /// Compliance penalty per serious and per other violation (40, 15).
    pub violation_penalty: (f64, f64),
    /// Days over which a violation's penalty fades to zero (730).
    pub violation_memory_days: u32,
    /// Compliance penalty while the permit is withdrawn (50).
    pub withdrawn_penalty: f64,
    /// Bankruptcy: failed bank meetings (2) within this many days (182).
    pub bankruptcy: (usize, u32),
    /// Doctor's orders: burnouts (2) within this many days (182), and days closed (one
    /// season, 91).
    pub doctors_orders: (usize, u32, u32),
    /// Family closes the B&B after this many days of harmony under 10 (14).
    pub family_close_days: u32,
    /// Household harmony above the crisis band (25) by this margin lifts the family
    /// warning (5), so it does not flicker.
    pub family_lift_margin: f64,
    /// Days of clean record a permit appeal needs (90).
    pub appeal_days: u32,
    /// Ending thresholds: high money (65), low family (50), happy family (60), high
    /// reputation (70).
    pub ending_thresholds: (f64, f64, f64, f64),
}

impl Default for ProgressTuning {
    fn default() -> Self {
        ProgressTuning {
            warning_days: 14,
            chapter_end_months: [3, 9, 12, 24, 36],
            chapter_goals: vec![
                (
                    Chapter::SpareRoom,
                    vec![
                        Goal::PermitGranted,
                        Goal::RegistrationNumber,
                        Goal::RoomFurnished,
                        Goal::Reviews(3),
                    ],
                ),
                (
                    Chapter::FirstSeason,
                    vec![Goal::Reviews(10), Goal::RatingAtLeast(85), Goal::NoBurnout],
                ),
                (Chapter::KorDecision, vec![Goal::KorChoice]),
                (
                    Chapter::SecondRoom,
                    vec![
                        Goal::GuestRooms(2),
                        Goal::HiredHelp,
                        Goal::DirectShareBp(2500),
                    ],
                ),
                (Chapter::HomeThatWorks, vec![Goal::LifeAtLeast(60)]),
            ],
            money_scale: Cents::euros(20_000),
            asset_share_bp: 5000,
            rating_range: (6.0, 9.5),
            reputation_full_reviews: 10,
            repeat: (0.2, 5),
            community_weights: (0.5, 0.5),
            violation_penalty: (40.0, 15.0),
            violation_memory_days: 730,
            withdrawn_penalty: 50.0,
            bankruptcy: (2, 182),
            doctors_orders: (2, 182, 91),
            family_close_days: 14,
            family_lift_margin: 5.0,
            appeal_days: 90,
            ending_thresholds: (65.0, 50.0, 60.0, 70.0),
        }
    }
}

impl ProgressTuning {
    /// Goals of a chapter (none for `Finished` or an unlisted chapter).
    pub fn goals_for(&self, chapter: Chapter) -> Vec<Goal> {
        self.chapter_goals
            .iter()
            .find(|(c, _)| *c == chapter)
            .map(|(_, g)| g.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_uses_gdd_weights() {
        let l = LifeScore {
            money: 100.0,
            family: 50.0,
            reputation: 40.0,
            community: 20.0,
            compliance: 10.0,
        };
        assert!((l.total() - (30.0 + 15.0 + 8.0 + 2.0 + 1.0)).abs() < 1e-9);
        assert_eq!(l.parts_u8(), [100, 50, 40, 20, 10]);
    }

    #[test]
    fn chapters_advance_in_order() {
        let mut c = Chapter::SpareRoom;
        let mut seen = vec![c];
        while c != Chapter::Finished {
            c = c.next();
            seen.push(c);
        }
        assert_eq!(seen.len(), 6);
        assert_eq!(Chapter::Finished.next(), Chapter::Finished);
    }

    #[test]
    fn only_doctors_orders_keeps_the_game_going() {
        let ends: Vec<_> = FailState::ALL.iter().map(|f| f.ends_game()).collect();
        assert_eq!(ends, vec![true, true, true, false]);
    }

    #[test]
    fn default_goals_cover_every_playable_chapter() {
        let t = ProgressTuning::default();
        assert_eq!(t.goals_for(Chapter::SpareRoom).len(), 4);
        assert_eq!(t.goals_for(Chapter::HomeThatWorks).len(), 1);
        assert!(t.goals_for(Chapter::Finished).is_empty());
    }

    #[test]
    fn closure_runs_until_the_day() {
        let p = ProgressState {
            closed_until: Some(Day(10)),
            ..ProgressState::default()
        };
        assert!(p.closed_on(Day(9)));
        assert!(!p.closed_on(Day(10)));
    }
}
