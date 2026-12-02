//! The event deck, loaded from `data/events.ron` (ticket EVT-1 fills it with 20+ cards).

use crate::ContentError;
use sim_core::domain::events::EventCard;

/// Raw event deck.
pub const EVENTS_RON: &str = include_str!("../data/events.ron");

/// Parse the embedded event deck.
pub fn event_deck() -> Result<Vec<EventCard>, ContentError> {
    ron::from_str(EVENTS_RON).map_err(|e| ContentError(e.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn deck_parses() {
        let deck = super::event_deck().expect("events.ron parses");
        let mut keys: Vec<_> = deck.iter().map(|c| c.key.clone()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), deck.len(), "card keys must be unique");
    }
}
