//! Local-facts tip cards (GDD "Local tips are a mechanic, not chat"). The narrator may only
//! rephrase these facts. Travel times are approximate and flagged for checking before release.

use sim_core::domain::guests::Attraction;

/// A tip card the host can give.
#[derive(Debug, Clone, PartialEq)]
pub struct TipCard {
    /// Stable key.
    pub key: &'static str,
    /// Interest tags it matches (e.g. "museums", "nature", "concert", "kids", "transit").
    pub tags: &'static [&'static str],
    /// Attraction it helps with, if any.
    pub attraction: Option<Attraction>,
    /// Facts the narrator may use.
    pub facts: &'static [&'static str],
}

/// All tip cards.
pub fn tip_cards() -> &'static [TipCard] {
    &[
        TipCard {
            key: "to_centre",
            tags: &["transit", "centre"],
            attraction: Some(Attraction::CentreCanals),
            facts: &[
                "Diemen station is about 10 minutes' walk from the house.",
                "Trains to Amsterdam Centraal take about 20 minutes.",
            ],
        },
        TipCard {
            key: "rijksmuseum",
            tags: &["museums", "rain"],
            attraction: Some(Attraction::Rijksmuseum),
            facts: &["The Rijksmuseum is a good choice on a rainy day."],
        },
        TipCard {
            key: "van_gogh",
            tags: &["museums"],
            attraction: Some(Attraction::VanGogh),
            facts: &["The Van Gogh Museum uses timed tickets, so book a slot ahead."],
        },
        TipCard {
            key: "anne_frank",
            tags: &["museums", "history"],
            attraction: Some(Attraction::AnneFrank),
            facts: &["Anne Frank House tickets sell out weeks ahead in busy seasons."],
        },
        TipCard {
            key: "keukenhof_bus",
            tags: &["flowers", "daytrip"],
            attraction: Some(Attraction::Keukenhof),
            facts: &[
                "Keukenhof is open from mid-March to mid-May.",
                "Combined bus and entry tickets are sold online.",
            ],
        },
        TipCard {
            key: "zaanse_schans",
            tags: &["daytrip", "kids"],
            attraction: Some(Attraction::ZaanseSchans),
            facts: &["Zaanse Schans has windmills and is a popular day trip."],
        },
        TipCard {
            key: "arena_cluster",
            tags: &["concert"],
            attraction: Some(Attraction::ConcertVenues),
            facts: &["The ArenA, Ziggo Dome and AFAS Live are about 15 minutes away."],
        },
        TipCard {
            key: "diemerpark",
            tags: &["nature", "kids", "cycling"],
            attraction: Some(Attraction::DiemerparkMuiden),
            facts: &[
                "Diemerpark runs along the IJmeer shore.",
                "Muiden castle is a nice bike ride away.",
            ],
        },
    ]
}
