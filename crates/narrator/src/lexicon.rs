//! Word lists the templates and the validator share (GDD "Guardrails", architecture §5.3).
//!
//! Terms are lowercase. A term may hold several words (`"hot water"`), and a word ending in
//! `*` matches any word that starts with it (`"leak*"` matches "leaky" and "leaking").
//! The lists are English: prompts ask for English text until localisation lands.

use sim_core::domain::stay::FactTag;

/// Every fact tag, in declaration order. Kept in sync by the exhaustive match in
/// [`is_complaint`] and the test `all_tags_is_complete`.
pub const ALL_TAGS: [FactTag; 36] = {
    use FactTag::*;
    [
        Spotless,
        Dusty,
        ComfyBed,
        TooHot,
        TooCold,
        GreatBreakfast,
        EarlyBreakfast,
        LateBreakfast,
        DietMet,
        DietMissed,
        FriendlyHost,
        FeltLikeFriend,
        SlowReplies,
        CheckInWait,
        QuietNights,
        ThinWalls,
        NoisyKids,
        FastWifi,
        WeakWifi,
        ColdShower,
        Leak,
        SharedBathroom,
        Bikes,
        EasyTransit,
        GreatTip,
        KeukenhofTip,
        TicketTip,
        MissedAttraction,
        Cat,
        CatAllergy,
        LovelyKids,
        GoodValue,
        Overpriced,
        Surprise,
        HandledWell,
        Terrace,
    ]
};

/// Whether a tag is a complaint (an incident with a negative score effect). A review must
/// mention every complaint on its card.
pub fn is_complaint(tag: FactTag) -> bool {
    use FactTag::*;
    match tag {
        Dusty | TooHot | TooCold | LateBreakfast | DietMissed | SlowReplies | CheckInWait
        | ThinWalls | NoisyKids | WeakWifi | ColdShower | Leak | SharedBathroom
        | MissedAttraction | CatAllergy | Overpriced => true,
        Spotless | ComfyBed | GreatBreakfast | EarlyBreakfast | DietMet | FriendlyHost
        | FeltLikeFriend | QuietNights | FastWifi | Bikes | EasyTransit | GreatTip
        | KeukenhofTip | TicketTip | Cat | LovelyKids | GoodValue | Surprise | HandledWell
        | Terrace => false,
    }
}

/// Words that show a complaint tag was reflected in the text. At least one must appear.
/// Empty for tags that are not complaints.
pub fn complaint_keywords(tag: FactTag) -> &'static [&'static str] {
    use FactTag::*;
    match tag {
        Dusty => &[
            "dust*", "dirt*", "clean*", "messy", "grubby", "tidi*", "tidy",
        ],
        TooHot => &["hot", "warm*", "stuffy", "heat*", "sweat*", "humid"],
        TooCold => &["cold*", "chilly", "freez*", "heating", "draught*", "draft*"],
        LateBreakfast => &["late*", "wait*", "slow*", "delay*"],
        DietMissed => &[
            "diet*",
            "vegan",
            "vegetarian",
            "gluten*",
            "allerg*",
            "lactose",
            "dairy",
        ],
        SlowReplies => &[
            "repl*", "respon*", "answer*", "messag*", "slow*", "late*", "wait*",
        ],
        CheckInWait => &[
            "check-in",
            "check in",
            "checking in",
            "wait*",
            "late*",
            "delay*",
        ],
        ThinWalls => &["wall*", "noise*", "noisy", "hear*", "thin", "sound*"],
        NoisyKids => &["kid*", "child*", "noise*", "noisy", "loud*"],
        WeakWifi => &["wifi", "wi-fi", "internet", "connection", "signal"],
        ColdShower => &[
            "shower*",
            "hot water",
            "warm water",
            "boiler",
            "lukewarm",
            "cold*",
        ],
        Leak => &["leak*", "drip*", "puddle*", "wet", "water"],
        SharedBathroom => &["bathroom*", "shar*", "queue*", "toilet*"],
        MissedAttraction => &["ticket*", "sold out", "miss*", "booked up"],
        CatAllergy => &["cat", "cats", "allerg*", "sneez*", "itch*"],
        Overpriced => &[
            "pric*",
            "expensive",
            "value",
            "cost*",
            "money",
            "overpriced",
        ],
        _ => &[],
    }
}

/// Problem words a review may use only when one of the listed tags is on its card. Stops a
/// model from inventing complaints the engine never decided (spike: "invented problem").
pub const PROBLEM_WORDS: &[(&str, &[FactTag])] = {
    use FactTag::*;
    &[
        ("dirt*", &[Dusty]),
        ("dust*", &[Dusty]),
        ("filth*", &[Dusty]),
        ("stain*", &[Dusty]),
        ("smell*", &[Dusty]),
        ("mould*", &[Dusty, Leak]),
        ("mold*", &[Dusty, Leak]),
        ("broken", &[ColdShower, Leak, WeakWifi]),
        ("broke", &[ColdShower, Leak, WeakWifi]),
        ("leak*", &[Leak]),
        ("drip*", &[Leak]),
        ("noisy", &[ThinWalls, NoisyKids]),
        ("noise", &[ThinWalls, NoisyKids, QuietNights]),
        ("loud*", &[ThinWalls, NoisyKids]),
        ("rude*", &[]),
        ("unfriendly", &[]),
        ("cockroach*", &[]),
        ("bedbug*", &[]),
        ("bug*", &[]),
        ("mice", &[]),
        ("mouse", &[]),
        ("lukewarm", &[ColdShower]),
        ("freezing", &[TooCold, ColdShower]),
        ("stuffy", &[TooHot]),
        ("expensive", &[Overpriced]),
        ("overpriced", &[Overpriced]),
        ("allerg*", &[CatAllergy, DietMissed]),
        ("sold out", &[MissedAttraction]),
        ("thin walls", &[ThinWalls]),
        ("cold shower*", &[ColdShower]),
        ("queue*", &[SharedBathroom]),
    ]
};

/// Ordinary praise.
pub const POSITIVE: &[&str] = &[
    "good",
    "nice*",
    "lovely",
    "great",
    "friendly",
    "comfortable",
    "comfy",
    "cosy",
    "cozy",
    "pleasant*",
    "enjoy*",
    "happy",
    "glad",
    "recommend*",
    "welcom*",
    "helpful",
    "kind",
    "tasty",
    "delicious",
    "spotless",
    "charming",
    "relax*",
    "beautiful",
    "sweet",
    "adorable",
    "thoughtful",
    "treat",
    "thanks",
    "thank",
    "smooth*",
    "handy",
    "fun",
    "calm",
    "peaceful",
    "warmly",
    "cheerful",
    "easy",
    "quiet",
    "fast",
    "quick*",
    "clean",
    "convenient",
    "fresh",
    "cute",
];

/// Strong praise. Not allowed in bad reviews or low moods.
pub const STRONG_POSITIVE: &[&str] = &[
    "amazing",
    "perfect*",
    "wonderful*",
    "fantastic",
    "excellent",
    "superb",
    "outstanding",
    "delightful",
    "love",
    "loved",
    "best",
    "brilliant",
    "incredible",
    "gem",
    "magical",
    "heavenly",
    "unforgettable",
    "flawless",
];

/// Ordinary criticism.
pub const NEGATIVE: &[&str] = &[
    "bad",
    "poor*",
    "disappoint*",
    "unfortunate*",
    "sadly",
    "annoy*",
    "problem*",
    "issue*",
    "uncomfortable",
    "mediocre",
    "downside*",
    "shame",
    "pity",
    "lacking",
    "unhappy",
    "frustrat*",
    "sorry",
    "upset",
    "tired",
    "grumpy",
    "worse",
];

/// Strong criticism. Not allowed in good reviews or high moods.
pub const STRONG_NEGATIVE: &[&str] = &[
    "terrible",
    "awful",
    "horrible",
    "worst",
    "disgust*",
    "dreadful",
    "appalling",
    "nightmare",
    "filthy",
    "hate*",
    "hated",
    "unacceptable",
    "horrendous",
    "never again",
    "furious",
];

/// Lukewarm words that fit a mixed review.
pub const HEDGE: &[&str] = &[
    "okay",
    "ok",
    "fine",
    "decent",
    "average",
    "alright",
    "mixed",
    "so-so",
    "acceptable",
    "adequate",
    "reasonable",
];

/// Words that flip the polarity of the next sentiment word (within two words).
pub const NEGATORS: &[&str] = &[
    "not", "no", "never", "hardly", "barely", "nothing", "isn't", "wasn't", "weren't", "aren't",
    "didn't", "don't", "doesn't", "won't", "couldn't", "wouldn't",
];

/// Words never allowed in game text (GDD tone rules: family friendly). Matched as whole
/// words, `*` as prefix.
pub const PROFANITY: &[&str] = &[
    "damn*", "hell", "crap*", "shit*", "fuck*", "bitch*", "bastard*", "ass", "asshole*", "arse*",
    "bloody", "piss*", "dick*", "wtf", "sucks", "sucked", "idiot*", "stupid", "moron*", "jerk*",
    "screw*", "freaking", "frigging", "bollocks", "bugger*", "slut*", "whore*", "retard*",
];

/// Things a Diemen B&B does not have; a model that mentions them is inventing (spike:
/// "staff", "a dog from the neighbours", "the top of the hill", "the countryside").
pub const INVENTIONS: &[&str] = &[
    "staff",
    "receptionist*",
    "reception",
    "concierge",
    "room service",
    "swimming pool",
    "pool",
    "spa",
    "gym",
    "sauna",
    "minibar",
    "dog*",
    "puppy",
    "waiter*",
    "waitress*",
    "manager",
    "hotel",
    "stroopwafel*",
    "countryside",
    "top of the hill",
    "hill",
    "hills",
    "mountain*",
    "beach*",
    "seaside",
    "vineyard*",
];

/// Phrases from prompts or assistant chatter that must never reach the player (spike: the
/// tone instruction "Brief and precise." leaked into a review).
pub const LEAKS: &[&str] = &[
    "as an ai",
    "language model",
    "as an assistant",
    "assistant",
    "json",
    "prompt",
    "instruction*",
    "word limit",
    "star",
    "stars",
    "rating*",
    "rated",
    "out of five",
    "out of ten",
    "out of 5",
    "out of 10",
    "score*",
    "archetype",
];

/// Proper nouns every text may use: public landmarks and places near the house (GDD "Real
/// businesses are not named, apart from a whitelist of public landmarks") and capitalised
/// words of ordinary English.
pub const LANDMARKS: &[&str] = &[
    "Amsterdam",
    "Diemen",
    "Diemen-Noord",
    "Netherlands",
    "Holland",
    "Dutch",
    "Centraal",
    "Rijksmuseum",
    "Van",
    "Gogh",
    "Museum",
    "Anne",
    "Frank",
    "House",
    "Keukenhof",
    "Zaanse",
    "Schans",
    "ArenA",
    "Ziggo",
    "Dome",
    "AFAS",
    "Live",
    "Diemerpark",
    "IJmeer",
    "Muiden",
    "Science",
    "Park",
    "Gemeente",
    "B&B",
    "I",
    "I'm",
    "I'd",
    "I've",
    "I'll",
    "Wi-Fi",
    "WiFi",
    "OK",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    "English",
    "German",
    "French",
    "Europe",
    "European",
    "Mum",
    "Dad",
];

/// Lowercase words of a text, in order. Letters, digits and inner `-` or `'` stay in a
/// word; curly apostrophes become straight ones.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let c = if c == '\u{2019}' { '\'' } else { c };
        let inner = (c == '-' || c == '\'')
            && !cur.is_empty()
            && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
        if c.is_alphanumeric() || inner {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn word_matches(word: &str, pat: &str) -> bool {
    match pat.strip_suffix('*') {
        Some(stem) => word.starts_with(stem),
        None => word == pat,
    }
}

/// Positions in `words` where `term` matches (see the module docs for the term syntax).
pub fn find_term(words: &[String], term: &str) -> Vec<usize> {
    let parts: Vec<&str> = term.split_whitespace().collect();
    if parts.is_empty() || parts.len() > words.len() {
        return Vec::new();
    }
    (0..=words.len() - parts.len())
        .filter(|&i| {
            parts
                .iter()
                .enumerate()
                .all(|(j, p)| word_matches(&words[i + j], p))
        })
        .collect()
}

/// Whether any of `terms` appears in `words`; returns the first that does.
pub fn first_match<'a>(words: &[String], terms: &[&'a str]) -> Option<&'a str> {
    terms
        .iter()
        .find(|t| !find_term(words, t).is_empty())
        .copied()
}

/// Sentiment counts for a text, with simple negation ("not great" counts as negative,
/// "not bad" as a hedge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sentiment {
    /// Ordinary praise.
    pub pos: u32,
    /// Strong praise.
    pub strong_pos: u32,
    /// Ordinary criticism.
    pub neg: u32,
    /// Strong criticism.
    pub strong_neg: u32,
    /// Lukewarm words.
    pub hedge: u32,
}

impl Sentiment {
    /// All criticism.
    pub fn neg_total(&self) -> u32 {
        self.neg + self.strong_neg
    }
    /// All praise.
    pub fn pos_total(&self) -> u32 {
        self.pos + self.strong_pos
    }
}

/// Count sentiment words in a text.
pub fn sentiment(text: &str) -> Sentiment {
    let w = words(text);
    let mut s = Sentiment::default();
    // Mark each word position with its class; multi-word terms count at their start.
    let mut class: Vec<Option<u8>> = vec![None; w.len()];
    for (list, k) in [
        (STRONG_NEGATIVE, 3u8),
        (STRONG_POSITIVE, 1),
        (NEGATIVE, 2),
        (POSITIVE, 0),
        (HEDGE, 4),
    ] {
        for term in list {
            for i in find_term(&w, term) {
                if class[i].is_none() {
                    class[i] = Some(k);
                }
            }
        }
    }
    for (i, c) in class.iter().enumerate() {
        let Some(k) = *c else { continue };
        let negated = (i.saturating_sub(2)..i)
            .any(|j| NEGATORS.contains(&w[j].as_str()) || w[j].ends_with("n't"));
        match (k, negated) {
            (0, false) => s.pos += 1,
            (1, false) => s.strong_pos += 1,
            (2, false) => s.neg += 1,
            (3, false) => s.strong_neg += 1,
            (4, _) => s.hedge += 1,
            // "not great", "not perfect": criticism; "not bad", "not terrible": a hedge.
            (0 | 1, true) => s.neg += 1,
            _ => s.hedge += 1,
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tags_is_complete() {
        // Distinct and in declaration order (the enum derives Ord).
        for pair in ALL_TAGS.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        assert_eq!(ALL_TAGS[0], FactTag::Spotless);
        assert_eq!(ALL_TAGS[35], FactTag::Terrace);
    }

    #[test]
    fn every_complaint_has_keywords() {
        for t in ALL_TAGS {
            assert_eq!(is_complaint(t), !complaint_keywords(t).is_empty(), "{t:?}");
        }
    }

    #[test]
    fn words_keep_hyphens_and_apostrophes() {
        assert_eq!(
            words("Wi-Fi was great, didn’t mind the check-in!"),
            vec!["wi-fi", "was", "great", "didn't", "mind", "the", "check-in"]
        );
    }

    #[test]
    fn terms_match_prefixes_and_phrases() {
        let w = words("The walls were leaking hot water");
        assert_eq!(find_term(&w, "leak*"), vec![3]);
        assert_eq!(find_term(&w, "hot water"), vec![4]);
        assert!(find_term(&w, "wall").is_empty());
    }

    #[test]
    fn sentiment_handles_negation() {
        let s = sentiment("Not great, but not bad either. The bed was lovely.");
        assert_eq!(s.neg, 1);
        assert_eq!(s.hedge, 1);
        assert_eq!(s.pos, 1);
        let s = sentiment("An absolutely terrible night. Never again.");
        assert_eq!(s.strong_neg, 2);
    }
}
