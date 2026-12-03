//! Regulation, inspections, complaints, tourist tax, VAT/KOR and income tax.
//! Owner: `sim-rules`. GDD: "Rules and regulation", "Economy" (VAT and the KOR cliff,
//! Income tax).

use crate::domain::guests::Channel;
use crate::ids::{BookingId, ComplaintId};
use crate::money::{Account, Cents};
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// B&B permit status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PermitStatus {
    /// Not applied.
    #[default]
    None,
    /// Applied; decision on this day.
    Applied {
        /// Decision day.
        decision: Day,
    },
    /// Granted.
    Granted {
        /// Since.
        since: Day,
    },
    /// Refused; may reapply after this day.
    Refused {
        /// Until.
        until: Day,
    },
    /// Withdrawn after a third serious violation.
    Withdrawn {
        /// Since.
        since: Day,
    },
}

/// One-time compliance items (GDD Diemen rule set).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ComplianceItem {
    /// Registration number (needed to list on platforms).
    RegistrationNumber,
    /// KvK, insurance, lender consent ("set up the business").
    BusinessSetup,
    /// NVWA food registration + hygiene plan.
    FoodHygiene,
    /// Music licence for shared rooms.
    MusicLicence,
    /// House rules posted, 24-hour contact.
    GoodLandlordship,
}

/// A rule the engine checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Rule {
    /// Paid stay without a permit.
    NoPermit,
    /// Listed without a registration number.
    NoRegistration,
    /// More than 4 guests.
    TooManyGuests,
    /// Over the 30% / 50 m² area cap.
    AreaCap,
    /// No resident present on a guest night.
    NoResident,
    /// Missing nachtregister entry.
    Nachtregister,
    /// Fire safety missing.
    FireSafety,
    /// Food hygiene missing.
    FoodHygiene,
    /// Legionella flush missed.
    Legionella,
    /// Music without licence.
    MusicLicence,
    /// Dinners or paid alcohol.
    LodgingOnly,
    /// Whole-home holiday rental.
    WholeHomeRental,
    /// More paid nights this year than a night-cap policy allows.
    NightCap,
}

impl Rule {
    /// Player-facing key, e.g. `"no_permit"` (the UI and narrator turn it into words).
    pub fn key(self) -> &'static str {
        match self {
            Rule::NoPermit => "no_permit",
            Rule::NoRegistration => "no_registration",
            Rule::TooManyGuests => "too_many_guests",
            Rule::AreaCap => "area_cap",
            Rule::NoResident => "no_resident",
            Rule::Nachtregister => "nachtregister",
            Rule::FireSafety => "fire_safety",
            Rule::FoodHygiene => "food_hygiene",
            Rule::Legionella => "legionella",
            Rule::MusicLicence => "music_licence",
            Rule::LodgingOnly => "lodging_only",
            Rule::WholeHomeRental => "whole_home_rental",
            Rule::NightCap => "night_cap",
        }
    }
}

/// A regional policy card (GDD "Regional policy track"), announced one season ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolicyCard {
    /// Tourist tax per guest-night rises by this many cents.
    TouristTaxRise(i64),
    /// Permit quota for new hosts: no new permit applications are accepted.
    PermitQuota,
    /// Most paid room-nights per calendar year.
    NightCap(u32),
}

impl PolicyCard {
    /// Player-facing key.
    pub fn key(self) -> &'static str {
        match self {
            PolicyCard::TouristTaxRise(_) => "tourist_tax_rise",
            PolicyCard::PermitQuota => "permit_quota",
            PolicyCard::NightCap(_) => "night_cap",
        }
    }
}

/// An announced policy card and when it takes effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyNotice {
    /// The card.
    pub card: PolicyCard,
    /// Day it was announced.
    pub announced: Day,
    /// Day it takes effect.
    pub effective: Day,
    /// Its one-time effect (e.g. the tax rise) has been applied.
    pub applied: bool,
}

/// A recorded violation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    /// Rule.
    pub rule: Rule,
    /// Day found.
    pub day: Day,
    /// Fine.
    pub fine: Cents,
    /// Serious (counts toward permit withdrawal).
    pub serious: bool,
}

/// An open neighbour complaint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Complaint {
    /// Id.
    pub id: ComplaintId,
    /// Short key, e.g. `"noise"`, `"parking"`.
    pub kind: String,
    /// Severity 1–3.
    pub severity: u8,
    /// Opened.
    pub opened: Day,
    /// Resolved.
    pub resolved: Option<Day>,
}

/// VAT regime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VatRegime {
    /// Small-business scheme: no VAT (turnover < €20,000).
    #[default]
    Kor,
    /// Charging VAT (left KOR on this day).
    Standard {
        /// Day KOR ended.
        since: Day,
    },
}

/// Saved rules state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RulesState {
    /// Permit.
    pub permit: PermitStatus,
    /// Compliance items done.
    pub compliance: BTreeSet<ComplianceItem>,
    /// Violations.
    pub violations: Vec<Violation>,
    /// Complaints.
    pub complaints: Vec<Complaint>,
    /// Municipality attitude 0–100 (start 60).
    pub municipality: f64,
    /// Neighbour goodwill 0–100.
    pub goodwill: f64,
    /// Hidden regional tourism pressure.
    pub tourism_pressure: f64,
    /// Tourist tax per guest-night in cents (can rise via policy cards).
    pub tourist_tax_cents: i64,
    /// Tourist tax collected and not yet paid.
    pub tourist_tax_due: Cents,
    /// VAT regime.
    pub vat: VatRegime,
    /// Turnover this calendar year (KOR test).
    pub turnover_ytd: Cents,
    /// VAT owed this quarter (output − input).
    pub vat_due: Cents,
    /// KOR warning shown this year.
    pub kor_warned: bool,
    /// Guest nights with a missing nachtregister entry since the last inspection.
    pub nachtregister_gaps: u32,
    /// Last inspection day.
    pub last_inspection: Option<Day>,
    /// Ledger lines already read for turnover and VAT (index into the ledger's entries).
    #[serde(default)]
    pub ledger_cursor: u64,
    /// Cancelled and no-show bookings whose payout (if any) has been settled.
    #[serde(default)]
    pub exits_settled: BTreeSet<BookingId>,
    /// Breaches seen since the last inspection, as a count per rule (nights, or the most
    /// extra guests on one night for `TooManyGuests`). An inspection turns them into
    /// violations.
    #[serde(default)]
    pub evidence: BTreeMap<Rule, u32>,
    /// Platform data showed a breach since the last inspection (`F_platform`).
    #[serde(default)]
    pub platform_breach: bool,
    /// Paid stays flagged because they took place without a permit.
    #[serde(default)]
    pub unpermitted: BTreeSet<BookingId>,
    /// Announced inspection day, if any.
    #[serde(default)]
    pub inspection_scheduled: Option<Day>,
    /// Platform channels listed without a registration number, since this day.
    #[serde(default)]
    pub unregistered_listing: BTreeMap<Channel, Day>,
    /// Policy cards announced so far, in order.
    #[serde(default)]
    pub policies: Vec<PolicyNotice>,
    /// Paid room-nights this calendar year (night-cap policy).
    #[serde(default)]
    pub paid_nights_ytd: u32,
    /// Consecutive guest nights with no resident at home.
    #[serde(default)]
    pub no_resident_streak: u32,
    /// Day the permit was reinstated after a granted appeal (PRG-1); serious violations
    /// before it no longer count toward withdrawal.
    #[serde(default)]
    pub permit_reinstated: Option<Day>,
}

impl RulesState {
    /// Report a breach of `rule` seen `n` times (nights, gaps). Any subsystem may call this
    /// for facts it owns (e.g. a dinner served is `LodgingOnly`, music without a licence).
    pub fn report(&mut self, rule: Rule, n: u32) {
        if n > 0 {
            *self.evidence.entry(rule).or_insert(0) += n;
        }
    }

    /// A check-in finished without its nachtregister entry (OPS-1 / DEM-2 fallback).
    pub fn record_nachtregister_gap(&mut self) {
        self.nachtregister_gaps += 1;
    }

    /// True once the compliance item is done.
    pub fn has(&self, item: ComplianceItem) -> bool {
        self.compliance.contains(&item)
    }

    /// True while the permit is granted.
    pub fn permitted(&self) -> bool {
        matches!(self.permit, PermitStatus::Granted { .. })
    }

    /// Open (unresolved) complaints.
    pub fn open_complaints(&self) -> usize {
        self.complaints
            .iter()
            .filter(|c| c.resolved.is_none())
            .count()
    }

    /// Serious violations on record since the permit was last reinstated after an appeal
    /// (all of them if it never was): the count toward withdrawal.
    pub fn serious_violations(&self) -> usize {
        self.violations
            .iter()
            .filter(|v| v.serious && self.permit_reinstated.is_none_or(|d| v.day >= d))
            .count()
    }

    /// Policy cards in effect on `day`.
    pub fn active_policies(&self, day: Day) -> impl Iterator<Item = PolicyCard> + '_ {
        self.policies
            .iter()
            .filter(move |p| p.effective <= day)
            .map(|p| p.card)
    }

    /// The night cap in effect on `day`, if a night-cap card is active (DEM may read it).
    pub fn night_cap(&self, day: Day) -> Option<u32> {
        self.active_policies(day)
            .filter_map(|c| match c {
                PolicyCard::NightCap(n) => Some(n),
                _ => None,
            })
            .min()
    }
}

impl Default for RulesState {
    fn default() -> Self {
        RulesState {
            permit: PermitStatus::None,
            compliance: BTreeSet::new(),
            violations: Vec::new(),
            complaints: Vec::new(),
            municipality: 60.0,
            goodwill: 70.0,
            tourism_pressure: 0.0,
            tourist_tax_cents: 339,
            tourist_tax_due: Cents::ZERO,
            vat: VatRegime::Kor,
            turnover_ytd: Cents::ZERO,
            vat_due: Cents::ZERO,
            kor_warned: false,
            nachtregister_gaps: 0,
            last_inspection: None,
            ledger_cursor: 0,
            exits_settled: BTreeSet::new(),
            evidence: BTreeMap::new(),
            platform_breach: false,
            unpermitted: BTreeSet::new(),
            inspection_scheduled: None,
            unregistered_listing: BTreeMap::new(),
            policies: Vec::new(),
            paid_nights_ytd: 0,
            no_resident_streak: 0,
            permit_reinstated: None,
        }
    }
}

/// Player commands for rules and admin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RulesCommand {
    /// Apply for the B&B permit (2 h paperwork task + fee).
    ApplyForPermit,
    /// Complete a compliance item (fee and task per tuning).
    Complete(ComplianceItem),
    /// Talk to a neighbour about a complaint.
    TalkToNeighbour(ComplaintId),
    /// Take a bank loan.
    TakeLoan(Cents),
}

/// Events emitted by rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RulesEvent {
    /// Permit decided.
    PermitDecided {
        /// Granted.
        granted: bool,
    },
    /// Inspection announced for a day.
    InspectionAnnounced(Day),
    /// Inspection done.
    InspectionDone {
        /// Violations found.
        violations: Vec<Rule>,
        /// Total fine.
        fine: Cents,
    },
    /// KOR warning (turnover ≥ €16,000).
    KorWarning,
    /// KOR ended (turnover crossed €20,000).
    KorEnded,
    /// A neighbour complaint was opened.
    ComplaintOpened(ComplaintId),
    /// Quarterly tourist tax / VAT return filed.
    QuarterFiled {
        /// Tourist tax paid.
        tourist_tax: Cents,
        /// VAT paid (negative = refund).
        vat: Cents,
    },
    /// Yearly income tax settled.
    IncomeTaxSettled(Cents),
    /// Bank meeting needed.
    BankMeeting,
    /// A policy card was announced one season ahead.
    PolicyAnnounced(String),
    /// The permit was withdrawn (third serious violation, or whole-home rental again).
    PermitWithdrawn,
    /// A platform delisted the listing (no registration number after the grace days).
    Delisted(Channel),
    /// A paid stay took place without a permit (flagged once per booking).
    UnpermittedStay(BookingId),
    /// A neighbour complaint was resolved (talked through or lapsed).
    ComplaintResolved(ComplaintId),
    /// An announced policy card is now in effect.
    PolicyInEffect(String),
}

/// Rules and tax tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RulesTuning {
    /// Permit fee (placeholder €400) and decision time in days (~56).
    pub permit: (Cents, u32),
    /// Inspection odds: base, per complaint, platform breach, attitude slope.
    pub inspect_p: (f64, f64, f64, f64),
    /// Fine range for private hosts (€1,500–€9,000) and repeat multiplier (1.5).
    pub fines: (Cents, Cents, f64),
    /// KOR threshold (€20,000) and warning level (€16,000).
    pub kor: (Cents, Cents),
    /// VAT on rooms and breakfast in basis points (2100, 900).
    pub vat_bp: (i64, i64),
    /// Income tax brackets for 2026 as (upper bound of taxable income, rate bp); the last
    /// bound is `Cents(i64::MAX)`. Source: docs/research.md (35.75% / 37.56% / 49.50%).
    pub income_brackets: Vec<(Cents, i64)>,
    /// Health contribution bp (485).
    pub health_bp: i64,
    /// MKB profit exemption bp (1270).
    pub mkb_bp: i64,
    /// Self-employed deduction (€1,200) at ≥1,225 hours.
    pub self_employed_deduction: (Cents, f64),
    /// Starter deduction (€2,123).
    pub starter_deduction: Cents,
    /// Simplified general tax credit.
    pub general_credit: Cents,
    /// Compliance item costs.
    pub compliance_costs: Vec<(ComplianceItem, Cents)>,
    /// Share of the room price that is breakfast (taxed at the breakfast VAT rate), bp (1000).
    pub breakfast_share_bp: i64,
    /// VAT rate (bp) included in costs posted to each account; reclaimed as input VAT off
    /// KOR. Accounts not listed carry no reclaimable VAT (wages, fees, fines, platform
    /// commission under reverse charge).
    pub input_vat_bp: Vec<(Account, i64)>,
    /// Campaign years (from the start year) in which the starter deduction applies (1).
    pub starter_years: u32,
    /// Regulation: permit, inspections, fines, neighbours and policy cards (RUL-1).
    pub regulation: RegulationTuning,
}

/// Regulation tuning (GDD "Rules and regulation"). Fines are placeholders inside the
/// Amsterdam private-host range (€1,500–€9,000) until Diemen's fines annex is readable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegulationTuning {
    /// Host minutes for the permit application paperwork (120).
    pub permit_paperwork_minutes: u32,
    /// Days a refused permit blocks a new application (365).
    pub permit_refusal_days: u32,
    /// Host minutes per compliance item.
    pub compliance_minutes: Vec<(ComplianceItem, u32)>,
    /// Days a platform keeps a listing without a registration number (3).
    pub delist_after_days: u32,
    /// Base fine and "serious" flag per rule. Nachtregister is per gap and too-many-guests
    /// per extra guest; that product is capped at `RulesTuning::fines.1`.
    pub rule_fines: Vec<(Rule, Cents, bool)>,
    /// Window in days in which a repeat of the same rule is fined ×`fines.2` (4 years).
    pub repeat_window_days: u32,
    /// Serious violations that withdraw the permit (3).
    pub withdraw_after_serious: u32,
    /// Days between announcing an inspection and the visit (7).
    pub inspection_notice_days: u32,
    /// Attitude `M` at which the attitude term of the inspection odds is zero (60).
    pub attitude_ref: f64,
    /// Extra weekly inspection odds while the house is over the area cap (risky build).
    pub risky_build_p: f64,
    /// Attitude change for a clean inspection (+5) and per violation found (−5).
    pub attitude_inspection: (f64, f64),
    /// Attitude change per new neighbour complaint (−1).
    pub attitude_per_complaint: f64,
    /// Daily attitude recovery toward `attitude_ref` while no complaint is open (0.05, about
    /// +18 a year), so a player who cleans up is not stuck with weekly inspections.
    pub attitude_recovery_per_day: f64,
    /// Multiplier on complaint effects without good landlordship (GDD: count double).
    pub landlordship_mult: f64,
    /// Goodwill the neighbours drift back to (70) and the drift per day (0.05).
    pub goodwill_baseline: (f64, f64),
    /// Goodwill change per guest-night (−0.02).
    pub goodwill_per_guest_night: f64,
    /// Goodwill change per night over the guest cap (−10).
    pub goodwill_over_cap: f64,
    /// Goodwill change per severity point of a new complaint (−2).
    pub goodwill_per_complaint: f64,
    /// Daily complaint chance per guest-night, scaled by `(100 − goodwill) / 50`.
    pub complaint_p_per_guest_night: f64,
    /// Complaint kinds neighbours raise.
    pub complaint_kinds: Vec<String>,
    /// Days after which an unanswered complaint lapses (30).
    pub complaint_expire_days: u32,
    /// Host minutes to talk to a neighbour (30) and the goodwill it earns (+5).
    pub talk: (u32, f64),
    /// Consecutive guest nights without a resident that count as whole-home rental (3).
    pub whole_home_nights: u32,
    /// Tourism pressure added each year (1.0).
    pub pressure_per_year: f64,
    /// Policy cards and the tourism pressure at which each is announced.
    pub policy_cards: Vec<(f64, PolicyCard)>,
    /// Days between announcing a policy card and it taking effect (one season, 91).
    pub policy_notice_days: u32,
}

impl RegulationTuning {
    /// Base fine and seriousness for a rule (€1,500, not serious, if not listed).
    pub fn fine_for(&self, rule: Rule) -> (Cents, bool) {
        self.rule_fines
            .iter()
            .find(|(r, _, _)| *r == rule)
            .map_or((Cents::euros(1500), false), |&(_, f, s)| (f, s))
    }

    /// Host minutes to complete a compliance item (0 if not listed).
    pub fn minutes_for(&self, item: ComplianceItem) -> u32 {
        self.compliance_minutes
            .iter()
            .find(|(i, _)| *i == item)
            .map_or(0, |&(_, m)| m)
    }
}

impl Default for RegulationTuning {
    fn default() -> Self {
        let e = Cents::euros;
        RegulationTuning {
            permit_paperwork_minutes: 120,
            permit_refusal_days: 365,
            compliance_minutes: vec![
                (ComplianceItem::RegistrationNumber, 15),
                (ComplianceItem::BusinessSetup, 120),
                (ComplianceItem::FoodHygiene, 60),
                (ComplianceItem::MusicLicence, 15),
                (ComplianceItem::GoodLandlordship, 30),
            ],
            delist_after_days: 3,
            rule_fines: vec![
                (Rule::NoPermit, e(4500), true),
                (Rule::NoRegistration, e(1500), false),
                (Rule::TooManyGuests, e(1500), false),
                (Rule::AreaCap, e(3000), false),
                (Rule::NoResident, e(3000), true),
                (Rule::Nachtregister, e(300), false),
                (Rule::FireSafety, e(1500), false),
                (Rule::FoodHygiene, e(1500), false),
                (Rule::Legionella, e(1500), false),
                (Rule::MusicLicence, e(500), false),
                (Rule::LodgingOnly, e(1500), false),
                (Rule::WholeHomeRental, e(9000), true),
                (Rule::NightCap, e(3000), false),
            ],
            repeat_window_days: 1461,
            withdraw_after_serious: 3,
            inspection_notice_days: 7,
            attitude_ref: 60.0,
            risky_build_p: 0.01,
            attitude_inspection: (5.0, -5.0),
            attitude_per_complaint: -1.0,
            attitude_recovery_per_day: 0.05,
            landlordship_mult: 2.0,
            goodwill_baseline: (70.0, 0.05),
            goodwill_per_guest_night: -0.02,
            goodwill_over_cap: -10.0,
            goodwill_per_complaint: -2.0,
            complaint_p_per_guest_night: 0.002,
            complaint_kinds: vec!["noise".into(), "parking".into(), "rubbish".into()],
            complaint_expire_days: 30,
            talk: (30, 5.0),
            whole_home_nights: 3,
            pressure_per_year: 1.0,
            policy_cards: vec![
                (2.0, PolicyCard::TouristTaxRise(50)),
                (3.0, PolicyCard::PermitQuota),
                (4.0, PolicyCard::NightCap(60)),
            ],
            policy_notice_days: 91,
        }
    }
}

impl Default for RulesTuning {
    fn default() -> Self {
        let e = Cents::euros;
        RulesTuning {
            permit: (e(400), 56),
            inspect_p: (0.004, 0.01, 0.03, 0.02),
            fines: (e(1500), e(9000), 1.5),
            kor: (e(20_000), e(16_000)),
            vat_bp: (2100, 900),
            income_brackets: vec![
                (e(38_883), 3575),
                (e(78_426), 3756),
                (Cents(i64::MAX), 4950),
            ],
            health_bp: 485,
            mkb_bp: 1270,
            self_employed_deduction: (e(1200), 1225.0),
            starter_deduction: e(2123),
            general_credit: e(1500),
            compliance_costs: vec![
                (ComplianceItem::RegistrationNumber, Cents::ZERO),
                (ComplianceItem::BusinessSetup, e(150)),
                (ComplianceItem::FoodHygiene, e(50)),
                (ComplianceItem::MusicLicence, e(120)),
                (ComplianceItem::GoodLandlordship, Cents::ZERO),
            ],
            breakfast_share_bp: 1000,
            input_vat_bp: vec![
                (Account::Breakfast, 900),
                (Account::Toiletries, 2100),
                (Account::Utilities, 2100),
                (Account::Laundry, 2100),
                (Account::Fixed, 2100),
                (Account::Maintenance, 2100),
                (Account::Upgrades, 2100),
            ],
            starter_years: 1,
            regulation: RegulationTuning::default(),
        }
    }
}
