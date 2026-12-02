//! JSON schemas for grammar-constrained decoding. Every kind returns an object with an
//! optional `title` and a required `body`.

use crate::NarrationCard;
use serde_json::{Value, json};

/// Whether a kind has a title/subject/headline field.
pub fn has_title(card: &NarrationCard) -> bool {
    matches!(
        card,
        NarrationCard::Review { .. }
            | NarrationCard::EventFlavour { .. }
            | NarrationCard::Letter { .. }
    )
}

/// Schema for a card.
pub fn for_card(card: &NarrationCard) -> Value {
    let chars = crate::prompt::word_limit(card) * 8;
    if has_title(card) {
        json!({
            "type": "object",
            "properties": {
                "title": {"type": "string", "maxLength": 60},
                "body": {"type": "string", "maxLength": chars}
            },
            "required": ["title", "body"],
            "additionalProperties": false
        })
    } else {
        json!({
            "type": "object",
            "properties": {"body": {"type": "string", "maxLength": chars}},
            "required": ["body"],
            "additionalProperties": false
        })
    }
}
