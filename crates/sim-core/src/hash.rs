//! Stable hashing of state for determinism tests and bug reports.
//!
//! We serialise to JSON (field order is declaration order; maps are `BTreeMap`) and run
//! FNV-1a 64 over the bytes. This is slow-ish but simple and identical on every platform,
//! including wasm.

use serde::Serialize;

/// FNV-1a 64-bit over bytes.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Hash any serialisable value. Panics only if `Serialize` fails, which cannot happen
/// for plain data structs.
pub fn state_hash<T: Serialize>(value: &T) -> u64 {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    fnv1a64(&bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_vector() {
        assert_eq!(super::fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
