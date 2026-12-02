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
/// Square root (IEEE-exact; provided for symmetry).
pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}
