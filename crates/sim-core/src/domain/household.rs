//! Household: family members, their needs and harmony, and the host's energy, stress
//! and skills. Owner: `sim-household`.
//! GDD: "Family and household", "Operations" (Energy and stress, Skills), "Progression"
//! (Opening choice).

use crate::ids::MemberId;
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
        }
    }
}
