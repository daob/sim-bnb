//! Household: family members, their needs and harmony, and the host's energy, stress
//! and skills. Owner: `sim-household`.
//! GDD: "Family and household", "Operations" (Energy and stress, Skills), "Progression"
//! (Opening choice).

use crate::ids::{MemberId, RoomId};
use crate::money::Cents;
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Role in the household.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MemberRole {
    /// The player.
    Host,
    /// Partner.
    Partner,
    /// Teenager.
    Teen,
    /// Young child.
    Child,
}

/// Personality traits (GDD "Traits").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MemberTrait {
    /// Partner enjoys breakfast duty.
    Cook,
    /// Guest contact costs double.
    Introvert,
    /// Cheap repairs.
    Handy,
    /// Stress spreads.
    Worrier,
    /// Teen needs strong Wi-Fi.
    Gamer,
    /// Teen wants a cut; great helper.
    Entrepreneur,
    /// Teen hates sharing the bathroom.
    Private,
    /// Child makes noise before 7.
    EarlyRiser,
    /// Child loves guests (some guests don't).
    Chatterbox,
    /// Child is shy.
    Shy,
}

/// The five family needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Need {
    /// Privacy.
    Privacy,
    /// Attention from the host.
    Attention,
    /// Sleep.
    Sleep,
    /// Space.
    Space,
    /// Pride in the business.
    Pride,
}

impl Need {
    /// All needs.
    pub const ALL: [Need; 5] = [
        Need::Privacy,
        Need::Attention,
        Need::Sleep,
        Need::Space,
        Need::Pride,
    ];
}

/// A family member other than the host's work stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    /// Id.
    pub id: MemberId,
    /// Display name.
    pub name: String,
    /// Role.
    pub role: MemberRole,
    /// Age in years.
    pub age: u8,
    /// Traits.
    pub traits: Vec<MemberTrait>,
    /// Need levels 0–100.
    pub needs: BTreeMap<Need, f64>,
    /// Harmony 0–100 (start 70).
    pub harmony: f64,
}

/// Host skills (1–5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Skill {
    /// Breakfast quality and speed.
    Cooking,
    /// Turnover quality and speed.
    Cleaning,
    /// Check-in and chat.
    Hospitality,
    /// Messages and paperwork.
    Admin,
    /// Maintenance.
    Diy,
}

/// The host's work stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostState {
    /// Member id of the host.
    pub member: MemberId,
    /// Energy 0–100.
    pub energy: f64,
    /// Stress 0–100.
    pub stress: f64,
    /// Skill levels 1–5 and practice progress toward the next level.
    pub skills: BTreeMap<Skill, (u8, f64)>,
    /// Hours worked this week (for the attention need).
    pub hours_week: f64,
    /// Hours worked this calendar year (1,225-hour test).
    pub hours_year: f64,
    /// Consecutive days with stress ≥ 90.
    pub high_stress_days: u32,
    /// Out with burnout until this day.
    pub burnout_until: Option<Day>,
    /// Days burnouts started (for "two in 6 months").
    pub burnouts: Vec<Day>,
}

/// Kind of work, for energy drain (GDD "Energy and stress").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkKind {
    /// Cleaning, laundry, breakfast prep: −10 energy per hour.
    Physical,
    /// Check-in, chat: −6 per hour.
    GuestContact,
    /// Messages, paperwork: −5 per hour.
    Admin,
}

impl HostState {
    /// Record `minutes` of work: drains energy, adds hours, and adds stress when tired.
    /// Called by `sim-ops` when the host works on a task. Ticket HHD-1 owns this rule.
    pub fn log_work(&mut self, minutes: u32, kind: WorkKind, t: &HouseholdTuning) {
        let hours = minutes as f64 / 60.0;
        let rate = match kind {
            WorkKind::Physical => t.energy_per_hour_physical,
            WorkKind::GuestContact => t.energy_per_hour_contact,
            WorkKind::Admin => t.energy_per_hour_admin,
        };
        if self.energy < 30.0 {
            self.stress = (self.stress + t.stress_per_tired_hour * hours).min(100.0);
        }
        self.energy = (self.energy - rate * hours).max(0.0);
        self.hours_week += hours;
        self.hours_year += hours;
    }

    /// Change stress by `delta`, clamped to 0–100. Use it for overdue tasks
    /// (`HouseholdTuning::stress_per_overdue`) and incidents.
    pub fn add_stress(&mut self, delta: f64) {
        self.stress = clamp_0_100(self.stress + delta);
    }

    /// Change energy by `delta`, clamped to 0–100.
    pub fn add_energy(&mut self, delta: f64) {
        self.energy = clamp_0_100(self.energy + delta);
    }

    /// Skill level 1–5 (1 if unknown).
    pub fn skill(&self, skill: Skill) -> u8 {
        self.skills.get(&skill).map_or(1, |s| s.0)
    }

    /// True if the host is out with burnout on `day`.
    pub fn burned_out_on(&self, day: Day) -> bool {
        self.burnout_until.is_some_and(|d| day < d)
    }
}

/// Opening choice on day 1 (GDD "Opening choice").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpeningChoice {
    /// All hours, B&B income only.
    QuitJob,
    /// ~25 h/week free, +€1,400/month.
    PartTimeJob,
    /// Partner goes part-time (−40% income) and helps.
    PartnerPartTime,
}

/// Saved household state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HouseholdState {
    /// Preset key, e.g. `"default_family"`.
    pub preset: String,
    /// All members including the host.
    pub members: Vec<Member>,
    /// Host work stats (None until the household is set up).
    pub host: Option<HostState>,
    /// Opening choice, once made.
    pub opening: Option<OpeningChoice>,
    /// Household has a cat.
    pub cat: bool,
    /// Quiet hours (from, to) in whole hours, if set.
    pub quiet_hours: Option<(u32, u32)>,
    /// Teen's pay per turnover in cents, if a deal is agreed.
    pub teen_deal_cents: Option<i64>,
    /// Consecutive days with household harmony < 10 (family closes the B&B at 14).
    pub crisis_days: u32,
    /// Host hours per week free for the B&B (None = all hours). Set by the opening choice.
    pub host_hours_free_week: Option<f64>,
    /// Planned family time, in the order it was planned.
    pub planned: Vec<(Day, FamilyTime)>,
    /// Planned host days off.
    pub days_off: BTreeSet<Day>,
    /// Hours of sleep lost since the host last woke (late arrivals, night incidents).
    pub sleep_cut_hours: f64,
    /// Rooms the family still lives in; a room leaving this set costs Space once.
    pub family_rooms: BTreeSet<RoomId>,
    /// Last harmony band (70, 40, 25, 10 or 0) seen for each member.
    pub bands: BTreeMap<MemberId, u8>,
    /// Last band of the weighted household harmony (a drop below 25 draws a crisis card).
    pub household_band: u8,
    /// A stress warning was sent and stress has not fallen back since.
    pub stress_warned: bool,
    /// The teen room makeover's Space bonus has been applied.
    pub makeover_applied: bool,
}

impl HouseholdState {
    /// Weighted household harmony: partner 0.4, each child 0.3 (renormalised).
    pub fn household_harmony(&self) -> f64 {
        let mut num = 0.0;
        let mut den = 0.0;
        for m in &self.members {
            let w = match m.role {
                MemberRole::Host => 0.0,
                MemberRole::Partner => 0.4,
                MemberRole::Teen | MemberRole::Child => 0.3,
            };
            num += w * m.harmony;
            den += w;
        }
        if den > 0.0 { num / den } else { 70.0 }
    }

    /// Member by id.
    pub fn member(&self, id: MemberId) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    /// Mutable member by id.
    pub fn member_mut(&mut self, id: MemberId) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.id == id)
    }

    /// Change one need of every non-host member with `role` (all if None), clamped to
    /// 0–100. For other features' need effects, e.g. Pride after an inspection or a fight
    /// with the neighbours (GDD "Needs and what moves them").
    pub fn adjust_need(&mut self, role: Option<MemberRole>, need: Need, delta: f64) {
        for m in &mut self.members {
            if m.role != MemberRole::Host && role.is_none_or(|r| r == m.role) {
                let v = m.needs.entry(need).or_insert(70.0);
                *v = clamp_0_100(*v + delta);
            }
        }
    }

    /// Record `hours` of lost sleep tonight (a late arrival after 22:00, an early
    /// breakfast before 07:00, a night incident). The host gets that much less sleep at the
    /// 07:00 wake-up and the family's Sleep need drops. Callers: DEM-2, OPS-1, EVT-1.
    pub fn cut_sleep(&mut self, hours: f64) {
        if hours.is_finite() && hours > 0.0 {
            self.sleep_cut_hours = (self.sleep_cut_hours + hours).min(24.0);
        }
    }

    /// True if the host is not available for tasks on `day` (planned day off or burnout).
    pub fn host_off_on(&self, day: Day) -> bool {
        self.days_off.contains(&day) || self.host.as_ref().is_some_and(|h| h.burned_out_on(day))
    }
}

/// Clamp to 0–100; NaN or infinity becomes 0 so state stays finite.
pub fn clamp_0_100(x: f64) -> f64 {
    crate::math::clamp_finite(x, 0.0, 100.0, 0.0)
}

/// Harmony band lower bound for a harmony value: 70, 40, 25, 10 or 0
/// (GDD "Thresholds"). `thresholds` are high to low.
pub fn harmony_band(harmony: f64, thresholds: &[u8; 4]) -> u8 {
    thresholds
        .iter()
        .copied()
        .find(|&t| harmony >= t as f64)
        .unwrap_or(0)
}

/// Kinds of family time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FamilyTime {
    /// Family dinner (+3 attention each).
    Dinner,
    /// Family day (+10).
    Day,
    /// Trip (+25; needs a resident at home if guests stay).
    Trip,
    /// Host hobby slot (stress −8).
    Hobby,
}

/// Player commands for the household.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HouseholdCommand {
    /// Make the day-1 opening choice.
    ChooseOpening(OpeningChoice),
    /// Plan family time on a day.
    PlanFamilyTime {
        /// Kind.
        kind: FamilyTime,
        /// Day.
        day: Day,
    },
    /// Host takes a day off (stress −20).
    TakeDayOff(Day),
    /// Set quiet hours, or clear them.
    SetQuietHours(Option<(u32, u32)>),
    /// Agree (or end) a pocket-money deal with the teen, cents per turnover.
    SetTeenDeal(Option<i64>),
    /// Take a short course to raise a skill (cost and hours in tuning).
    TakeCourse(Skill),
}

/// Events emitted by the household.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HouseholdEvent {
    /// A member crossed a harmony threshold (70, 40, 25, 10).
    HarmonyBand {
        /// Member.
        member: MemberId,
        /// New band lower bound.
        band: u8,
    },
    /// Host stress is high; burnout warning.
    StressWarning,
    /// Host burned out until a day.
    Burnout {
        /// Back on this day.
        until: Day,
    },
    /// Family crisis card should be drawn.
    FamilyCrisis,
    /// Host skill went up.
    SkillUp(Skill, u8),
}

/// Household tuning (GDD "Energy and stress", "Needs").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HouseholdTuning {
    /// Energy lost per hour of physical work.
    pub energy_per_hour_physical: f64,
    /// Energy lost per hour of guest contact.
    pub energy_per_hour_contact: f64,
    /// Energy lost per hour of admin.
    pub energy_per_hour_admin: f64,
    /// Energy restored per hour of sleep.
    pub energy_per_hour_sleep: f64,
    /// Stress per hour worked while energy < 30.
    pub stress_per_tired_hour: f64,
    /// Stress per overdue task.
    pub stress_per_overdue: f64,
    /// Stress relief of a day off.
    pub stress_day_off: f64,
    /// Stress threshold and days for burnout.
    pub burnout_threshold: (f64, u32),
    /// Burnout length range in days.
    pub burnout_days: (u32, u32),
    /// Starting harmony.
    pub start_harmony: f64,
    /// Skill time reduction per level (0.08).
    pub skill_time_cut: f64,
    /// Partner net income per month.
    pub partner_income_month: i64,
    /// Household costs per month.
    pub household_costs_month: i64,
    /// Sleep window (from hour, to hour): 23–07, so a full night is 8 hours.
    pub sleep_window: (u32, u32),
    /// Stress relief from a night's sleep. Not a GDD number: without it stress could only
    /// rise between days off. Set to 0 for the strict GDD rule.
    pub stress_relief_per_night: f64,
    /// Stress relief per hour of family time (5).
    pub stress_per_family_hour: f64,
    /// Stress relief of a hobby slot (8).
    pub stress_hobby: f64,
    /// Stress at which a burnout warning is sent, and how far it must fall to re-arm.
    pub stress_warning: (f64, f64),
    /// Stress relief per day while out with burnout.
    pub burnout_rest_per_day: f64,
    /// Level that needs drift back to (the starting level, 70).
    pub need_baseline: f64,
    /// Share of the gap between a need and the baseline closed per day (all needs but Space).
    pub need_recovery_rate: f64,
    /// Share of the gap between harmony and the mean of the five needs closed per day.
    pub harmony_follow_rate: f64,
    /// Harmony band thresholds, high to low (70, 40, 25, 10).
    pub harmony_bands: [u8; 4],
    /// Household-harmony band under which the family crisis card is drawn (25).
    pub crisis_band: u8,
    /// Household harmony under which `crisis_days` counts up (10).
    pub crisis_harmony: f64,
    /// Privacy lost per guest per night (1).
    pub privacy_per_guest_night: f64,
    /// Teen Privacy lost per night the family bathroom is shared with guests (2).
    pub teen_shared_bathroom_night: f64,
    /// Multiplier on the bathroom loss for a `Private` teen.
    pub private_trait_mult: f64,
    /// Multiplier on Privacy loss for a `Chatterbox` child (loves guests).
    pub chatterbox_privacy_mult: f64,
    /// Multiplier on Privacy loss for a `Shy` child.
    pub shy_privacy_mult: f64,
    /// Share of Privacy loss removed by the family doorbell, the family lounge, quiet hours.
    pub privacy_cuts: (f64, f64, f64),
    /// Weekly host hours above which Attention drops (45).
    pub attention_free_hours: f64,
    /// Attention lost per hour above that (−5 per extra 5 hours = 1 per hour).
    pub attention_per_extra_hour: f64,
    /// Hours per week a kept part-time job takes (count toward Attention).
    pub part_time_job_hours: f64,
    /// Host hours per week free for the B&B with a part-time job (about 25).
    pub part_time_free_hours: f64,
    /// Family Sleep lost per guest per night at guest noise 1.0.
    pub sleep_noise_per_guest_night: f64,
    /// Noise multiplier for a soundproofed guest room.
    pub soundproof_noise_mult: f64,
    /// Family Sleep lost per hour of sleep cut.
    pub sleep_need_per_lost_hour: f64,
    /// Space lost once when the family gives up a room (30).
    pub space_room_given_up: f64,
    /// Space regained per week, up to the baseline (2).
    pub space_per_week: f64,
    /// Teen Space gained once from the teen room makeover.
    pub makeover_space: f64,
    /// Pride per review of 9 or more (1).
    pub pride_good_review: f64,
    /// Review score from which a review counts as good (9.0).
    pub pride_good_review_min: f64,
    /// Pride lost per bad review.
    pub pride_bad_review: f64,
    /// Review score under which a review counts as bad.
    pub pride_bad_review_below: f64,
    /// Family time (hours, Attention per member) for dinner (+3), day (+10), trip (+25).
    pub family_time: [(f64, f64); 3],
    /// Teen pay per turnover the teen sees as fair (€8).
    pub teen_fair_pay: Cents,
    /// Teen Pride when a fair deal starts (lost again when it ends or turns unfair).
    pub teen_deal_pride: f64,
    /// Partner harmony change when the partner goes part-time: (Cook or Handy, other).
    pub partner_part_time_harmony: (f64, f64),
    /// Course cost (€250) and hours (8).
    pub course: (Cents, f64),
}

impl Default for HouseholdTuning {
    fn default() -> Self {
        HouseholdTuning {
            energy_per_hour_physical: 10.0,
            energy_per_hour_contact: 6.0,
            energy_per_hour_admin: 5.0,
            energy_per_hour_sleep: 9.0,
            stress_per_tired_hour: 2.0,
            stress_per_overdue: 5.0,
            stress_day_off: 20.0,
            burnout_threshold: (90.0, 3),
            burnout_days: (5, 10),
            start_harmony: 70.0,
            skill_time_cut: 0.08,
            partner_income_month: 310_000,
            household_costs_month: 265_000,
            sleep_window: (23, 7),
            stress_relief_per_night: 1.0,
            stress_per_family_hour: 5.0,
            stress_hobby: 8.0,
            stress_warning: (75.0, 10.0),
            burnout_rest_per_day: 10.0,
            need_baseline: 70.0,
            need_recovery_rate: 0.05,
            harmony_follow_rate: 0.2,
            harmony_bands: [70, 40, 25, 10],
            crisis_band: 25,
            crisis_harmony: 10.0,
            privacy_per_guest_night: 1.0,
            teen_shared_bathroom_night: 2.0,
            private_trait_mult: 2.0,
            chatterbox_privacy_mult: 0.5,
            shy_privacy_mult: 1.5,
            privacy_cuts: (0.25, 0.25, 0.2),
            attention_free_hours: 45.0,
            attention_per_extra_hour: 1.0,
            part_time_job_hours: 20.0,
            part_time_free_hours: 25.0,
            sleep_noise_per_guest_night: 2.0,
            soundproof_noise_mult: 0.5,
            sleep_need_per_lost_hour: 5.0,
            space_room_given_up: 30.0,
            space_per_week: 2.0,
            makeover_space: 20.0,
            pride_good_review: 1.0,
            pride_good_review_min: 9.0,
            pride_bad_review: 3.0,
            pride_bad_review_below: 6.0,
            family_time: [(1.0, 3.0), (4.0, 10.0), (8.0, 25.0)],
            teen_fair_pay: Cents::euros(8),
            teen_deal_pride: 5.0,
            partner_part_time_harmony: (5.0, -5.0),
            course: (Cents::euros(250), 8.0),
        }
    }
}
