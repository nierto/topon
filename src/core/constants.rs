//! Irrational constant generation from prime square roots.
//!
//! Each `√p` for prime `p` is irrational and algebraically independent from
//! `√q` for any distinct prime `q`. This guarantees that different dimensions
//! of the hash output have no algebraic relationship — the foundation of the
//! fractal independence property.

use alloc::vec::Vec;
use g_math::fixed_point::tables::prime_table::nth_prime;

use super::format::FixedFormat;
use crate::ToponError;

/// Largest index accepted by [`sqrt_nth_prime`].
///
/// g_math's prime table holds 1,145 primes (`nth_prime(1144) == Some(9973)`,
/// `nth_prime(1145) == None`). Pinned by a unit test below so a table change
/// upstream fails loudly here rather than as an out-of-range error at runtime.
pub const MAX_PRIME_INDEX: usize = 1144;

/// Generate √p for the nth prime p (0-indexed).
///
/// # Errors
///
/// - [`ToponError::InvalidConfig`] if `n` exceeds [`MAX_PRIME_INDEX`], or if
///   the prime `p` does not fit in `T`'s integer range (e.g., high-fraction
///   `Fixed<i32, F>` splits).
/// - [`ToponError::MathOverflow`] if `sqrt(p)` overflows storage.
pub fn sqrt_nth_prime<T: FixedFormat>(n: usize) -> Result<T, ToponError> {
    let p = nth_prime(n).ok_or(ToponError::InvalidConfig)?;
    let p_fp = T::try_from_int_val(p as i32).map_err(|_| ToponError::InvalidConfig)?;
    Ok(p_fp.try_sqrt_val()?)
}

/// Precompute a bank of `n` irrational constants: `[√p₀, √p₁, ..., √pₙ₋₁]`.
///
/// # Errors
///
/// [`ToponError::InvalidConfig`] if `n` exceeds `MAX_PRIME_INDEX + 1`, if
/// `n` is zero, or if any prime in the bank does not fit in `T`'s integer range.
pub fn constant_bank<T: FixedFormat>(n: usize) -> Result<Vec<T>, ToponError> {
    if n == 0 || n > MAX_PRIME_INDEX + 1 {
        return Err(ToponError::InvalidConfig);
    }
    (0..n).map(sqrt_nth_prime::<T>).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use g_math::fixed_point::{Fixed, Q64_64};

    /// Pins the prime-table bound that `MAX_DIMENSION` is derived from.
    #[test]
    fn max_prime_index_matches_table() {
        assert!(nth_prime(MAX_PRIME_INDEX).is_some(), "table shrank");
        assert!(nth_prime(MAX_PRIME_INDEX + 1).is_none(), "table grew");
    }

    #[test]
    fn bank_rejects_empty_and_oversized() {
        assert!(constant_bank::<Q64_64>(0).is_err());
        assert!(constant_bank::<Q64_64>(MAX_PRIME_INDEX + 2).is_err());
        assert!(constant_bank::<Q64_64>(MAX_PRIME_INDEX + 1).is_ok());
        assert!(constant_bank::<Q64_64>(1).is_ok());
    }

    #[test]
    fn narrow_integer_split_returns_error_not_panic() {
        // Fixed<i32, 24> (Q8.24) has integer range [-128, 128). Prime 96 is 509 > 127.
        assert_eq!(
            sqrt_nth_prime::<Fixed<i32, 24>>(96),
            Err(ToponError::InvalidConfig)
        );
        // First few primes (2, 3, 5, 7) fit fine.
        assert!(constant_bank::<Fixed<i32, 24>>(4).is_ok());
    }
}
