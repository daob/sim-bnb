//! # sim-content
//!
//! Game data, kept out of rule code so designers can change it without touching logic.
//! Data files live in `data/` and are embedded with `include_str!`, so the wasm build
//! needs no file system.
//!
//! * [`presets`]: starting house layouts and household presets.
//! * [`names`]: guest first names per language.
//! * [`local`]: local-facts tip cards (the only facts the narrator may use about the area).
//! * [`cards`]: the event deck (`data/events.ron`).
//! * [`load_tuning`]: tuning overrides (`data/tuning.ron`) on top of the GDD defaults.

pub mod cards;
pub mod local;
pub mod names;
pub mod presets;

use sim_core::Tuning;

/// Raw tuning override file. Empty `()` means "use the defaults".
pub const TUNING_RON: &str = include_str!("../data/tuning.ron");

/// Error loading a data file.
#[derive(Debug)]
pub struct ContentError(pub String);

impl std::fmt::Display for ContentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "content error: {}", self.0)
    }
}

impl std::error::Error for ContentError {}

/// Load tuning: GDD defaults with any fields from `data/tuning.ron` overriding them.
pub fn load_tuning() -> Result<Tuning, ContentError> {
    parse_tuning(TUNING_RON)
}

/// Parse a tuning RON string. Missing sections keep their defaults.
pub fn parse_tuning(src: &str) -> Result<Tuning, ContentError> {
    ron::from_str(src).map_err(|e| ContentError(e.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn embedded_tuning_parses() {
        let t = super::load_tuning().expect("tuning.ron");
        let d = sim_core::Tuning::default();
        // Overridden fields change; fields left out keep their GDD defaults.
        assert_ne!(t.demand.base_rate, d.demand.base_rate);
        assert_eq!(t.demand.p_ref, d.demand.p_ref);
        assert_eq!(t.rules, d.rules);
    }
}
