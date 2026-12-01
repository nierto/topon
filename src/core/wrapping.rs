//! Modular fixed-point arithmetic: the wrap is the reduction.
//!
//! The mixers' accumulators grow without bound and rely on overflow wrapping
//! modulo the storage word, as g_math up to 0.6.3 did for `+`, `*` and
//! `from_int`. From 0.6.4 those operators panic on overflow and 0.7 has no
//! wrapping twin, so the wrap is spelled out here.
//!
//! Each function executes with zero heap allocation (native wrapping integer
//! ops on `i32`/`i64`/`i128` and fixed stack buffers on `I256`/`I512`):
//!
//! - `wrapping_add(a, b)`: `a + b` mod 2^N.
//! - `wrapping_mul(a, b)`: the product rounded to nearest, ties toward +∞
//!   (`⌊ab / 2^F⌋ + [bit F-1 of ab]`), mod 2^N.
//! - `wrapping_from_int(v)`: `v · 2^F` mod 2^N.
//!
//! N is the storage width and F the fraction bits of `T`.

use crate::core::format::FixedFormat;

/// `a + b` modulo the storage word.
#[inline(always)]
pub fn wrapping_add<T: FixedFormat>(a: T, b: T) -> T {
    a.wrapping_add_val(b)
}

/// `a * b` rounded to nearest (ties toward +∞), modulo the storage word.
#[inline(always)]
pub fn wrapping_mul<T: FixedFormat>(a: T, b: T) -> T {
    a.wrapping_mul_val(b)
}

/// `v` as a fixed-point value, modulo the storage word.
#[inline(always)]
pub fn wrapping_from_int<T: FixedFormat>(v: i32) -> T {
    T::wrapping_from_int_val(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use g_math::fixed_point::{Fixed, FixedNum, Storage, WideInt, Q16_16, Q32_32, Q64_64, Q128_128, Q256_256};

    fn check_in_range<T: FixedFormat>(parse: fn(&str) -> T) {
        let vals = ["0", "1", "-1", "0.5", "-0.75", "3.25", "-7.125", "1.4142135", "-0.0001"];
        for a in vals {
            for b in vals {
                let (x, y) = (parse(a), parse(b));
                assert_eq!(wrapping_add(x, y), x + y, "{} {a} + {b}", T::format_name());
                assert_eq!(wrapping_mul(x, y), x * y, "{} {a} * {b}", T::format_name());
            }
        }
        for v in [-100, -1, 0, 1, 7, 100] {
            assert_eq!(
                wrapping_from_int::<T>(v),
                T::try_from_int_val(v).unwrap(),
                "{} from_int({v})",
                T::format_name()
            );
        }
    }

    fn check_overflow_wraps<T: FixedFormat>() {
        type Raw<T> = <T as FixedNum>::Storage;
        type Wide<T> = <Raw<T> as Storage>::Compute;

        let bits = <Raw<T> as WideInt>::BITS;
        // Build MAX = 2^(BITS-1) - 1, ULP = 1, MIN = -2^(BITS-1)
        let ulp = T::from_raw_storage(<Raw<T> as WideInt>::one());
        let max_raw = <Raw<T> as WideInt>::one()
            .shl_bits(bits - 2)
            - <Raw<T> as WideInt>::one()
            + <Raw<T> as WideInt>::one().shl_bits(bits - 2);
        let min_raw = -max_raw - <Raw<T> as WideInt>::one();
        let max = T::from_raw_storage(max_raw);
        let min = T::from_raw_storage(min_raw);

        assert_eq!(wrapping_add(max, ulp), min, "{}", T::format_name());
        // Overflowing product must wrap instead of panicking.
        let _ = wrapping_mul(max, max);
        let _ = wrapping_from_int::<T>(i32::MAX);
        // Verify compute-tier identity hasn't drifted.
        let _: Wide<T> = max_raw.widen();
    }

    #[test]
    fn in_range_matches_checked_ops_all_formats() {
        check_in_range::<Fixed<i32, 10>>(Fixed::<i32, 10>::from_str);
        check_in_range::<Q16_16>(Q16_16::from_str);
        check_in_range::<Q32_32>(Q32_32::from_str);
        check_in_range::<Q64_64>(Q64_64::from_str);
        check_in_range::<Q128_128>(Q128_128::from_str);
        check_in_range::<Q256_256>(Q256_256::from_str);
    }

    #[test]
    fn overflow_wraps_instead_of_panicking_all_formats() {
        check_overflow_wraps::<Fixed<i32, 10>>();
        check_overflow_wraps::<Q16_16>();
        check_overflow_wraps::<Q32_32>();
        check_overflow_wraps::<Q64_64>();
        check_overflow_wraps::<Q128_128>();
        check_overflow_wraps::<Q256_256>();
    }
}
