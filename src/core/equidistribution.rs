//! Weyl equidistribution engine — the mathematical heart of Topon.
//!
//! The sequence `{n · α mod 1}` for irrational `α` is equidistributed in [0,1)
//! (Weyl's theorem, 1916). When `α = √p` for prime `p`, and we apply `sin()`
//! as the "wave function collapse," the output is dense and non-periodic in
//! [-1, 1]. Across dimensions, algebraic independence of `√p₁, √p₂, ...` for
//! distinct primes guarantees joint equidistribution on the product space.
//!
//! Note on overflow: accumulator arithmetic deliberately wraps (see
//! [`super::wrapping`]) — the wrap acts as the modular reduction of the
//! state. Before applying `sin()`, [`wave_fold`] reduces the integer part to
//! `[-256, 256)` (preserving all `F` fractional bits and ~81.5 full periods of
//! `2π`) so every fold stays inside `g_math`'s fast compute-tier trig engine
//! across every format and dimension.

use g_math::fixed_point::imperative::OverflowDetected;

use super::constants::sqrt_nth_prime;
use super::format::FixedFormat;
use super::wrapping::{wrapping_add, wrapping_from_int, wrapping_mul};
use crate::ToponError;

/// A Weyl accumulator for one dimension of the hash output.
///
/// Combines input contributions with a unique irrational constant (√p) and
/// provides wave-function folding via `sin()` to produce equidistributed output.
#[derive(Clone, Debug)]
pub struct WeylAccumulator<T: FixedFormat> {
    /// Current accumulated state.
    pub state: T,
    /// The irrational constant for this dimension: √(p_i).
    pub irrational: T,
}

impl<T: FixedFormat> WeylAccumulator<T> {
    /// Create a new accumulator for the given dimension index.
    ///
    /// Computes `√p_i` on the spot. Prefer [`WeylAccumulator::with_constant`]
    /// in hot paths, passing a precomputed constant from a bank.
    ///
    /// # Errors
    ///
    /// [`ToponError::InvalidConfig`] if `dim_index` exceeds the prime table
    /// or `p_i` exceeds the format's integer range.
    #[allow(dead_code)]
    pub fn new(dim_index: usize) -> Result<Self, ToponError> {
        Ok(Self::with_constant(sqrt_nth_prime(dim_index)?, dim_index))
    }

    /// Create an accumulator from a precomputed irrational constant.
    ///
    /// Initialized to `√p_i * (i + 1)` — a dimension-dependent seed.
    #[inline]
    pub fn with_constant(irrational: T, dim_index: usize) -> Self {
        let dim_fp = wrapping_from_int::<T>((dim_index as i32).wrapping_add(1));
        WeylAccumulator {
            state: wrapping_mul(irrational, dim_fp),
            irrational,
        }
    }

    /// Absorb a contribution into the accumulator.
    ///
    /// `acc = acc * irrational + contribution`
    ///
    /// The irrational multiplier ensures no periodic collisions.
    #[inline(always)]
    pub fn absorb(&mut self, contribution: T) {
        self.state = wrapping_add(wrapping_mul(self.state, self.irrational), contribution);
    }

    /// Absorb a contribution, folding via [`wave_fold`] every `period` steps.
    ///
    /// Call with `step` as the current iteration index (0-based).
    #[inline]
    pub fn absorb_with_periodic_fold(
        &mut self,
        contribution: T,
        step: usize,
        period: usize,
    ) -> Result<(), OverflowDetected> {
        self.absorb(contribution);
        if (step + 1).is_multiple_of(period) {
            self.state = wave_fold(self.state)?;
        }
        Ok(())
    }

    /// Fold the accumulated state into (-1, 1) via [`wave_fold`].
    ///
    /// This is the "wave function collapse" — the canonical equidistribution
    /// step that maps the unbounded accumulator to a bounded, dense output.
    #[inline]
    pub fn fold(&self) -> Result<T, OverflowDetected> {
        wave_fold(self.state)
    }
}

/// Wave-function fold: maps any fixed-point value into `(-1, 1)` via `sin()`.
///
/// Reduces the integer part modulo `512` (signed `[-256, 256)`) while keeping
/// every fractional bit intact before calling `try_sin()`. This spans ~81.5
/// full periods of `2π` and keeps every call inside `g_math`'s fast
/// compute-tier trigonometric engine regardless of accumulator magnitude.
#[inline]
pub fn wave_fold<T: FixedFormat>(x: T) -> Result<T, OverflowDetected> {
    x.reduce_for_trig_val().try_sin_val()
}

/// Exact fractional part: `frac(x) = x - ⌊x⌋ ∈ [0, 1)`.
///
/// Computed directly via bit shifts on the two's-complement storage word —
/// zero transcendentals, panic-free over the entire range of `T` (including
/// values outside `i32`).
#[inline(always)]
pub fn frac<T: FixedFormat>(x: T) -> T {
    x.frac_val()
}

#[cfg(test)]
mod tests {
    use super::*;
    use g_math::fixed_point::{Fixed, Q16_16, Q32_32, Q64_64, Q128_128, Q256_256};

    fn check_frac<T: FixedFormat>(parse: fn(&str) -> T) {
        let cases = [
            ("0", "0"),
            ("1", "0"),
            ("-1", "0"),
            ("3.25", "0.25"),
            ("-1.25", "0.75"),
            ("-0.25", "0.75"),
            ("100.5", "0.5"),
        ];
        for (input, expected) in cases {
            assert_eq!(frac(parse(input)), parse(expected), "{} frac({input})", T::format_name());
        }
    }

    #[test]
    fn frac_exact_across_all_formats() {
        check_frac::<Fixed<i32, 10>>(Fixed::<i32, 10>::from_str);
        check_frac::<Q16_16>(Q16_16::from_str);
        check_frac::<Q32_32>(Q32_32::from_str);
        check_frac::<Q64_64>(Q64_64::from_str);
        check_frac::<Q128_128>(Q128_128::from_str);
        check_frac::<Q256_256>(Q256_256::from_str);
    }

    #[test]
    fn frac_handles_extreme_values_without_panicking() {
        // Values far outside i32 range must not panic on wide formats.
        let huge = Q64_64::from_raw(i128::MAX);
        let f = frac(huge);
        assert!(f >= Q64_64::ZERO && f < Q64_64::one());
        let min = Q64_64::from_raw(i128::MIN);
        assert_eq!(frac(min), Q64_64::ZERO);
    }
}
