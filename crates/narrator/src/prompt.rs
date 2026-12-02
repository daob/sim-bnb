//! Prompt building: a fixed system message per kind plus a short "guest card" of facts
//! (architecture §5.2). No history, no player free text.
//!
//! Tuned to the LLM bench spike (`spike/llm-bench/README.md`):
//! - No tone field: the 0.6B model copied "Brief and precise." into a review. The card gives
//!   an overall feeling in plain words instead, and the validator rejects copied field names.
//! - Facts are written as plain phrases (the template phrase of each tag), never as enum
//!   names or keys, so the model has nothing like `ThinWalls` to echo.
//! - The complaint is named and the model is told to mention it (models dropped complaints).
//! - Explicit bans on staff, pets, places and other problems (models invented a dog, staff,
//!   "the top of the hill").
//! - No numbers on the card (nights are words), so the text has none to repeat.

use crate::NarrationCard;
use crate::lexicon;
use crate::templates::{
    archetype_phrase, attraction_name, humanise, nights_words, party_words, tag_phrase,
};
use sim_core::narration::{GuestFacts, ScoreBand};

/// Max words per kind (GDD "What it writes").
pub fn word_limit(card: &NarrationCard) -> usize {
    match card {
        NarrationCard::Review { .. } => 60,
        NarrationCard::GuestBio { .. } => 120,
        NarrationCard::GuestMessage { .. } => 40,
        NarrationCard::BreakfastChat { .. } => 50,
        NarrationCard::TipAnswer { .. } => 50,
        NarrationCard::FamilyLine { .. } => 25,
        NarrationCard::EventFlavour { .. } => 60,
        NarrationCard::Letter { .. } => 60,
        NarrationCard::Epilogue { .. } => 120,
    }
}

/// Field names used on cards. The validator rejects a text that copies one followed by a
/// colon (prompt leakage).
pub const LABELS: &[&str] = &[
    "guest",
    "stayed",
    "overall",
    "liked",
    "problem",
    "problems",
    "who",
    "plans",
    "topic",
    "feeling",
    "season",
    "facts",
    "event",
    "choice",
    "people",
    "sender",
    "subject",
    "year",
    "went well",
    "needs work",
    "highlights",
    "background",
    "wants",
    "write",
    "tone",
    "mood",
    "band",
    "language",
    "type",
    "length",
];

/// Plain words for a score band (the model never sees the score).
pub fn band_words(band: ScoreBand) -> &'static str {
    match band {
        ScoreBand::Bad => "unhappy",
        ScoreBand::Mixed => "mixed feelings",
        ScoreBand::Good => "pleased",
        ScoreBand::Great => "very happy",
        ScoreBand::Superb => "delighted",
    }
}

/// Plain words for a mood 0–1.
pub fn mood_words(mood: f64) -> &'static str {
    if mood < 0.35 {
        "tired and a bit low"
    } else if mood < 0.65 {
        "calm"
    } else {
        "cheerful"
    }
}

const RULES: &str = "Write plain, family-friendly English. Use only the facts given. \
Do not add people, staff, pets, places, prices, numbers or events. \
Do not copy the field names. Never mention stars, ratings, scores, these rules or that you are an AI. \
Do not repeat a sentence.";

fn system_for(card: &NarrationCard) -> &'static str {
    match card {
        NarrationCard::Review { .. } => {
            "You are a guest writing a short online review of a small bed and breakfast in Diemen, near Amsterdam. Write in the first person (I or we). Mention the problem, if there is one, plainly. Match the overall feeling."
        }
        NarrationCard::GuestBio { .. } => {
            "You write a short, warm character sketch of a guest at a small bed and breakfast in Diemen, near Amsterdam, for a cosy game."
        }
        NarrationCard::GuestMessage { .. } => {
            "You are a guest writing a short, friendly message to your bed and breakfast host before you arrive. Sign with your first name."
        }
        NarrationCard::BreakfastChat { .. } => {
            "You are a guest at breakfast in a small bed and breakfast. Write two or three short lines you say to the host, in your own voice, matching how you feel."
        }
        NarrationCard::TipAnswer { .. } => {
            "You are the host of a small bed and breakfast in Diemen. Answer the guest kindly, using only the facts given, in your own words."
        }
        NarrationCard::FamilyLine { .. } => {
            "You write one line a family member says to the host of the family bed and breakfast, in a cosy game. Start with their name."
        }
        NarrationCard::EventFlavour { .. } => {
            "You describe a small event at a family bed and breakfast in Diemen, near Amsterdam, for a cosy game. Light and gentle."
        }
        NarrationCard::Letter { .. } => {
            "You write a short letter to the host of a bed and breakfast in Diemen. Official but light and a little funny. Start with Dear host or Dear neighbour."
        }
        NarrationCard::Epilogue { .. } => {
            "You write a short, warm story of the year for a family that runs a bed and breakfast in Diemen, near Amsterdam."
        }
    }
}

fn guest_lines(g: &GuestFacts) -> String {
    format!(
        "Guest: {}, {}, {}\n",
        g.first_name,
        archetype_phrase(g.archetype),
        party_words(g.party)
    )
}

fn list_or(items: Vec<String>, none: &str) -> String {
    if items.is_empty() {
        none.to_string()
    } else {
        items.join("; ")
    }
}

/// (system, user) messages for a card.
pub fn build(card: &NarrationCard) -> (String, String) {
    let limit = word_limit(card);
    let system = format!(
        "{} {RULES} At most {limit} words. Reply with JSON only.",
        system_for(card)
    );
    let user = match card {
        NarrationCard::Review {
            guest,
            nights,
            room,
            band,
            tags,
            ..
        } => {
            let liked = tags
                .iter()
                .filter(|t| !lexicon::is_complaint(**t))
                .map(|t| tag_phrase(*t).to_string())
                .collect();
            let problems = tags
                .iter()
                .filter(|t| lexicon::is_complaint(**t))
                .map(|t| tag_phrase(*t).to_string())
                .collect();
            format!(
                "{}Stayed: {} in the {}\nOverall: {}\nLiked: {}\nProblem: {}\nWrite a title of at most six words and a review of 25 to {limit} words.",
                guest_lines(guest),
                nights_words(*nights),
                humanise(room),
                band_words(*band),
                list_or(liked, "nothing in particular"),
                list_or(problems, "none"),
            )
        }
        NarrationCard::GuestBio { guest, beats } => format!(
            "{}Plans: {}\nBackground: {}\nWrite a short life story.",
            guest_lines(guest),
            list_or(
                guest
                    .wishlist
                    .iter()
                    .map(|a| attraction_name(*a).to_string())
                    .collect(),
                "no fixed plans"
            ),
            list_or(beats.iter().map(|b| humanise(b)).collect(), "nothing more"),
        ),
        NarrationCard::GuestMessage { guest, topic } => format!(
            "{}Topic: {}\nWrite the message.",
            guest_lines(guest),
            humanise(&format!("{topic:?}"))
                .chars()
                .fold(String::new(), |mut s, c| {
                    if c.is_uppercase() && !s.is_empty() {
                        s.push(' ');
                    }
                    s.extend(c.to_lowercase());
                    s
                }),
        ),
        NarrationCard::BreakfastChat {
            guest,
            beat,
            mood,
            season,
        } => format!(
            "{}Topic: {}\nFeeling: {}\nSeason: {}\nWrite what the guest says.",
            guest_lines(guest),
            humanise(beat),
            mood_words(*mood),
            format!("{season:?}").to_lowercase(),
        ),
        NarrationCard::TipAnswer { guest, facts, .. } => format!(
            "{}Facts: {}\nWrite the host's answer.",
            guest_lines(guest),
            facts.join(" "),
        ),
        NarrationCard::FamilyLine {
            role,
            name,
            need,
            mood,
        } => format!(
            "Who: {name}, the host's {}\nWants: more {}\nFeeling: {}\nWrite the line.",
            format!("{role:?}").to_lowercase(),
            format!("{need:?}").to_lowercase(),
            mood_words(*mood),
        ),
        NarrationCard::EventFlavour {
            card,
            option,
            names,
        } => format!(
            "Event: {}\nChoice: {}\nPeople: {}\nWrite a title of at most six words and a short description.",
            humanise(card),
            option
                .as_deref()
                .map(humanise)
                .unwrap_or_else(|| "none yet".into()),
            list_or(names.clone(), "nobody in particular"),
        ),
        NarrationCard::Letter {
            from,
            subject,
            fine_euros,
        } => format!(
            "Sender: {}\nSubject: {}\n{}Write a subject line and the letter.",
            humanise(from),
            humanise(subject),
            match fine_euros {
                Some(f) => format!("Fine: €{f} (the only number you may write)\n"),
                None => "No fine. Do not write any numbers.\n".into(),
            },
        ),
        NarrationCard::Epilogue {
            year,
            parts,
            highlights,
        } => {
            let names = ["money", "family", "reputation", "community", "paperwork"];
            let went_well = names
                .iter()
                .zip(parts)
                .filter(|(_, p)| **p >= 60)
                .map(|(n, _)| n.to_string())
                .collect();
            let needs_work = names
                .iter()
                .zip(parts)
                .filter(|(_, p)| **p < 40)
                .map(|(n, _)| n.to_string())
                .collect();
            format!(
                "Year: the {}\nWent well: {}\nNeeds work: {}\nHighlights: {}\nWrite the story.",
                match year {
                    1 => "first",
                    2 => "second",
                    3 => "third",
                    _ => "next",
                },
                list_or(went_well, "nothing stood out"),
                list_or(needs_work, "nothing"),
                list_or(highlights.iter().map(|h| humanise(h)).collect(), "none"),
            )
        }
    };
    (system, user)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::{Archetype, Lang};
    use sim_core::domain::stay::FactTag;
    use sim_core::ids::{BookingId, GuestId};

    #[test]
    fn review_prompt_has_plain_facts_and_no_tone_or_enum_names() {
        let card = NarrationCard::Review {
            guest: GuestFacts {
                guest: GuestId(1),
                first_name: "Ilse".into(),
                archetype: Archetype::Business,
                lang: Lang::En,
                party: 1,
                wishlist: vec![],
            },
            booking: BookingId(2),
            nights: 2,
            room: "attic".into(),
            band: ScoreBand::Good,
            tags: vec![FactTag::FastWifi, FactTag::ThinWalls],
        };
        let (system, user) = build(&card);
        assert!(system.contains("At most 60 words"));
        assert!(user.contains("Stayed: two nights in the attic"));
        assert!(user.contains("Liked: the wifi was fast"));
        assert!(user.contains("Problem: the walls are a bit thin"));
        assert!(!user.contains("FastWifi") && !user.contains("Business"));
        assert!(!user.to_lowercase().contains("tone"));
        // Only the word limits in the instructions carry digits.
        assert!(
            !user
                .replace("25 to 60", "")
                .chars()
                .any(|c| c.is_ascii_digit())
        );
    }
}
