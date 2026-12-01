//! Shared test helpers.
//!
//! The key primitive here is a **format-agnostic fingerprint** of any
//! `FixedVector<T: FixedFormat>`. Formatting each component's raw storage
//! word with `Debug` works uniformly from `i32` (Q16.16) to `I512` (Q256.256)
//! and is exact (unlike `to_f64`, which truncates to 53 mantissa bits).

#![allow(dead_code)] // each integration test binary uses a different subset

use topon::{FixedFormat, FixedVector};

/// FNV-1a over the exact raw bits of every component.
///
/// Exact: two vectors share a fingerprint only if every component's raw
/// fixed-point value renders identically.
pub fn fingerprint_u64<T: FixedFormat>(v: &FixedVector<T>) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET;
    let byte = |b: u8, hash: &mut u64| {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(PRIME);
    };

    let slice = T::vector_slice(v);
    for b in (slice.len() as u64).to_le_bytes() {
        byte(b, &mut hash);
    }
    for &elem in slice {
        for b in format!("{:?}", elem.raw_storage()).into_bytes() {
            byte(b, &mut hash);
        }
        byte(b'|', &mut hash);
    }
    hash
}

/// Hex rendering of [`fingerprint_u64`], for pinning in golden tests.
pub fn fingerprint<T: FixedFormat>(v: &FixedVector<T>) -> String {
    format!("{:016x}", fingerprint_u64(v))
}

/// Lossy conversion to `f64` for test assertions (never used in hash paths).
pub fn to_f64<T: FixedFormat>(v: T) -> f64 {
    f64::from_bits(T::float_bits(v.raw_storage(), 52, 11))
}
