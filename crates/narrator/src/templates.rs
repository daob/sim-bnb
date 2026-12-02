//! Hand-written templates with slots: the text every request gets first, and the fallback
//! when the model is off, slow or fails validation (architecture §5.3 step 5).
//!
//! Every kind has at least [`VARIANTS`] variants, picked by the `variant` argument (the
//! harness passes the request id). Every template passes the validator for every card; the
//! test `every_template_passes_the_validator` checks all kinds, bands, tags and variants.
//! Templates never write digits except numbers the card itself holds (a letter's fine, a tip
//! fact), and only use names from the card or the landmark whitelist.

use crate::{NarrationCard, NarrationText, lexicon};
use sim_core::domain::guests::{Archetype, Attraction, MessageTopic};
use sim_core::domain::household::Need;
use sim_core::domain::stay::FactTag;
use sim_core::narration::{GuestFacts, ScoreBand};

/// Minimum number of variants per kind.
pub const VARIANTS: u64 = 3;

/// A short phrase for a fact tag, written so it can follow "Also," or start a sentence.
/// Complaint phrases contain one of the tag's [`lexicon::complaint_keywords`]; praise
/// phrases avoid strong words so they also fit a bad review.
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
        SlowReplies => "replies to my messages were slow",
        CheckInWait => "we had to wait at check-in",
        QuietNights => "the nights were quiet",
        ThinWalls => "the walls are a bit thin",
        NoisyKids => "the kids were loud in the morning",
        FastWifi => "the wifi was fast",
        WeakWifi => "the wifi was weak",
        ColdShower => "the shower ran cold",
        Leak => "there was a leak in the bathroom",
        SharedBathroom => "sharing the bathroom was awkward",
        Bikes => "the bikes were a nice extra",
        EasyTransit => "getting to the centre was easy",
        GreatTip => "the local tips were good",
        KeukenhofTip => "the Keukenhof tip was spot on",
        TicketTip => "the host reminded us to book tickets early",
        MissedAttraction => "we missed out on tickets",
        Cat => "the cat was adorable",
        CatAllergy => "the cat set off my allergy",
        LovelyKids => "the children were lovely",
        GoodValue => "it was good value",
        Overpriced => "it was a bit pricey for what you get",
        Surprise => "there was a sweet surprise waiting",
        HandledWell => "when something went wrong, the host sorted it out quickly",
        Terrace => "breakfast on the terrace was a treat",
    }
}

/// Capitalise the first letter.
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// A data key as words: `"noise_complaint"` → `"noise complaint"`.
pub fn humanise(key: &str) -> String {
    key.replace(['_', '-'], " ").trim().to_string()
}

/// A small count as a word, so texts stay free of digits.
pub fn number_word(n: u32) -> &'static str {
    const W: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    W.get(n as usize).copied().unwrap_or("many")
}

/// "one night", "three nights".
pub fn nights_words(n: u32) -> String {
    if n == 1 {
        "one night".into()
    } else {
        format!("{} nights", number_word(n))
    }
}

/// How a party travels.
pub fn party_words(party: u8) -> String {
    match party {
        0 | 1 => "travelling alone".into(),
        2 => "travelling as a pair".into(),
        n => format!("in a group of {}", number_word(n.into())),
    }
}

/// What a guest of an archetype is here for, as a phrase after "is".
pub fn archetype_phrase(a: Archetype) -> &'static str {
    use Archetype::*;
    match a {
        CitySightseer => "here to see the city",
        EventGoer => "in town for a big night out",
        Business => "here for work",
        VisitingFamily => "visiting family nearby",
        SciencePark => "here for a visit to Science Park",
        Romantic => "on a romantic getaway",
        Cyclist => "here to cycle and enjoy the green",
        Budget => "travelling on a tight budget",
        LongStay => "staying a while after a move",
    }
}

/// An attraction as a name the validator accepts.
pub fn attraction_name(a: Attraction) -> &'static str {
    use Attraction::*;
    match a {
        CentreCanals => "the canals of Amsterdam",
        Rijksmuseum => "the Rijksmuseum",
        VanGogh => "the Van Gogh Museum",
        AnneFrank => "the Anne Frank House",
        Keukenhof => "Keukenhof",
        ZaanseSchans => "Zaanse Schans",
        ConcertVenues => "a show at the Ziggo Dome",
        DiemerparkMuiden => "Diemerpark",
    }
}

fn pick<'a>(list: &[&'a str], variant: u64, div: u64) -> &'a str {
    list[((variant / div) % list.len() as u64) as usize]
}

fn fill(t: &str, slots: &[(&str, &str)]) -> String {
    let mut s = t.to_string();
    for (k, v) in slots {
        s = s.replace(k, v);
    }
    s
}

fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Render the template text for a card. `variant` picks among variants deterministically.
pub fn render(card: &NarrationCard, variant: u64) -> NarrationText {
    match card {
        NarrationCard::Review {
            nights,
            room,
            band,
            tags,
            ..
        } => review(*nights, room, *band, tags, variant),
        NarrationCard::GuestBio { guest, .. } => untitled(bio(guest, variant)),
        NarrationCard::GuestMessage { guest, topic } => {
            untitled(guest_message(guest, *topic, variant))
        }
        NarrationCard::BreakfastChat { mood, season, .. } => {
            let season = format!("{season:?}").to_lowercase();
            let lines: [&str; 3] = if *mood < 0.35 {
                [
                    "Morning. I did not sleep much, to be honest. Just coffee for now, thanks.",
                    "Hm, morning. A slow start for me today.",
                    "Morning. I need a quiet breakfast before I can talk.",
                ]
            } else if *mood < 0.65 {
                [
                    "Morning. Coffee first, then plans for the day.",
                    "Good morning. Busy day ahead for me.",
                    "Morning! {season} in Holland, here we go.",
                ]
            } else {
                [
                    "Good morning! This breakfast smells lovely.",
                    "Morning! I slept so well. Is that fresh bread?",
                    "Hello! {season} is such a nice time to be here.",
                ]
            };
            let body = fill(pick(&lines, variant, 1), &[("{season}", &season)]);
            untitled(sentence_case(&body))
        }
        NarrationCard::TipAnswer { facts, .. } => {
            let facts = facts
                .iter()
                .map(|f| f.trim())
                .filter(|f| !f.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let body = if facts.is_empty() {
                pick(
                    &[
                        "Good question! Let me find out for you.",
                        "I will look into that for you.",
                        "Let me check and get back to you.",
                    ],
                    variant,
                    1,
                )
                .to_string()
            } else {
                fill(
                    pick(
                        &["Good question! {f}", "{f} Have fun!", "Here is a tip. {f}"],
                        variant,
                        1,
                    ),
                    &[("{f}", &facts)],
                )
            };
            untitled(body)
        }
        NarrationCard::FamilyLine {
            name, need, mood, ..
        } => {
            let lead = if *mood < 0.35 {
                "sighs"
            } else if *mood < 0.65 {
                "says"
            } else {
                "grins"
            };
            let line = pick(family_lines(*need), variant, 1);
            untitled(format!("{name} {lead}: \"{line}\""))
        }
        NarrationCard::EventFlavour {
            card,
            option,
            names,
        } => {
            let what = humanise(card);
            let opener = pick(
                &[
                    "Something unexpected at the B&B today: {what}.",
                    "News from the house: {what}.",
                    "Just another day at the B&B, until the {what}.",
                ],
                variant,
                1,
            );
            let mut body = fill(opener, &[("{what}", &what)]);
            if let Some(o) = option {
                body.push_str(&format!(" What we did: {}.", humanise(o)));
            }
            let names: Vec<String> = names.iter().map(|n| n.trim().to_string()).collect();
            if !names.is_empty() {
                let who = and_list(&names);
                let verb = if names.len() == 1 { "was" } else { "were" };
                body.push_str(&format!(" {who} {verb} there to see it."));
            }
            NarrationText {
                title: Some(cap(&what)),
                body,
            }
        }
        NarrationCard::Letter {
            from,
            subject,
            fine_euros,
        } => {
            let subject = humanise(subject);
            let title = fill(
                pick(&["About: {s}", "Re: {s}", "Notice: {s}"], variant, 1),
                &[("{s}", &subject)],
            );
            let opener = match from.as_str() {
                "municipality" => pick(
                    &[
                        "Dear host, the municipality of Diemen writes to you about {s}.",
                        "Dear host, this is a notice from the Gemeente Diemen about {s}.",
                        "Dear host, our records show a matter of {s} at your address.",
                    ],
                    variant,
                    1,
                ),
                "neighbour" => pick(
                    &[
                        "Dear neighbour, a short note about {s}.",
                        "Hello from next door. We wanted to mention {s}.",
                        "Dear neighbour, we hope you do not mind a word about {s}.",
                    ],
                    variant,
                    1,
                ),
                _ => pick(
                    &[
                        "Dear host, a letter from the {f} about {s}.",
                        "Dear host, the {f} writes about {s}.",
                        "Dear host, please note this message from the {f} about {s}.",
                    ],
                    variant,
                    1,
                ),
            };
            let mut body = fill(opener, &[("{s}", &subject), ("{f}", &humanise(from))]);
            match fine_euros {
                Some(f) => body.push_str(&format!(" We must issue a fine of €{f}.")),
                None => body.push_str(" Please take note."),
            }
            body.push_str(" Kind regards.");
            NarrationText {
                title: Some(title),
                body,
            }
        }
        NarrationCard::Epilogue {
            year,
            parts,
            highlights,
        } => untitled(epilogue(*year, parts, highlights, variant)),
    }
}

fn untitled(body: String) -> NarrationText {
    NarrationText { title: None, body }
}

fn sentence_case(s: &str) -> String {
    // Capitalise after sentence ends, so a season word that opens a sentence reads well.
    let mut out = String::with_capacity(s.len());
    let mut up = true;
    for c in s.chars() {
        if up && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
        if matches!(c, '.' | '!' | '?') {
            up = true;
        }
    }
    out
}

fn review(
    nights: u32,
    room: &str,
    band: ScoreBand,
    tags: &[FactTag],
    variant: u64,
) -> NarrationText {
    let (titles, openers, closers): ([&str; 3], [&str; 3], [&str; 3]) = match band {
        ScoreBand::Bad => (
            ["Disappointing stay", "Not for us", "Could have been better"],
            [
                "A disappointing stay, sadly.",
                "Not the stay we hoped for, unfortunately.",
                "This stay was a letdown, I am sorry to say.",
            ],
            [
                "We will not be back.",
                "Not for us, I am afraid.",
                "I cannot recommend it.",
            ],
        ),
        ScoreBand::Mixed => (
            ["Mixed feelings", "Okay, not great", "Decent enough"],
            [
                "A mixed stay.",
                "An okay stay overall.",
                "Decent, but not quite what we hoped for.",
            ],
            [
                "Fine for a short trip.",
                "We might come back if things improve.",
                "Okay, but there is room to improve.",
            ],
        ),
        ScoreBand::Good => (
            ["Nice stay", "Good base", "Pleasant few nights"],
            [
                "We had a good {n} here.",
                "A nice B&B for {n}.",
                "Pleasant stay in the {room}.",
            ],
            [
                "Would stay again.",
                "Thanks for having us.",
                "We would come back.",
            ],
        ),
        ScoreBand::Great => (
            ["Lovely B&B", "Really nice stay", "Great little place"],
            [
                "Lovely {n} in the {room}.",
                "Really happy with our stay.",
                "A great little B&B.",
            ],
            [
                "We would happily come back.",
                "Warm thanks to the host.",
                "Easy to recommend.",
            ],
        ),
        ScoreBand::Superb => (
            ["Like a home from home", "Perfect stay", "Wonderful stay"],
            [
                "A wonderful stay, like a home from home.",
                "A perfect {n} in the {room}.",
                "Simply the best B&B we have stayed in.",
            ],
            [
                "We cannot wait to come back!",
                "Thank you for everything!",
                "We loved every minute.",
            ],
        ),
    };
    let (praise_lead, complaint_first): (&[&str], [&str; 3]) = match band {
        ScoreBand::Bad => (
            &["Still, ", "To be fair, ", "At least "],
            ["Worse, {p}.", "On top of that, {p}.", "And {p}."],
        ),
        ScoreBand::Mixed => (
            &["", "On the plus side, ", "Then again, "],
            ["The downside: {p}.", "Sadly, {p}.", "But {p}."],
        ),
        ScoreBand::Good | ScoreBand::Great => (
            &[""],
            [
                "One thing: {p}.",
                "Only niggle: {p}.",
                "A small point: {p}.",
            ],
        ),
        ScoreBand::Superb => (
            &[""],
            [
                "If anything, {p}.",
                "A tiny note: {p}.",
                "The only small thing: {p}.",
            ],
        ),
    };
    let n = nights_words(nights);
    let room = humanise(room);
    let slots = [("{n}", n.as_str()), ("{room}", room.as_str())];

    let mut seen: Vec<FactTag> = Vec::new();
    for t in tags {
        if !seen.contains(t) {
            seen.push(*t);
        }
    }
    let mut parts = vec![fill(pick(&openers, variant, 1), &slots)];
    let lead = pick(praise_lead, variant, 3);
    for t in seen.iter().filter(|t| !lexicon::is_complaint(**t)) {
        let p = tag_phrase(*t);
        parts.push(if lead.is_empty() {
            format!("{}.", cap(p))
        } else {
            format!("{lead}{p}.")
        });
    }
    for (i, t) in seen
        .iter()
        .filter(|t| lexicon::is_complaint(**t))
        .enumerate()
    {
        let p = tag_phrase(*t);
        parts.push(if i == 0 {
            fill(pick(&complaint_first, variant, 3), &[("{p}", p)])
        } else {
            format!("Also, {p}.")
        });
    }
    parts.push(pick(&closers, variant, 9).to_string());
    NarrationText {
        title: Some(pick(&titles, variant, 1).to_string()),
        body: parts.join(" "),
    }
}

fn bio(g: &GuestFacts, variant: u64) -> String {
    let name = g.first_name.as_str();
    let arch = archetype_phrase(g.archetype);
    let party = party_words(g.party);
    let frame = pick(
        &[
            "{name} is {arch}, {party}.",
            "Meet {name}, {party} and {arch}.",
            "{name}, {party}, is {arch}.",
        ],
        variant,
        1,
    );
    let mut body = fill(
        frame,
        &[("{name}", name), ("{arch}", arch), ("{party}", &party)],
    );
    let wishes: Vec<String> = g
        .wishlist
        .iter()
        .map(|a| attraction_name(*a).to_string())
        .collect();
    if wishes.is_empty() {
        body.push_str(" No fixed plans yet.");
    } else {
        body.push_str(&format!(" On the list: {}.", and_list(&wishes)));
    }
    body
}

fn guest_message(g: &GuestFacts, topic: MessageTopic, variant: u64) -> String {
    let lines: [&str; 3] = match topic {
        MessageTopic::Parking => [
            "Hi, {name} here! Is there somewhere to park near the house?",
            "Hello! We are coming by car. Where is the best place to park? {name}",
            "Hi! Quick question from {name}: is parking easy nearby?",
        ],
        MessageTopic::LateArrival => [
            "Hi, {name} here. We will arrive late in the evening. Is that okay?",
            "Hello! Our trip runs late, so we will check in after dark. Sorry! {name}",
            "Hi! {name} here. Can we still check in if we arrive late?",
        ],
        MessageTopic::Diet => [
            "Hi, {name} here. I have a special diet. Could breakfast work for me?",
            "Hello! A quick note from {name} about my diet for breakfast.",
            "Hi! {name} here. Can you help with my diet at breakfast?",
        ],
        MessageTopic::Plans => [
            "Hi, {name} here! We are making plans. {wish}",
            "Hello from {name}! {wish}",
            "Hi! {name} here, planning our days. {wish}",
        ],
        MessageTopic::SmallTalk => [
            "Hi, {name} here! So looking forward to our stay.",
            "Hello from {name}! Counting the days until our trip.",
            "Hi! {name} here. Just saying hello before we arrive.",
        ],
    };
    let wish = match g.wishlist.first() {
        Some(a) => format!("We hope to see {}. Any tips?", attraction_name(*a)),
        None => "Any tips for things to do?".into(),
    };
    fill(
        pick(&lines, variant, 1),
        &[("{name}", &g.first_name), ("{wish}", &wish)],
    )
}

fn family_lines(need: Need) -> &'static [&'static str] {
    match need {
        Need::Privacy => &[
            "Can we keep one room just for us?",
            "Strangers in the hall again. I need a door that locks.",
            "I just want some time without guests around.",
        ],
        Need::Attention => &[
            "Do you have a minute for me today?",
            "You were busy with guests all day. Can we do something together?",
            "Can you come and see what I made?",
        ],
        Need::Sleep => &[
            "Can we keep it quiet in the mornings? I need my sleep.",
            "I was up early again because of the guests.",
            "Please, no early alarms tomorrow.",
        ],
        Need::Space => &[
            "The house feels so full right now.",
            "Where am I supposed to put my things?",
            "I miss having room to breathe.",
        ],
        Need::Pride => &[
            "People keep saying nice things about our B&B!",
            "I told my friends about the guests. They were impressed.",
            "We are getting good at this, aren't we?",
        ],
    }
}

/// Names of the life-score parts, in card order (money, family, reputation, community,
/// compliance).
const PART_NAMES: [&str; 5] = [
    "the money",
    "the family",
    "the reputation of the B&B",
    "the bond with the neighbours",
    "the paperwork",
];

fn epilogue(year: u32, parts: &[u8; 5], highlights: &[String], variant: u64) -> String {
    let ordinal = match year {
        1 => "first",
        2 => "second",
        3 => "third",
        _ => "next",
    };
    // Best and weakest parts; ties go to the earlier part.
    let mut best = 0;
    let mut worst = 0;
    for (i, p) in parts.iter().enumerate() {
        if *p > parts[best] {
            best = i;
        }
        if *p < parts[worst] {
            worst = i;
        }
    }
    let frame = pick(
        &[
            "And so the {ord} year at the B&B came to an end. {best} went well. {worst} needs care next year.",
            "The {ord} year is done. Looking back, {best_l} was the bright spot, and {worst_l} took the most work.",
            "Another chapter closes: the {ord} year. {best} held up best, while {worst_l} asked a lot of the host.",
        ],
        variant,
        1,
    );
    let mut body = fill(
        frame,
        &[
            ("{ord}", ordinal),
            ("{best}", &cap(PART_NAMES[best])),
            ("{worst}", &cap(PART_NAMES[worst])),
            ("{best_l}", PART_NAMES[best]),
            ("{worst_l}", PART_NAMES[worst]),
        ],
    );
    if best == worst {
        // All parts equal: a calmer line instead of best/worst.
        body = fill(
            pick(
                &[
                    "And so the {ord} year at the B&B came to an end, steady all round.",
                    "The {ord} year is done, and everything held together.",
                    "Another chapter closes: the {ord} year, calm and even.",
                ],
                variant,
                1,
            ),
            &[("{ord}", ordinal)],
        );
    }
    let hl: Vec<String> = highlights.iter().take(3).map(|h| humanise(h)).collect();
    if !hl.is_empty() {
        body.push_str(&format!(" Moments to remember: {}.", and_list(&hl)));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_words_have_no_digits() {
        assert_eq!(nights_words(1), "one night");
        assert_eq!(nights_words(3), "three nights");
        assert_eq!(nights_words(40), "many nights");
    }

    #[test]
    fn variants_differ() {
        let card = NarrationCard::Letter {
            from: "neighbour".into(),
            subject: "noise".into(),
            fine_euros: None,
        };
        let texts: Vec<_> = (0..VARIANTS).map(|v| render(&card, v)).collect();
        assert_ne!(texts[0], texts[1]);
        assert_ne!(texts[1], texts[2]);
    }

    #[test]
    fn review_combines_highlight_and_complaint() {
        let card = NarrationCard::Review {
            guest: GuestFacts {
                guest: sim_core::ids::GuestId(1),
                first_name: "Ilse".into(),
                archetype: Archetype::Business,
                lang: sim_core::domain::guests::Lang::En,
                party: 1,
                wishlist: vec![],
            },
            booking: sim_core::ids::BookingId(1),
            nights: 2,
            room: "attic".into(),
            band: ScoreBand::Good,
            tags: vec![FactTag::FastWifi, FactTag::ThinWalls],
        };
        let t = render(&card, 0);
        assert_eq!(t.title.as_deref(), Some("Nice stay"));
        assert_eq!(
            t.body,
            "We had a good two nights here. The wifi was fast. One thing: the walls are a bit thin. Would stay again."
        );
    }
}
