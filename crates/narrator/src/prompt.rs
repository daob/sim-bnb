//! Prompt building: a fixed system message per kind plus a short "guest card" of facts.
//! No history, no player free text. Ticket NAR-1 tunes these against the bench.

use crate::NarrationCard;
use sim_core::narration::GuestFacts;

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

fn guest_lines(g: &GuestFacts) -> String {
    format!(
        "name: {}\ntype: {:?}\nlanguage: {:?}\nparty: {}\n",
        g.first_name, g.archetype, g.lang, g.party
    )
}

/// (system, user) messages for a card.
pub fn build(card: &NarrationCard) -> (String, String) {
    let limit = word_limit(card);
    let base = format!(
        "You write short, friendly text for a cosy game about a bed and breakfast near Amsterdam. \
         Use only the facts given. Do not add places, people, numbers or events. \
         At most {limit} words. Reply with JSON only."
    );
    let user = match card {
        NarrationCard::Review {
            guest,
            nights,
            room,
            band,
            tags,
            ..
        } => format!(
            "Write a guest review.\n{}nights: {nights}\nroom: {room}\nmood: {band:?}\nmention: {tags:?}\n",
            guest_lines(guest)
        ),
        NarrationCard::GuestBio { guest, beats } => {
            format!(
                "Write a short life story.\n{}beats: {beats:?}\n",
                guest_lines(guest)
            )
        }
        NarrationCard::GuestMessage { guest, topic } => format!(
            "Write the guest's message to the host before arrival.\n{}topic: {topic:?}\n",
            guest_lines(guest)
        ),
        NarrationCard::BreakfastChat {
            guest, beat, mood, ..
        } => format!(
            "Write two or three lines the guest says at breakfast.\n{}topic: {beat}\nmood: {mood:.1}\n",
            guest_lines(guest)
        ),
        NarrationCard::TipAnswer { guest, facts, .. } => format!(
            "Write the host's answer to the guest, using only these facts.\n{}facts: {facts:?}\n",
            guest_lines(guest)
        ),
        NarrationCard::FamilyLine {
            role,
            name,
            need,
            mood,
        } => format!(
            "Write one line of dialogue.\nwho: {name} ({role:?})\nabout: {need:?}\nmood: {mood:.1}\n"
        ),
        NarrationCard::EventFlavour {
            card,
            option,
            names,
        } => {
            format!("Describe this event.\nevent: {card}\nchoice: {option:?}\npeople: {names:?}\n")
        }
        NarrationCard::Letter {
            from,
            subject,
            fine_euros,
        } => format!(
            "Write a short letter, official but light.\nfrom: {from}\nabout: {subject}\nfine: {fine_euros:?}\n"
        ),
        NarrationCard::Epilogue {
            year,
            parts,
            highlights,
        } => format!(
            "Write a short story of the year.\nyear: {year}\nscores (money, family, reputation, community, compliance): {parts:?}\nhighlights: {highlights:?}\n"
        ),
    };
    (base, user)
}
