//! Regulation, inspections, complaints, tourist tax, VAT/KOR and income tax.
//! Owner: `sim-rules`. GDD: "Rules and regulation", "Economy" (VAT and the KOR cliff,
//! Income tax).

use crate::ids::{BookingId, ComplaintId};
use crate::money::{Account, Cents};
use crate::time::Day;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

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
        }
    }
}
