//! Operations: the task board, who does what, paid help and stock. Owner: `sim-ops`.
//! GDD: "Operations: tasks, time and energy".

use crate::domain::house::{HouseSystem, Tier};
use crate::domain::stay::StayFactor;
use crate::ids::{BookingId, MemberId, RoomId, StaffId, TaskId};
use crate::time::Tick;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Kinds of task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TaskKind {
    /// Breakfast: 45 min + 15 min per guest, 07:30–10:00.
    Breakfast,
    /// Breakfast chat (player-chosen minutes).
    BreakfastChat,
    /// Check-in and nachtregister: 20 min in the arrival window.
    CheckIn,
    /// Turnover: 90 min (+20 en-suite), 11:00 to next arrival.
    Turnover,
    /// Laundry load: 20 min hands-on.
    Laundry,
    /// Mid-stay refresh for stays of 3+ nights: 20 min.
    MidStayRefresh,
    /// Shopping: 60 min twice a week.
    Shopping,
    /// Messages and admin.
    Messages,
    /// Maintenance on a system.
    Maintenance(HouseSystem),
    /// Paperwork (permit application, tax return…), hours set by the creator.
    Paperwork,
    /// Weekly kitchen hygiene clean (30 min).
    HygieneClean,
    /// Monthly legionella flush (15 min).
    LegionellaFlush,
}

/// Who does a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Worker {
    /// A household member (host, partner, teen).
    Member(MemberId),
    /// Paid staff.
    Staff(StaffId),
    /// An outside service (laundry service, contractor): no one's time.
    Service,
}

/// Task status.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TaskStatus {
    /// Waiting.
    Pending,
    /// Someone is on it.
    InProgress,
    /// Finished with a quality 0–10.
    Done {
        /// Quality 0–10.
        quality: f64,
        /// Finished after the deadline.
        late: bool,
    },
    /// Never done before it stopped mattering.
    Missed,
}

/// A task on the board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    /// Id.
    pub id: TaskId,
    /// Kind.
    pub kind: TaskKind,
    /// Booking it serves.
    pub booking: Option<BookingId>,
    /// Room it is in.
    pub room: Option<RoomId>,
    /// Can start at.
    pub earliest: Tick,
    /// Should be done by.
    pub deadline: Tick,
    /// Work needed in minutes at skill level 1 and full energy.
    pub work_min: u32,
    /// Work done so far, in the same base minutes (skill and energy change the rate).
    pub done_min: f64,
    /// Assigned worker (auto-assigned if None when it can start).
    pub assigned: Option<Worker>,
    /// Player pinned the assignment (auto-assign will not move it).
    pub pinned: bool,
    /// Status.
    pub status: TaskStatus,
    /// After this tick the task no longer matters and is marked [`TaskStatus::Missed`].
    pub expires: Tick,
    /// Quality lost before the work is judged (stock-outs), in points of 0–10.
    #[serde(default)]
    pub penalty: f64,
    /// The overdue notice was sent.
    #[serde(default)]
    pub overdue: bool,
}

impl Task {
    /// True while the task still needs work.
    pub fn is_open(&self) -> bool {
        matches!(self.status, TaskStatus::Pending | TaskStatus::InProgress)
    }
}

/// Kinds of paid help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HelpKind {
    /// Cleaner €22/h.
    Cleaner,
    /// Innsitter €180/day (counts as resident).
    Innsitter,
}

/// A hired helper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Staff {
    /// Id.
    pub id: StaffId,
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: HelpKind,
    /// Skill 1–5.
    pub skill: u8,
    /// Chance to show up, 0.90–0.98.
    pub reliability: f64,
    /// Hourly or daily rate in cents.
    pub rate_cents: i64,
}

/// Stock levels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Stock {
    /// Clean linen sets.
    pub linen_clean: u32,
    /// Dirty linen sets waiting for laundry.
    pub linen_dirty: u32,
    /// Breakfast food in guest-mornings; perishable.
    pub breakfast_portions: u32,
    /// Days since breakfast food was bought.
    pub breakfast_age_days: u32,
    /// Toiletry kits.
    pub toiletries: u32,
}

/// A stay sample waiting for its stay record to open (the record opens in `sim-stay`
/// after the check-in task sets the booking `CheckedIn`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingSample {
    /// Booking.
    pub booking: BookingId,
    /// Factor.
    pub factor: StayFactor,
    /// Value 0–10.
    pub value: f64,
    /// Weight (1.5 for the peak-end samples).
    pub weight: f64,
}

/// Saved ops state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpsState {
    /// The task board (open and recently finished).
    pub tasks: BTreeMap<TaskId, Task>,
    /// Hired help.
    pub staff: Vec<Staff>,
    /// Stock.
    pub stock: Stock,
    /// Breakfast menu tier.
    pub breakfast_tier: Tier,
    /// Toiletries tier.
    pub toiletries_tier: Tier,
    /// Minutes of breakfast chat per guest-morning the host aims for.
    pub chat_minutes: u32,
    /// Laundry service on.
    pub laundry_service: bool,
    /// Grocery delivery on (€7, no shopping trips).
    pub grocery_delivery: bool,
    /// Candidates the player can hire, drawn at the start of the game.
    pub pool: Vec<Staff>,
    /// Staff who did not show up today.
    pub absent: BTreeSet<StaffId>,
    /// The teen skips jobs today.
    pub teen_absent: bool,
    /// Bookings whose per-booking message task was created.
    pub seen: BTreeSet<BookingId>,
    /// Stay samples waiting for their stay record to open.
    pub outbox: Vec<PendingSample>,
    /// Minutes each helper worked today (paid at day end).
    pub staff_minutes: BTreeMap<StaffId, u32>,
    /// Standing choices: who should usually do each kind of task. They get the task first
    /// when they are free; if not, the board falls back to the usual order.
    pub usual: BTreeMap<TaskKind, Worker>,
}

impl Default for OpsState {
    fn default() -> Self {
        OpsState {
            tasks: BTreeMap::new(),
            staff: Vec::new(),
            stock: Stock::default(),
            breakfast_tier: Tier::Good,
            toiletries_tier: Tier::Basic,
            chat_minutes: 10,
            laundry_service: false,
            grocery_delivery: false,
            pool: Vec::new(),
            absent: BTreeSet::new(),
            teen_absent: false,
            seen: BTreeSet::new(),
            outbox: Vec::new(),
            staff_minutes: BTreeMap::new(),
            usual: BTreeMap::new(),
        }
    }
}

/// Player commands for operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OpsCommand {
    /// Assign (and pin) a task to a worker.
    Assign {
        /// Task.
        task: TaskId,
        /// Worker.
        worker: Worker,
    },
    /// Unpin a task: the board picks who does it again.
    Unassign(TaskId),
    /// Choose who usually does a kind of task (`None`: let the board decide).
    SetUsual {
        /// Kind of task.
        kind: TaskKind,
        /// Worker, or `None` for automatic.
        worker: Option<Worker>,
    },
    /// Set the breakfast menu tier.
    SetBreakfastTier(Tier),
    /// Set the toiletries tier.
    SetToiletriesTier(Tier),
    /// Set breakfast chat minutes per guest-morning.
    SetChatMinutes(u32),
    /// Hire help of a kind (picked from the seeded pool).
    Hire(HelpKind),
    /// Let a helper go.
    Fire(StaffId),
    /// Laundry service on/off.
    SetLaundryService(bool),
    /// Grocery delivery on/off.
    SetGroceryDelivery(bool),
}

/// Events emitted by ops.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OpsEvent {
    /// Task created.
    TaskCreated(TaskId),
    /// Task finished.
    TaskDone {
        /// Task.
        task: TaskId,
        /// Quality 0–10.
        quality: f64,
    },
    /// Task passed its deadline.
    TaskOverdue(TaskId),
    /// A worker made a mistake on a finished task, costing it quality.
    Mistake {
        /// Task.
        task: TaskId,
        /// Who did the task.
        worker: Worker,
        /// The host's energy when the host did it (`None` for anyone else). Low energy
        /// raises the mistake chance.
        energy: Option<f64>,
    },
    /// Ran out of something.
    StockOut(String),
    /// A helper did not show up.
    NoShowStaff(StaffId),
    /// The host is out (burnout or day off) and nobody else can do this task: hire help
    /// or cancel the booking.
    Uncovered(TaskId),
    /// A check-in task finished and the booking is now checked in.
    CheckedIn(BookingId),
}

/// Ops tuning: task durations in minutes and help costs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpsTuning {
    /// Breakfast base minutes.
    pub breakfast_base_min: u32,
    /// Breakfast minutes per guest.
    pub breakfast_per_guest_min: u32,
    /// Check-in minutes.
    pub check_in_min: u32,
    /// Turnover minutes.
    pub turnover_min: u32,
    /// Extra turnover minutes for en-suite.
    pub turnover_en_suite_min: u32,
    /// Laundry hands-on minutes per load.
    pub laundry_min: u32,
    /// Mid-stay refresh minutes.
    pub refresh_min: u32,
    /// Shopping minutes.
    pub shopping_min: u32,
    /// Messages minutes per booking.
    pub messages_per_booking_min: u32,
    /// Base task error chance (0.02) and per energy point under 50 (0.003).
    pub error_chance: (f64, f64),
    /// Breakfast food cost per guest per tier (cents).
    pub breakfast_cost: [i64; 3],
    /// Toiletries cost per guest-night per tier (cents).
    pub toiletries_cost: [i64; 3],
    /// Laundry DIY cost per turnover (cents).
    pub laundry_diy_cost: i64,
    /// Laundry service cost per turnover (cents).
    pub laundry_service_cost: i64,
    /// Cleaner rate per hour (cents).
    pub cleaner_rate: i64,
    /// Innsitter rate per day (cents).
    pub innsitter_rate: i64,
    /// Grocery delivery fee (cents).
    pub delivery_fee: i64,
    /// Breakfast window: earliest start and deadline as (hour, minute) (07:30–10:00).
    pub breakfast_window: ((u32, u32), (u32, u32)),
    /// Hour after which an unserved breakfast is missed (11).
    pub breakfast_expire_hour: u32,
    /// Guest arrival window in whole hours (15–20); each arrival time is drawn in it.
    pub arrival_window: (u32, u32),
    /// Minutes a guest may wait at the door before the check-in counts as late.
    pub check_in_grace_min: u32,
    /// Hour after which a check-in task is missed (23; `sim-demand` checks the guest in).
    pub check_in_expire_hour: u32,
    /// Check-out hour: turnover can start (11).
    pub checkout_hour: u32,
    /// Hour on the next arrival day by which the turnover should be done (15).
    pub turnover_deadline_hour: u32,
    /// A mid-stay refresh every this many nights for stays of at least as many (3).
    pub refresh_every_nights: u32,
    /// Refresh window in whole hours (10–17).
    pub refresh_window: (u32, u32),
    /// Laundry loads per turnover (2).
    pub laundry_loads_per_turnover: u32,
    /// Days to get the laundry done (1).
    pub laundry_days: u32,
    /// Shopping window in whole hours (10–18).
    pub shopping_window: (u32, u32),
    /// Breakfast food keeps this many days (3); shopping buys for that many mornings.
    pub breakfast_shelf_days: u32,
    /// Messages and admin minutes per day while there are bookings (20).
    pub messages_per_day_min: u32,
    /// Hours to answer a booking's messages before it counts as slow (12).
    pub messages_reply_hours: u32,
    /// Hours the household is up and working (07–23).
    pub work_hours: (u32, u32),
    /// Partner's job hours on working days (09–17).
    pub partner_job_hours: (u32, u32),
    /// Working days of a part-time partner, from Monday (3).
    pub partner_part_time_days: u32,
    /// Partner harmony from which they volunteer (70) and under which they refuse (40).
    pub partner_harmony: (f64, f64),
    /// Partner Attention lost per hour of B&B work they do not enjoy (not a GDD number).
    pub partner_attention_per_hour: f64,
    /// Teen school hours on weekdays (08–15).
    pub teen_school_hours: (u32, u32),
    /// Chance the teen shows up for a day of jobs (0.85).
    pub teen_reliability: f64,
    /// Skill levels 1–5: partner, partner on breakfast with the Cook trait, teen, teen with
    /// the Entrepreneur trait, an outside service.
    pub helper_skill: [u8; 5],
    /// Task quality at skill level 1 (7.0) and per extra level (0.6).
    pub quality_skill: (f64, f64),
    /// Work slows below this energy (50) by up to this share at energy 0 (0.3).
    pub energy_slowdown: (f64, f64),
    /// Quality lost when a task finishes after its deadline (1.5).
    pub late_penalty: f64,
    /// Quality lost by a mistake (2.0).
    pub mistake_penalty: f64,
    /// Quality lost by a stock-out (3.0).
    pub stockout_penalty: f64,
    /// Breakfast sample for a breakfast that never came (2.0).
    pub missed_breakfast_quality: f64,
    /// Breakfast quality change per menu tier (Basic, Good, Premium).
    pub breakfast_tier_bonus: [f64; 3],
    /// Clean linen sets at the start (4).
    pub start_linen_sets: u32,
    /// Hiring pool: candidates per kind (3).
    pub pool_per_kind: u32,
    /// Cleaner skill range (1–5).
    pub cleaner_skill: (u8, u8),
    /// Cleaner reliability range (0.90–0.98).
    pub cleaner_reliability: (f64, f64),
    /// Innsitter skill (3) and reliability (0.95).
    pub innsitter: (u8, f64),
    /// Laundry service reliability (0.97).
    pub laundry_service_reliability: f64,
    /// Hours paid help works (08–20; the innsitter covers the work hours).
    pub staff_hours: (u32, u32),
    /// Days finished tasks stay on the board (2).
    pub keep_done_days: u32,
    /// Most breakfast-chat minutes per guest-morning the player can set (30).
    pub chat_max_min: u32,
    /// Energy under which each point adds to the mistake chance (50).
    pub mistake_energy_below: f64,
}

impl Default for OpsTuning {
    fn default() -> Self {
        OpsTuning {
            breakfast_base_min: 45,
            breakfast_per_guest_min: 15,
            check_in_min: 20,
            turnover_min: 90,
            turnover_en_suite_min: 20,
            laundry_min: 20,
            refresh_min: 20,
            shopping_min: 60,
            messages_per_booking_min: 10,
            error_chance: (0.02, 0.003),
            breakfast_cost: [400, 600, 900],
            toiletries_cost: [150, 250, 400],
            laundry_diy_cost: 900,
            laundry_service_cost: 1600,
            cleaner_rate: 2200,
            innsitter_rate: 18_000,
            delivery_fee: 700,
            breakfast_window: ((7, 30), (10, 0)),
            breakfast_expire_hour: 11,
            arrival_window: (15, 20),
            check_in_grace_min: 10,
            check_in_expire_hour: 23,
            checkout_hour: 11,
            turnover_deadline_hour: 15,
            refresh_every_nights: 3,
            refresh_window: (10, 17),
            laundry_loads_per_turnover: 2,
            laundry_days: 1,
            shopping_window: (10, 18),
            breakfast_shelf_days: 3,
            messages_per_day_min: 20,
            messages_reply_hours: 12,
            work_hours: (7, 23),
            partner_job_hours: (9, 17),
            partner_part_time_days: 3,
            partner_harmony: (70.0, 40.0),
            partner_attention_per_hour: 1.0,
            teen_school_hours: (8, 15),
            teen_reliability: 0.85,
            helper_skill: [2, 4, 1, 3, 3],
            quality_skill: (7.0, 0.6),
            energy_slowdown: (50.0, 0.3),
            late_penalty: 1.5,
            mistake_penalty: 2.0,
            stockout_penalty: 3.0,
            missed_breakfast_quality: 2.0,
            breakfast_tier_bonus: [-1.0, 0.0, 1.0],
            start_linen_sets: 4,
            pool_per_kind: 3,
            cleaner_skill: (1, 5),
            cleaner_reliability: (0.90, 0.98),
            innsitter: (3, 0.95),
            laundry_service_reliability: 0.97,
            staff_hours: (8, 20),
            keep_done_days: 2,
            chat_max_min: 30,
            mistake_energy_below: 50.0,
        }
    }
}
