//! Seeded, serialisable randomness.
//!
//! Every subsystem draws from its own [`StreamId`] stream, derived from the save seed.
//! Separate streams mean a change in, say, the weather model does not reshuffle every
//! guest in the game: only the stream that changed draws differently.
//!
//! The sampling helpers here ([`chance`], [`uniform`], [`normal`], [`lognormal`],
//! [`poisson`], [`weighted_index`]) are implemented in this crate on purpose, so that their
//! output depends only on our code and the pinned ChaCha8 generator, not on
//! distribution-crate upgrades.

use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One random stream per subsystem. Add a variant at the end when a new subsystem
/// needs its own stream; never reorder (the discriminant seeds the stream).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StreamId {
    /// Weather and the market calendar.
    Calendar,
    /// Booking requests and their acceptance.
    Demand,
    /// Guest generation (traits, wishlists, names).
    Guests,
    /// House systems wear and failures.
    House,
    /// Family needs and host energy.
    Household,
    /// Task execution and mistakes.
    Ops,
    /// Stay scoring noise and review decisions.
    Stay,
    /// Inspections and regulation.
    Rules,
    /// Event deck and storyteller.
    Events,
    /// Narration seeds (never affects state).
    Narration,
    /// Bots and anything else.
    Misc,
}

impl StreamId {
    /// All streams, in order.
    pub const ALL: [StreamId; 11] = [
        StreamId::Calendar,
        StreamId::Demand,
        StreamId::Guests,
        StreamId::House,
        StreamId::Household,
        StreamId::Ops,
        StreamId::Stay,
        StreamId::Rules,
        StreamId::Events,
        StreamId::Narration,
        StreamId::Misc,
    ];
}

/// The set of seeded random streams that belongs to one game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RngStreams {
    seed: u64,
    streams: BTreeMap<StreamId, ChaCha8Rng>,
}

impl RngStreams {
    /// Create all streams from a game seed.
    pub fn new(seed: u64) -> Self {
        let streams = StreamId::ALL
            .iter()
            .map(|&id| (id, stream_rng(seed, id)))
            .collect();
        RngStreams { seed, streams }
    }

    /// The game seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Mutable access to one stream.
    pub fn stream(&mut self, id: StreamId) -> &mut ChaCha8Rng {
        let seed = self.seed;
        self.streams
            .entry(id)
            .or_insert_with(|| stream_rng(seed, id))
    }
}

/// The generator for one stream of one game.
fn stream_rng(seed: u64, id: StreamId) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(splitmix64(seed ^ splitmix64(id as u64 + 1)))
}

/// SplitMix64 finaliser, used to derive independent seeds.
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Uniform float in [0, 1).
pub fn unit(rng: &mut impl RngCore) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// True with probability `p` (clamped to 0..=1).
pub fn chance(rng: &mut impl RngCore, p: f64) -> bool {
    unit(rng) < p.clamp(0.0, 1.0)
}

/// Uniform float in [lo, hi).
pub fn uniform(rng: &mut impl RngCore, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * unit(rng)
}

/// Uniform integer in [lo, hi] (inclusive). Returns `lo` if `hi < lo`.
pub fn range_inclusive(rng: &mut impl RngCore, lo: i64, hi: i64) -> i64 {
    if hi <= lo {
        return lo;
    }
    // Lemire's multiply-shift: no modulo, no overflow on the full i64 range.
    let span = (hi as i128 - lo as i128 + 1) as u128;
    let x = ((rng.next_u64() as u128 * span) >> 64) as i128;
    (lo as i128 + x) as i64
}

/// Normal sample (Box–Muller; consumes two draws).
pub fn normal(rng: &mut impl RngCore, mean: f64, sd: f64) -> f64 {
    let u1 = unit(rng).max(f64::MIN_POSITIVE);
    let u2 = unit(rng);
    mean + sd * (-2.0 * crate::math::ln(u1)).sqrt() * crate::math::cos(std::f64::consts::TAU * u2)
}

/// Log-normal sample with the given log-space mean `mu` and sd `sigma`.
pub fn lognormal(rng: &mut impl RngCore, mu: f64, sigma: f64) -> f64 {
    crate::math::exp(normal(rng, mu, sigma))
}

/// Poisson sample (Knuth; fine for the small rates the game uses, λ < 30).
pub fn poisson(rng: &mut impl RngCore, lambda: f64) -> u32 {
    if lambda <= 0.0 {
        return 0;
    }
    let l = crate::math::exp(-lambda);
    let mut k = 0u32;
    let mut p = 1.0;
    loop {
        p *= unit(rng);
        if p <= l || k > 1000 {
            return k;
        }
        k += 1;
    }
}

/// Index drawn with probability proportional to `weights`. None if all weights are ≤ 0.
pub fn weighted_index(rng: &mut impl RngCore, weights: &[f64]) -> Option<usize> {
    let total: f64 = weights.iter().filter(|w| **w > 0.0).sum();
    if total <= 0.0 {
        return None;
    }
    let mut x = unit(rng) * total;
    for (i, w) in weights.iter().enumerate() {
        if *w > 0.0 {
            if x < *w {
                return Some(i);
            }
            x -= *w;
        }
    }
    weights.iter().rposition(|w| *w > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_are_deterministic_and_independent() {
        let mut a = RngStreams::new(42);
        let mut b = RngStreams::new(42);
        let x: Vec<u64> = (0..5)
            .map(|_| a.stream(StreamId::Demand).next_u64())
            .collect();
        // Drawing from another stream first must not change the Demand stream.
        b.stream(StreamId::Calendar).next_u64();
        let y: Vec<u64> = (0..5)
            .map(|_| b.stream(StreamId::Demand).next_u64())
            .collect();
        assert_eq!(x, y);
        assert_ne!(
            RngStreams::new(1).stream(StreamId::Demand).next_u64(),
            RngStreams::new(2).stream(StreamId::Demand).next_u64()
        );
    }

    #[test]
    fn serde_roundtrip_keeps_position() {
        let mut a = RngStreams::new(7);
        a.stream(StreamId::Guests).next_u64();
        let json = serde_json::to_string(&a).unwrap();
        let mut b: RngStreams = serde_json::from_str(&json).unwrap();
        assert_eq!(
            a.stream(StreamId::Guests).next_u64(),
            b.stream(StreamId::Guests).next_u64()
        );
    }

    #[test]
    fn helpers_in_range() {
        let mut r = ChaCha8Rng::seed_from_u64(1);
        for _ in 0..1000 {
            let u = uniform(&mut r, 2.0, 3.0);
            assert!((2.0..3.0).contains(&u));
            let k = range_inclusive(&mut r, 1, 4);
            assert!((1..=4).contains(&k));
            let _ = range_inclusive(&mut r, i64::MIN, i64::MAX);
        }
        let mean = (0..20_000)
            .map(|_| poisson(&mut r, 3.0) as f64)
            .sum::<f64>()
            / 20_000.0;
        assert!((mean - 3.0).abs() < 0.1, "poisson mean {mean}");
        assert_eq!(weighted_index(&mut r, &[0.0, 0.0]), None);
        assert_eq!(weighted_index(&mut r, &[0.0, 1.0]), Some(1));
    }
}
