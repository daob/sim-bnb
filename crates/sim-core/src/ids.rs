//! Typed ids. Each is a `u32` newtype so a `GuestId` can never be passed as a `RoomId`.
//! Allocate new ids with [`IdAlloc`], which lives in the [`World`](crate::World) and is saved.

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u32);
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}#{}", stringify!($name), self.0)
            }
        }
    )*};
}

id_type!(
    /// A guest (one person who books; their party travels with them).
    GuestId,
    /// A booking request (before it becomes a booking).
    RequestId,
    /// A confirmed booking.
    BookingId,
    /// A space in the house (guest room, family room, shared space).
    RoomId,
    /// A household member (host, partner, children).
    MemberId,
    /// A paid helper (cleaner, innsitter).
    StaffId,
    /// A task on the task board.
    TaskId,
    /// A published review.
    ReviewId,
    /// A drawn event card instance (a decision the player may need to make).
    CardInstanceId,
    /// A narration request (the narrator keys its text by this).
    NarrationId,
    /// An open neighbour or municipality complaint.
    ComplaintId,
);

/// Monotonic id allocator. One counter for all id kinds keeps it simple and stable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdAlloc {
    next: u32,
}

impl IdAlloc {
    /// Next raw id.
    pub fn next_raw(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
    /// Next guest id.
    pub fn guest(&mut self) -> GuestId {
        GuestId(self.next_raw())
    }
    /// Next request id.
    pub fn request(&mut self) -> RequestId {
        RequestId(self.next_raw())
    }
    /// Next booking id.
    pub fn booking(&mut self) -> BookingId {
        BookingId(self.next_raw())
    }
    /// Next room id.
    pub fn room(&mut self) -> RoomId {
        RoomId(self.next_raw())
    }
    /// Next member id.
    pub fn member(&mut self) -> MemberId {
        MemberId(self.next_raw())
    }
    /// Next staff id.
    pub fn staff(&mut self) -> StaffId {
        StaffId(self.next_raw())
    }
    /// Next task id.
    pub fn task(&mut self) -> TaskId {
        TaskId(self.next_raw())
    }
    /// Next review id.
    pub fn review(&mut self) -> ReviewId {
        ReviewId(self.next_raw())
    }
    /// Next card instance id.
    pub fn card(&mut self) -> CardInstanceId {
        CardInstanceId(self.next_raw())
    }
    /// Next narration id.
    pub fn narration(&mut self) -> NarrationId {
        NarrationId(self.next_raw())
    }
    /// Next complaint id.
    pub fn complaint(&mut self) -> ComplaintId {
        ComplaintId(self.next_raw())
    }
}
