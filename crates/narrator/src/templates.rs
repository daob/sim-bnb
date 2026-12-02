//! Hand-written templates with slots: the text every request gets first, and the fallback
//! when the model is off, slow or fails validation. Ticket NAR-1 writes several variants per
//! kind and a phrase per fact tag.

use crate::{NarrationCard, NarrationText};
use sim_core::domain::stay::FactTag;
use sim_core::narration::ScoreBand;

/// A short phrase for a fact tag (used in template reviews).
pub fn tag_phrase(tag: FactTag) -> &'static str {
    use FactTag::*;
    match tag {
        Spotless => "the room was spotless",
        Dusty => "the room could have been cleaner",
        ComfyBed => "the bed was really comfortable",
        TooHot => "the room was too warm",
        TooCold => "the room was a bit cold",
        GreatBreakfast => "breakfast was lovely",
        EarlyBreakfast => "breakfast was ready early for us",
        LateBreakfast => "breakfast came late",
        DietMet => "they took care of my diet",
        DietMissed => "my diet was not really catered for",
        FriendlyHost => "the host was very friendly",
        FeltLikeFriend => "it felt like visiting a friend",
        SlowReplies => "replies were slow",
        CheckInWait => "we had to wait at check-in",
        QuietNights => "the nights were quiet",
        ThinWalls => "the walls are a bit thin",
        NoisyKids => "the kids were loud in the morning",
        FastWifi => "the wifi was fast",
        WeakWifi => "the wifi was weak",
        ColdShower => "the shower ran cold",
        Leak => "there was a leak in the bathroom",
        SharedBathroom => "sharing the bathroom was awkward",
        Bikes => "the bikes were great",
        EasyTransit => "getting to the centre was easy",
        GreatTip => "the local tips were great",
        KeukenhofTip => "the Keukenhof tip was perfect",
        TicketTip => "the host reminded us to book tickets early",
        MissedAttraction => "we missed out on tickets",
        Cat => "the cat was adorable",
        CatAllergy => "the cat set off my allergy",
        LovelyKids => "the children were lovely",
        GoodValue => "good value",
        Overpriced => "a bit pricey for what you get",
        Surprise => "there was a sweet surprise",
        HandledWell => "a problem was handled well",
        Terrace => "breakfast on the terrace was a treat",
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Render the template text for a card. `variant` picks among variants deterministically.
pub fn render(card: &NarrationCard, variant: u64) -> NarrationText {
    let _ = variant;
    match card {
        NarrationCard::Review { band, tags, .. } => {
            let title = match band {
                ScoreBand::Bad => "Disappointing stay",
                ScoreBand::Mixed => "Mixed feelings",
                ScoreBand::Good => "Nice stay",
                ScoreBand::Great => "Lovely B&B",
                ScoreBand::Superb => "Like a home from home",
            };
            let body = tags
                .iter()
                .map(|t| cap(tag_phrase(*t)))
                .collect::<Vec<_>>()
                .join(". ");
            NarrationText {
                title: Some(title.into()),
                body: if body.is_empty() {
                    "We had a pleasant stay.".into()
                } else {
                    format!("{body}.")
                },
            }
        }
        NarrationCard::GuestBio { guest, .. } => NarrationText {
            title: None,
            body: format!("{} is visiting the Amsterdam area.", guest.first_name),
        },
        NarrationCard::GuestMessage { guest, .. } => NarrationText {
            title: None,
            body: format!(
                "Hi! {} here. Looking forward to our stay.",
                guest.first_name
            ),
        },
        NarrationCard::BreakfastChat { .. } => NarrationText {
            title: None,
            body: "Good morning! This smells wonderful.".into(),
        },
        NarrationCard::TipAnswer { facts, .. } => NarrationText {
            title: None,
            body: facts.join(" "),
        },
        NarrationCard::FamilyLine { name, .. } => NarrationText {
            title: None,
            body: format!("{name} gives you a look."),
        },
        NarrationCard::EventFlavour { card, .. } => NarrationText {
            title: Some(card.replace('_', " ")),
            body: "Something happened at the B&B.".into(),
        },
        NarrationCard::Letter {
            subject,
            fine_euros,
            ..
        } => NarrationText {
            title: Some(format!("About: {}", subject.replace('_', " "))),
            body: match fine_euros {
                Some(f) => format!("Dear host, we must issue a fine of €{f}. Kind regards."),
                None => "Dear host, please take note. Kind regards.".into(),
            },
        },
        NarrationCard::Epilogue { year, .. } => NarrationText {
            title: None,
            body: format!("And so year {year} came to an end at the B&B."),
        },
    }
}
