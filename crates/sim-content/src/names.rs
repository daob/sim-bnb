//! Guest first names per language. The narrator may only use names from here.

use sim_core::domain::guests::Lang;

/// First names for a language.
pub fn first_names(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En => &[
            "Greg", "Emma", "Liam", "Olivia", "Noah", "Ava", "James", "Mia", "Lucas", "Grace",
            "Ethan", "Chloe", "Daniel", "Sophie", "Ryan", "Hannah",
        ],
        Lang::Nl => &[
            "Ilse", "Daan", "Sanne", "Bram", "Femke", "Thijs", "Lotte", "Joris", "Anouk", "Ruben",
        ],
        Lang::De => &[
            "Jonas", "Lena", "Felix", "Marie", "Paul", "Anna", "Leon", "Clara", "Max", "Laura",
        ],
        Lang::Fr => &[
            "Louis", "Chloé", "Hugo", "Léa", "Jules", "Manon", "Arthur", "Camille", "Théo", "Inès",
        ],
    }
}
