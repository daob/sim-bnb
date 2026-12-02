//! Deterministic maths for simulation code.
//!
//! `+ - * / sqrt` are exactly specified by IEEE 754 and give the same bits everywhere.
//! Transcendental functions (`ln`, `exp`, `pow`, `cos`…) are not: the native build uses
//! the platform maths library and wasm uses another, so the same seed could play out
//! differently. Simulation code must use these wrappers (pure-Rust `libm`) instead of the
//! `f64` methods; clippy enforces it (`clippy.toml`).

/// Natural logarithm.
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}
/// e^x.
pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}
/// x^y.
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}
/// Cosine.
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
/// Sine.
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
/// Clamp `x` to `lo..=hi`, returning `fallback` when `x` is NaN or infinite.
///
/// `f64::clamp` lets NaN through, so state clamped with it alone can still go non-finite.
/// Use this for every float that is stored in state (moods, conditions, scores).
pub fn clamp_finite(x: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Square root (IEEE-exact; provided for symmetry).
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_finite_clamps_and_replaces_non_finite() {
        assert_eq!(clamp_finite(50.0, 0.0, 100.0, 0.0), 50.0);
        assert_eq!(clamp_finite(-3.0, 0.0, 100.0, 0.0), 0.0);
        assert_eq!(clamp_finite(130.0, 0.0, 100.0, 0.0), 100.0);
        assert_eq!(clamp_finite(f64::NAN, 0.0, 100.0, 7.0), 7.0);
        assert_eq!(clamp_finite(f64::INFINITY, 0.0, 100.0, 7.0), 7.0);
        assert_eq!(clamp_finite(f64::NEG_INFINITY, 0.0, 100.0, 7.0), 7.0);
    }
}
