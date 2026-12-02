//! Operations: the task board, who does what, paid help and stock. Owner: `sim-ops`.
//! GDD: "Operations: tasks, time and energy".

use crate::domain::house::{HouseSystem, Tier};
use crate::ids::{BookingId, MemberId, RoomId, StaffId, TaskId};
use crate::time::Tick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    /// Work needed in ticks (before skill modifiers).
    pub work_ticks: u32,
    /// Work done so far in ticks.
    pub done_ticks: u32,
    /// Assigned worker (auto-assigned if None when it can start).
    pub assigned: Option<Worker>,
    /// Player pinned the assignment (auto-assign will not move it).
    pub pinned: bool,
    /// Status.
    pub status: TaskStatus,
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

/// Saved ops state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// A worker made a mistake.
    Mistake(TaskId),
    /// Ran out of something.
    StockOut(String),
    /// A helper did not show up.
    NoShowStaff(StaffId),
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
        }
    }
}
