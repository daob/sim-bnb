//! Acceptance (NAR-1): every `NarrationCard` kind renders a non-empty template that itself
//! passes the validator, over all variants, bands and fact tags.

use narrator::lexicon::ALL_TAGS;
use narrator::templates::{VARIANTS, render};
use narrator::validate::check;
use narrator::{NarrationCard, NarrationText};
use sim_core::domain::calendar::Season;
use sim_core::domain::guests::{Archetype, Attraction, Lang, MessageTopic};
use sim_core::domain::household::{MemberRole, Need};
use sim_core::ids::{BookingId, GuestId};
use sim_core::narration::{GuestFacts, ScoreBand};

const BANDS: [ScoreBand; 5] = [
    ScoreBand::Bad,
    ScoreBand::Mixed,
    ScoreBand::Good,
    ScoreBand::Great,
    ScoreBand::Superb,
];
const LANGS: [Lang; 4] = [Lang::En, Lang::Nl, Lang::De, Lang::Fr];
const ATTRACTIONS: [Attraction; 8] = [
    Attraction::CentreCanals,
    Attraction::Rijksmuseum,
    Attraction::VanGogh,
    Attraction::AnneFrank,
    Attraction::Keukenhof,
    Attraction::ZaanseSchans,
    Attraction::ConcertVenues,
    Attraction::DiemerparkMuiden,
];
const TOPICS: [MessageTopic; 5] = [
    MessageTopic::Parking,
    MessageTopic::LateArrival,
    MessageTopic::Diet,
    MessageTopic::Plans,
    MessageTopic::SmallTalk,
];
const SEASONS: [Season; 4] = [
    Season::Winter,
    Season::Spring,
    Season::Summer,
    Season::Autumn,
];
const ROLES: [MemberRole; 4] = [
    MemberRole::Host,
    MemberRole::Partner,
    MemberRole::Teen,
    MemberRole::Child,
];
const MOODS: [f64; 7] = [0.0, 0.2, 0.3, 0.5, 0.7, 0.9, 1.0];
/// Review templates combine three independent choices of three, so 27 distinct variants.
const REVIEW_VARIANTS: u64 = 27;

fn guest(lang: Lang, archetype: Archetype, party: u8, wishlist: Vec<Attraction>) -> GuestFacts {
    let names = sim_content::names::first_names(lang);
    GuestFacts {
        guest: GuestId(party as u32),
        first_name: names[party as usize % names.len()].to_string(),
        archetype,
        lang,
        party,
        wishlist,
    }
}

fn assert_ok(card: &NarrationCard, variant: u64) -> NarrationText {
    let t = render(card, variant);
    assert!(!t.body.trim().is_empty(), "empty template for {card:?}");
    if let Err(r) = check(card, &t) {
        panic!("template rejected ({r:?}) for variant {variant} of {card:?}:\n{t:?}");
    }
    t
}

fn review(
    band: ScoreBand,
    tags: Vec<sim_core::domain::stay::FactTag>,
    nights: u32,
) -> NarrationCard {
    NarrationCard::Review {
        guest: guest(Lang::En, Archetype::CitySightseer, 2, vec![]),
        booking: BookingId(1),
        nights,
        room: "guest_room".into(),
        band,
        tags,
    }
}

#[test]
fn every_review_template_passes() {
    for band in BANDS {
        for v in 0..REVIEW_VARIANTS {
            assert_ok(&review(band, vec![], 1), v);
        }
        for a in ALL_TAGS {
            for v in 0..REVIEW_VARIANTS {
                assert_ok(&review(band, vec![a], 2), v);
            }
            for b in ALL_TAGS {
                for v in [0, 13, 26] {
                    assert_ok(&review(band, vec![a, b], 3), v);
                }
            }
        }
        // Highlight plus two complaints, the longest review card.
        for (i, a) in ALL_TAGS.iter().enumerate() {
            let b = ALL_TAGS[(i + 7) % ALL_TAGS.len()];
            let c = ALL_TAGS[(i + 19) % ALL_TAGS.len()];
            for v in 0..REVIEW_VARIANTS {
                assert_ok(&review(band, vec![*a, b, c], 14), v);
            }
        }
    }
}

#[test]
fn review_variants_are_distinct() {
    let card = review(ScoreBand::Great, vec![ALL_TAGS[0], ALL_TAGS[1]], 2);
    let mut seen: Vec<NarrationText> = (0..REVIEW_VARIANTS).map(|v| render(&card, v)).collect();
    seen.sort_by(|a, b| a.body.cmp(&b.body));
    seen.dedup();
    assert_eq!(seen.len() as u64, REVIEW_VARIANTS);
}

#[test]
fn every_other_kind_passes() {
    let tips = sim_content::local::tip_cards();
    let deck = sim_content::cards::event_deck().expect("event deck parses");
    for v in 0..VARIANTS {
        for lang in LANGS {
            for (i, arch) in Archetype::ALL.iter().enumerate() {
                for party in 1..=4u8 {
                    let wish = ATTRACTIONS
                        .iter()
                        .copied()
                        .skip(i % 8)
                        .take(party as usize % 3)
                        .collect();
                    let g = guest(lang, *arch, party, wish);
                    assert_ok(
                        &NarrationCard::GuestBio {
                            guest: g.clone(),
                            beats: vec!["first_trip_abroad".into(), "new_job".into()],
                        },
                        v,
                    );
                    for topic in TOPICS {
                        assert_ok(
                            &NarrationCard::GuestMessage {
                                guest: g.clone(),
                                topic,
                            },
                            v,
                        );
                    }
                    for tip in tips {
                        assert_ok(
                            &NarrationCard::TipAnswer {
                                guest: g.clone(),
                                tip: tip.key.into(),
                                facts: tip.facts.iter().map(|f| f.to_string()).collect(),
                            },
                            v,
                        );
                    }
                    for (mood, season) in MOODS.iter().zip(SEASONS.iter().cycle()) {
                        assert_ok(
                            &NarrationCard::BreakfastChat {
                                guest: g.clone(),
                                beat: "new_job".into(),
                                mood: *mood,
                                season: *season,
                            },
                            v,
                        );
                    }
                }
            }
        }
        for season in SEASONS {
            for mood in MOODS {
                assert_ok(
                    &NarrationCard::BreakfastChat {
                        guest: guest(Lang::Nl, Archetype::Romantic, 2, vec![]),
                        beat: "anniversary".into(),
                        mood,
                        season,
                    },
                    v,
                );
            }
        }
        assert_ok(
            &NarrationCard::TipAnswer {
                guest: guest(Lang::En, Archetype::Budget, 1, vec![]),
                tip: "unknown".into(),
                facts: vec![],
            },
            v,
        );
        for role in ROLES {
            for need in Need::ALL {
                for mood in MOODS {
                    assert_ok(
                        &NarrationCard::FamilyLine {
                            role,
                            name: "Sanne".into(),
                            need,
                            mood,
                        },
                        v,
                    );
                }
            }
        }
        let names = [
            vec![],
            vec!["Ilse".to_string()],
            vec!["Daan".into(), "Sanne".into(), "Femke".into()],
        ];
        let keys: Vec<(String, Vec<String>)> = deck
            .iter()
            .map(|c| {
                (
                    c.key.clone(),
                    c.options.iter().map(|o| o.label.clone()).collect(),
                )
            })
            .chain([(
                "guest_lockout".to_string(),
                vec!["send_a_spare_key".to_string()],
            )])
            .collect();
        for (key, options) in &keys {
            let opts = std::iter::once(None).chain(options.iter().cloned().map(Some));
            for option in opts {
                for n in &names {
                    assert_ok(
                        &NarrationCard::EventFlavour {
                            card: key.clone(),
                            option: option.clone(),
                            names: n.clone(),
                        },
                        v,
                    );
                }
            }
        }
        for from in ["municipality", "neighbour", "housing_association"] {
            for subject in [
                "noise_complaint",
                "permit_renewal",
                "tourist_tax",
                "fire_safety",
            ] {
                for fine in [None, Some(95), Some(250), Some(1500)] {
                    assert_ok(
                        &NarrationCard::Letter {
                            from: from.into(),
                            subject: subject.into(),
                            fine_euros: fine,
                        },
                        v,
                    );
                }
            }
        }
        for year in 1..=4 {
            for parts in [[50; 5], [90, 20, 60, 40, 70], [10, 80, 30, 99, 0], [0; 5]] {
                for hl in [
                    vec![],
                    vec![
                        "first_superb_review".into(),
                        "cat_adopted".into(),
                        "keukenhof_trip".into(),
                        "extra".into(),
                    ],
                ] {
                    assert_ok(
                        &NarrationCard::Epilogue {
                            year,
                            parts,
                            highlights: hl,
                        },
                        v,
                    );
                }
            }
        }
    }
}

#[test]
fn each_kind_has_three_distinct_variants() {
    let g = guest(
        Lang::En,
        Archetype::Business,
        1,
        vec![Attraction::Rijksmuseum],
    );
    let cards = [
        review(ScoreBand::Good, vec![ALL_TAGS[0]], 2),
        NarrationCard::GuestBio {
            guest: g.clone(),
            beats: vec![],
        },
        NarrationCard::GuestMessage {
            guest: g.clone(),
            topic: MessageTopic::Plans,
        },
        NarrationCard::BreakfastChat {
            guest: g.clone(),
            beat: "x".into(),
            mood: 0.8,
            season: Season::Spring,
        },
        NarrationCard::TipAnswer {
            guest: g.clone(),
            tip: "rijksmuseum".into(),
            facts: vec!["The Rijksmuseum is a good choice on a rainy day.".into()],
        },
        NarrationCard::FamilyLine {
            role: MemberRole::Child,
            name: "Bram".into(),
            need: Need::Attention,
            mood: 0.5,
        },
        NarrationCard::EventFlavour {
            card: "boiler_hiccup".into(),
            option: None,
            names: vec![],
        },
        NarrationCard::Letter {
            from: "municipality".into(),
            subject: "noise".into(),
            fine_euros: None,
        },
        NarrationCard::Epilogue {
            year: 1,
            parts: [80, 50, 60, 40, 30],
            highlights: vec![],
        },
    ];
    for card in &cards {
        let mut texts: Vec<NarrationText> = (0..VARIANTS).map(|v| render(card, v)).collect();
        texts.sort_by(|a, b| a.body.cmp(&b.body));
        texts.dedup();
        assert_eq!(texts.len() as u64, VARIANTS, "{card:?}");
    }
}
