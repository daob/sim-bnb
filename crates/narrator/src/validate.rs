//! Validation of model output (architecture §5.3, GDD "Guardrails"). Over-strict checks only
//! cost a template fallback, which is safe.
//!
//! Checks, in order: JSON shape, empty, length, blocklist, profanity, prompt leakage, digits,
//! names, repeated sentences, inventions; then for reviews the complaint must be present, no
//! uninvited complaints and the sentiment must match the band; for breakfast chat and family
//! lines the sentiment must match the mood. The tests in `tests/fixtures.rs` run a set of
//! known good and bad outputs through it.

use crate::{NarrationCard, NarrationText, lexicon, prompt, schema};
use serde::Deserialize;
use sim_core::domain::stay::FactTag;
use sim_core::narration::ScoreBand;
use std::collections::BTreeSet;

/// Why a text was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// Not the expected JSON.
    BadJson,
    /// Empty.
    Empty,
    /// Over the word limit.
    TooLong,
    /// Contains a blocked word or pattern.
    Blocked(String),
    /// Contains digits the card did not give.
    Digits,
    /// Contains a profane word.
    Profanity(String),
    /// Copies prompt wording, a field name, a key or an enum name.
    Leak(String),
    /// Names a person or place that is not on the card or the landmark whitelist.
    UnknownName(String),
    /// Repeats a sentence.
    Repeated,
    /// Mentions something the B&B does not have (staff, a dog, a pool).
    Invented(String),
    /// A complaint the engine decided is not in the text.
    ComplaintMissing(FactTag),
    /// A problem the engine did not decide is in the text.
    UninvitedComplaint(String),
    /// The tone does not match the score band or the mood.
    Sentiment,
}

impl Rejection {
    /// A short stable code, used by the fixture set.
    pub fn code(&self) -> &'static str {
        match self {
            Rejection::BadJson => "bad_json",
            Rejection::Empty => "empty",
            Rejection::TooLong => "too_long",
            Rejection::Blocked(_) => "blocked",
            Rejection::Digits => "digits",
            Rejection::Profanity(_) => "profanity",
            Rejection::Leak(_) => "leak",
            Rejection::UnknownName(_) => "unknown_name",
            Rejection::Repeated => "repeated",
            Rejection::Invented(_) => "invented",
            Rejection::ComplaintMissing(_) => "complaint_missing",
            Rejection::UninvitedComplaint(_) => "uninvited_complaint",
            Rejection::Sentiment => "sentiment",
        }
    }
}

/// Sentiment limits for one score band. Praise counts ordinary words once and strong words
/// twice; criticism counts ordinary and strong criticism once each (plus hedges where
/// `hedge_counts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandRule {
    /// Minimum praise (`pos + 2 × strong_pos`).
    pub min_praise: u32,
    /// Maximum strong praise words.
    pub max_strong_pos: u32,
    /// Minimum criticism words.
    pub min_critique: u32,
    /// Whether hedges ("okay", "decent") count as criticism.
    pub hedge_counts: bool,
    /// Maximum ordinary criticism words.
    pub max_neg: u32,
    /// Maximum strong criticism words.
    pub max_strong_neg: u32,
}

/// Validator tuning (GDD "Sentiment must match the score band (a simple word-list check)").
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatorTuning {
    /// Rules per band, in [`ScoreBand`] order: Bad, Mixed, Good, Great, Superb.
    pub bands: [BandRule; 5],
    /// At or below this mood (0–1), strong praise is rejected.
    pub low_mood: f64,
    /// At or above this mood (0–1), strong criticism is rejected.
    pub high_mood: f64,
}

impl Default for ValidatorTuning {
    fn default() -> Self {
        const ANY: u32 = u32::MAX;
        let rule =
            |min_praise, max_strong_pos, min_critique, hedge_counts, max_neg, max_strong_neg| {
                BandRule {
                    min_praise,
                    max_strong_pos,
                    min_critique,
                    hedge_counts,
                    max_neg,
                    max_strong_neg,
                }
            };
        ValidatorTuning {
            bands: [
                // Bad: some criticism, no gushing.
                rule(0, 0, 1, false, ANY, ANY),
                // Mixed: some criticism or hedging, at most one strong word of praise, no
                // strong criticism.
                rule(0, 1, 1, true, ANY, 0),
                // Good: some praise, no strong criticism.
                rule(1, ANY, 0, false, 2, 0),
                // Great: some praise, at most one critical word.
                rule(1, ANY, 0, false, 1, 0),
                // Superb: real praise, at most one critical word.
                rule(2, ANY, 0, false, 1, 0),
            ],
            low_mood: 0.3,
            high_mood: 0.7,
        }
    }
}

impl ValidatorTuning {
    /// The rule for a band.
    pub fn band(&self, band: ScoreBand) -> BandRule {
        let i = match band {
            ScoreBand::Bad => 0,
            ScoreBand::Mixed => 1,
            ScoreBand::Good => 2,
            ScoreBand::Great => 3,
            ScoreBand::Superb => 4,
        };
        self.bands[i]
    }
}

#[derive(Deserialize)]
struct Raw {
    title: Option<String>,
    body: String,
}

/// Patterns never allowed in game text, matched as substrings of the lowercased text.
pub const BLOCKLIST: &[&str] = &[
    "http://", "https://", "www.", "★", "<think>", "</think>", "@",
];

/// Strip an empty `<think></think>` block some models emit (see the spike notes).
pub fn strip_think(raw: &str) -> &str {
    let t = raw.trim_start();
    if let Some(rest) = t.strip_prefix("<think>")
        && let Some(end) = rest.find("</think>")
    {
        return rest[end + "</think>".len()..].trim_start();
    }
    t
}

/// Parse raw backend output and run all checks with the default tuning.
pub fn parse_and_check(card: &NarrationCard, raw: &str) -> Result<NarrationText, Rejection> {
    parse_and_check_with(card, raw, &ValidatorTuning::default())
}

/// Parse raw backend output and run all checks.
pub fn parse_and_check_with(
    card: &NarrationCard,
    raw: &str,
    tuning: &ValidatorTuning,
) -> Result<NarrationText, Rejection> {
    let r: Raw = serde_json::from_str(strip_think(raw)).map_err(|_| Rejection::BadJson)?;
    let title = if schema::has_title(card) {
        r.title.map(|t| t.trim().to_string())
    } else {
        None
    };
    let text = NarrationText {
        title,
        body: r.body.trim().to_string(),
    };
    check_with(card, &text, tuning)?;
    Ok(text)
}

/// Run all checks on a text (model output or template) with the default tuning.
pub fn check(card: &NarrationCard, text: &NarrationText) -> Result<(), Rejection> {
    check_with(card, text, &ValidatorTuning::default())
}

/// The strings a card holds, for licensing names, numbers and words.
fn card_strings(card: &NarrationCard) -> Vec<String> {
    match card {
        NarrationCard::Review { guest, room, .. } => vec![guest.first_name.clone(), room.clone()],
        NarrationCard::GuestBio { guest, beats } => {
            let mut v = vec![guest.first_name.clone()];
            v.extend(beats.iter().cloned());
            v
        }
        NarrationCard::GuestMessage { guest, .. } => vec![guest.first_name.clone()],
        NarrationCard::BreakfastChat { guest, beat, .. } => {
            vec![guest.first_name.clone(), beat.clone()]
        }
        NarrationCard::TipAnswer { guest, tip, facts } => {
            let mut v = vec![guest.first_name.clone(), tip.clone()];
            v.extend(facts.iter().cloned());
            v
        }
        NarrationCard::FamilyLine { name, .. } => vec![name.clone()],
        NarrationCard::EventFlavour {
            card,
            option,
            names,
        } => {
            let mut v = vec![card.clone()];
            v.extend(option.iter().cloned());
            v.extend(names.iter().cloned());
            v
        }
        NarrationCard::Letter { from, subject, .. } => vec![from.clone(), subject.clone()],
        NarrationCard::Epilogue { highlights, .. } => highlights.clone(),
    }
}

/// Digit runs in a text; `1,250` and `1.250` count as one number `1250`.
fn numbers(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if (c == ',' || c == '.')
            && !cur.is_empty()
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())
        {
            // Thousands separator inside a number: skip.
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Whether a raw token is the name-like form of a word: starts with an uppercase letter.
fn is_capitalised(tok: &str) -> bool {
    tok.chars().next().is_some_and(|c| c.is_uppercase())
}

const OPENERS: &[char] = &['"', '\'', '(', '[', '“', '‘', '«', '-', '–', '—', '*'];
const CLOSERS: &[char] = &[
    '"', '\'', ')', ']', '”', '’', '»', ',', ';', ':', '.', '!', '?', '…', '*',
];

/// Check that every capitalised word not at a sentence start is allowed.
fn check_names(text: &str, allowed: &BTreeSet<String>) -> Result<(), Rejection> {
    let mut sentence_start = true;
    for raw in text.split_whitespace() {
        let opens_quote = raw.starts_with(OPENERS);
        let tok = raw.trim_start_matches(OPENERS).trim_end_matches(CLOSERS);
        let tok = tok
            .strip_suffix("'s")
            .or_else(|| tok.strip_suffix("’s"))
            .unwrap_or(tok);
        let at_start = sentence_start || opens_quote;
        let trimmed_end = raw.trim_end_matches(['"', '\'', ')', '”', '’', '»', '*']);
        sentence_start = trimmed_end.ends_with(['.', '!', '?', ':', '…']);
        if tok.is_empty() || at_start || !is_capitalised(tok) {
            continue;
        }
        let ok = allowed.contains(tok) || tok.split('-').all(|p| allowed.contains(p));
        if !ok {
            return Err(Rejection::UnknownName(tok.to_string()));
        }
    }
    Ok(())
}

/// A title in Title Case is not checked for names (every word is capitalised).
fn is_title_case(title: &str) -> bool {
    let words: Vec<&str> = title.split_whitespace().collect();
    let caps = words.iter().filter(|w| is_capitalised(w)).count();
    words.len() > 1 && caps * 2 >= words.len()
}

/// Identifier-like tokens: snake_case keys or CamelCase enum names.
fn identifier(text: &str, allowed: &BTreeSet<String>) -> Option<String> {
    for raw in text.split_whitespace() {
        let tok = raw.trim_start_matches(OPENERS).trim_end_matches(CLOSERS);
        if tok.contains('_') {
            return Some(tok.to_string());
        }
        let chars: Vec<char> = tok.chars().collect();
        let camel = chars
            .windows(2)
            .any(|w| w[0].is_lowercase() && w[1].is_uppercase());
        if camel && !allowed.contains(tok) {
            return Some(tok.to_string());
        }
    }
    None
}

fn sentences(body: &str) -> Vec<String> {
    body.split(['.', '!', '?', '\n'])
        .map(|s| lexicon::words(s).join(" "))
        .filter(|s| !s.is_empty())
        .collect()
}

fn check_band(s: lexicon::Sentiment, rule: BandRule) -> bool {
    let praise = s.pos + 2 * s.strong_pos;
    let critique = s.neg_total() + if rule.hedge_counts { s.hedge } else { 0 };
    praise >= rule.min_praise
        && s.strong_pos <= rule.max_strong_pos
        && critique >= rule.min_critique
        && s.neg <= rule.max_neg
        && s.strong_neg <= rule.max_strong_neg
}

/// Run all checks on a text.
pub fn check_with(
    card: &NarrationCard,
    text: &NarrationText,
    tuning: &ValidatorTuning,
) -> Result<(), Rejection> {
    let body = text.body.trim();
    if body.is_empty() {
        return Err(Rejection::Empty);
    }
    if body.split_whitespace().count() > prompt::word_limit(card) {
        return Err(Rejection::TooLong);
    }
    let title = text.title.as_deref().unwrap_or("");
    let all = format!("{title}\n{body}");
    let lower = all.to_lowercase();
    if let Some(b) = BLOCKLIST.iter().find(|b| lower.contains(*b)) {
        return Err(Rejection::Blocked((*b).into()));
    }
    let words = lexicon::words(&all);
    if let Some(p) = lexicon::first_match(&words, lexicon::PROFANITY) {
        return Err(Rejection::Profanity(p.into()));
    }

    let strings = card_strings(card);
    let card_text = strings.join(" ");
    let card_words = lexicon::words(&card_text.replace('_', " "));
    let licensed = |term: &str| !lexicon::find_term(&card_words, term).is_empty();

    // Prompt leakage: assistant chatter, field names with a colon, keys and enum names.
    if let Some(l) = lexicon::LEAKS
        .iter()
        .find(|t| !licensed(t) && !lexicon::find_term(&words, t).is_empty())
    {
        return Err(Rejection::Leak((*l).into()));
    }
    let squashed = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(l) = prompt::LABELS
        .iter()
        .find(|l| squashed.contains(&format!("{l}:")))
    {
        return Err(Rejection::Leak(format!("{l}:")));
    }
    let mut allowed: BTreeSet<String> = lexicon::LANDMARKS.iter().map(|s| s.to_string()).collect();
    for s in &strings {
        for w in s.split(|c: char| c.is_whitespace() || c == '_') {
            let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '&');
            let w = w.strip_suffix("'s").unwrap_or(w);
            if !w.is_empty() {
                allowed.insert(w.to_string());
            }
        }
    }
    if let Some(id) = identifier(&all, &allowed) {
        return Err(Rejection::Leak(id));
    }

    // Digits: only numbers the card's own strings or the letter's fine hold.
    let mut ok_numbers: BTreeSet<String> = numbers(&card_text).into_iter().collect();
    if let NarrationCard::Letter {
        fine_euros: Some(f),
        ..
    } = card
    {
        ok_numbers.insert(f.to_string());
    }
    if numbers(&all).iter().any(|n| !ok_numbers.contains(n)) {
        return Err(Rejection::Digits);
    }

    // Names: only from the card and the landmark whitelist.
    check_names(body, &allowed)?;
    if !title.is_empty() && !is_title_case(title) {
        check_names(title, &allowed)?;
    }

    let sents = sentences(body);
    let distinct: BTreeSet<&String> = sents.iter().collect();
    if distinct.len() < sents.len() {
        return Err(Rejection::Repeated);
    }

    if let Some(i) = lexicon::INVENTIONS
        .iter()
        .find(|t| !licensed(t) && !lexicon::find_term(&words, t).is_empty())
    {
        return Err(Rejection::Invented((*i).into()));
    }

    match card {
        NarrationCard::Review { band, tags, .. } => {
            for t in tags.iter().filter(|t| lexicon::is_complaint(**t)) {
                if lexicon::first_match(&words, lexicon::complaint_keywords(*t)).is_none() {
                    return Err(Rejection::ComplaintMissing(*t));
                }
            }
            for (term, by) in lexicon::PROBLEM_WORDS {
                if !lexicon::find_term(&words, term).is_empty()
                    && !by.iter().any(|t| tags.contains(t))
                {
                    return Err(Rejection::UninvitedComplaint((*term).into()));
                }
            }
            if !check_band(lexicon::sentiment(&all), tuning.band(*band)) {
                return Err(Rejection::Sentiment);
            }
        }
        NarrationCard::BreakfastChat { mood, .. } | NarrationCard::FamilyLine { mood, .. } => {
            let s = lexicon::sentiment(&all);
            if (*mood <= tuning.low_mood && s.strong_pos > 0)
                || (*mood >= tuning.high_mood && s.strong_neg > 0)
            {
                return Err(Rejection::Sentiment);
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::{Archetype, Lang};
    use sim_core::ids::{BookingId, GuestId};
    use sim_core::narration::GuestFacts;

    fn review(band: ScoreBand, tags: Vec<FactTag>) -> NarrationCard {
        NarrationCard::Review {
            guest: GuestFacts {
                guest: GuestId(1),
                first_name: "Marco".into(),
                archetype: Archetype::Business,
                lang: Lang::En,
                party: 1,
                wishlist: vec![],
            },
            booking: BookingId(1),
            nights: 3,
            room: "attic".into(),
            band,
            tags,
        }
    }

    fn txt(title: &str, body: &str) -> NarrationText {
        NarrationText {
            title: Some(title.into()),
            body: body.into(),
        }
    }

    fn code(card: &NarrationCard, title: &str, body: &str) -> &'static str {
        match check(card, &txt(title, body)) {
            Ok(()) => "ok",
            Err(r) => r.code(),
        }
    }

    #[test]
    fn strips_empty_think() {
        assert_eq!(strip_think("<think>\n</think>\n{\"a\":1}"), "{\"a\":1}");
    }

    #[test]
    fn complaint_must_be_reflected() {
        let c = review(
            ScoreBand::Mixed,
            vec![FactTag::EasyTransit, FactTag::ThinWalls],
        );
        assert_eq!(
            code(
                &c,
                "Okay stay",
                "The metro was quick and easy. Decent room overall."
            ),
            "complaint_missing"
        );
        assert_eq!(
            code(
                &c,
                "Okay stay",
                "The metro was quick. Sadly the walls were thin."
            ),
            "ok"
        );
    }

    #[test]
    fn uninvited_complaints_are_rejected() {
        let c = review(ScoreBand::Great, vec![FactTag::Spotless]);
        assert_eq!(
            code(&c, "Lovely", "Lovely room, but the shower was broken."),
            "uninvited_complaint"
        );
    }

    #[test]
    fn sentiment_matches_band() {
        let bad = review(ScoreBand::Bad, vec![FactTag::ColdShower]);
        assert_eq!(
            code(
                &bad,
                "Amazing",
                "An amazing stay even though the shower was cold."
            ),
            "sentiment"
        );
        let superb = review(ScoreBand::Superb, vec![FactTag::ComfyBed]);
        assert_eq!(
            code(
                &superb,
                "Fine",
                "It was fine. The bed was comfortable, nothing more."
            ),
            "sentiment"
        );
        assert_eq!(
            code(
                &superb,
                "Perfect",
                "A perfect stay. The bed was so comfortable."
            ),
            "ok"
        );
    }

    #[test]
    fn names_only_from_card_and_whitelist() {
        let c = review(ScoreBand::Good, vec![FactTag::FriendlyHost]);
        assert_eq!(
            code(
                &c,
                "Nice",
                "A nice stay. Our host Pieter was very friendly."
            ),
            "unknown_name"
        );
        assert_eq!(
            code(
                &c,
                "Nice",
                "A nice stay near Amsterdam, and the host was friendly to Marco."
            ),
            "ok"
        );
        // Sentence starts and Title Case titles are not names.
        assert_eq!(
            code(&c, "Good Friendly Stay", "Friendly host. Good stay."),
            "ok"
        );
    }

    #[test]
    fn digits_only_from_the_card() {
        let c = review(ScoreBand::Good, vec![FactTag::FriendlyHost]);
        assert_eq!(code(&c, "Nice", "Good 3 nights, friendly host."), "digits");
        let letter = NarrationCard::Letter {
            from: "municipality".into(),
            subject: "noise".into(),
            fine_euros: Some(1250),
        };
        let t = |b: &str| check(&letter, &txt("Re: noise", b)).map_err(|r| r.code());
        assert_eq!(t("Dear host, a fine of €1,250 applies."), Ok(()));
        assert_eq!(t("Dear host, a fine of €1,500 applies."), Err("digits"));
    }

    #[test]
    fn leaks_profanity_repeats_and_inventions() {
        let c = review(ScoreBand::Good, vec![FactTag::FriendlyHost]);
        assert_eq!(code(&c, "Nice", "Brief. Liked: the friendly host."), "leak");
        assert_eq!(
            code(&c, "Nice", "The host was friendly. FriendlyHost."),
            "leak"
        );
        assert_eq!(code(&c, "Nice", "Good stay, five stars."), "leak");
        assert_eq!(
            code(&c, "Damn nice", "Good stay, friendly host."),
            "profanity"
        );
        assert_eq!(code(&c, "Nice", "Good stay. Good stay."), "repeated");
        assert_eq!(code(&c, "Nice", "The staff were friendly."), "invented");
    }

    #[test]
    fn mood_limits_strong_words() {
        let c = NarrationCard::FamilyLine {
            role: sim_core::domain::household::MemberRole::Teen,
            name: "Sanne".into(),
            need: sim_core::domain::household::Need::Space,
            mood: 0.1,
        };
        let t = NarrationText {
            title: None,
            body: "Sanne beams: \"This is perfect!\"".into(),
        };
        assert_eq!(check(&c, &t), Err(Rejection::Sentiment));
    }
}
