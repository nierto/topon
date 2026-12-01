//! Fixed-point format abstraction over `g_math`'s concrete `Fixed<S, F>` types.
//!
//! Every `g_math` format (`Fixed<i32, F>` for `2 <= F <= 30`, `Q32_32`,
//! `Q64_64`, `Q128_128`, `Q256_256`) implements [`FixedFormat`], allowing
//! `topon` hashers to be parameterized by precision at the type level and
//! enabling multiple formats to coexist in the same binary.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use g_math::fixed_point::imperative::manifold::{
    EuclideanSpace, HyperbolicSpace, Manifold, Sphere,
};
use g_math::fixed_point::imperative::matrix_functions::MatrixFunctions;
use g_math::fixed_point::imperative::{FixedVector, OverflowDetected, Scalar};
use g_math::fixed_point::{Compute, Fixed, FixedNum, Storage, WideInt, I256, I512};

use crate::core::manifold::ManifoldType;

mod sealed {
    use g_math::fixed_point::{Fixed, FixedNum, Storage};
    use g_math::fixed_point::imperative::matrix_functions::MatrixFunctions;
    use super::WrappingStorage;

    pub trait Sealed {}

    impl<S: Storage + WrappingStorage, const F: u32> Sealed for Fixed<S, F>
    where
        Fixed<S, F>: FixedNum<Storage = S> + MatrixFunctions,
    {}
}

/// Low-level, zero-allocation modular arithmetic per storage word.
///
/// Specialized for native integer words (`i32`, `i64`, `i128`) and stack-only
/// big-endian truncation for wide words (`I256`, `I512`), completely avoiding
/// heap allocations in hot mixing loops.
#[doc(hidden)]
pub trait WrappingStorage: Storage {
    fn wrapping_add_raw(a: Self, b: Self) -> Self;
    fn truncate_wide(w: Self::Compute) -> Self;
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self;
}

impl WrappingStorage for i32 {
    #[inline(always)]
    fn wrapping_add_raw(a: Self, b: Self) -> Self {
        a.wrapping_add(b)
    }

    #[inline(always)]
    fn truncate_wide(w: i64) -> Self {
        w as i32
    }

    #[inline(always)]
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self {
        v.wrapping_shl(F)
    }
}

impl WrappingStorage for i64 {
    #[inline(always)]
    fn wrapping_add_raw(a: Self, b: Self) -> Self {
        a.wrapping_add(b)
    }

    #[inline(always)]
    fn truncate_wide(w: i128) -> Self {
        w as i64
    }

    #[inline(always)]
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self {
        (v as i64).wrapping_shl(F)
    }
}

impl WrappingStorage for i128 {
    #[inline(always)]
    fn wrapping_add_raw(a: Self, b: Self) -> Self {
        a.wrapping_add(b)
    }

    #[inline(always)]
    fn truncate_wide(w: I256) -> Self {
        ((w.word(0) as u128) | ((w.word(1) as u128) << 64)) as i128
    }

    #[inline(always)]
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self {
        (v as i128).wrapping_shl(F)
    }
}

impl WrappingStorage for I256 {
    #[inline]
    fn wrapping_add_raw(a: Self, b: Self) -> Self {
        Self::truncate_wide(a.widen() + b.widen())
    }

    #[inline]
    fn truncate_wide(w: I512) -> Self {
        let mut buf = [0u8; 32];
        for i in 0..4usize {
            let word = w.word((3 - i) as u32);
            buf[i * 8..(i + 1) * 8].copy_from_slice(&word.to_be_bytes());
        }
        I256::from_be_slice(&buf)
    }

    #[inline]
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self {
        // |v| < 2^31 and F = 128, so v * 2^128 always fits I256 directly.
        I256::from_i64(v as i64).shl_bits(F)
    }
}

impl WrappingStorage for I512 {
    #[inline]
    fn wrapping_add_raw(a: Self, b: Self) -> Self {
        Self::truncate_wide(a.widen() + b.widen())
    }

    #[inline]
    fn truncate_wide(w: <I512 as Storage>::Compute) -> Self {
        let mut buf = [0u8; 64];
        for i in 0..8usize {
            let word = w.word((7 - i) as u32);
            buf[i * 8..(i + 1) * 8].copy_from_slice(&word.to_be_bytes());
        }
        I512::from_be_slice(&buf)
    }

    #[inline]
    fn wrapping_from_int_raw<const F: u32>(v: i32) -> Self {
        // |v| < 2^31 and F = 256, so v * 2^256 always fits I512 directly.
        I512::from_i64(v as i64).shl_bits(F)
    }
}

/// Supported fixed-point formats for Topon geometric hashing.
///
/// Sealed trait implemented for every valid `g_math` binary fixed-point type:
/// - `Fixed<i32, F>` for `2 <= F <= 30` (including [`Q16_16`](crate::Q16_16) and `Fixed<i32, 10>`)
/// - [`Q32_32`](crate::Q32_32)
/// - [`Q64_64`](crate::Q64_64) (default)
/// - [`Q128_128`](crate::Q128_128)
/// - [`Q256_256`](crate::Q256_256)
pub trait FixedFormat:
    Scalar + MatrixFunctions + Eq + Ord + Send + Sync + 'static + sealed::Sealed
{
    /// Zero constant.
    const ZERO_VAL: Self;

    /// Human-readable format name, e.g. `"Q64.64"` or `"Q22.10"`.
    fn format_name() -> String;

    /// View the components of a [`FixedVector`] as a slice in generic code.
    fn vector_slice(v: &FixedVector<Self>) -> &[Self];

    #[doc(hidden)]
    fn one_val() -> Self;

    #[doc(hidden)]
    fn try_from_int_val(v: i32) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn is_zero_val(self) -> bool;

    #[doc(hidden)]
    fn abs_val(self) -> Self;

    #[doc(hidden)]
    fn try_add_val(self, rhs: Self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_sub_val(self, rhs: Self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_mul_val(self, rhs: Self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_div_val(self, rhs: Self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_sin_val(self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_sqrt_val(self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn try_inv_sqrt_val(self) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn wrapping_add_val(self, rhs: Self) -> Self;

    #[doc(hidden)]
    fn wrapping_mul_val(self, rhs: Self) -> Self;

    #[doc(hidden)]
    fn wrapping_from_int_val(v: i32) -> Self;

    /// Exact `self - floor(self) ∈ [0, 1)`, panic-free over the entire domain.
    #[doc(hidden)]
    fn frac_val(self) -> Self;

    /// Sign-extend the low `min(F + 9, BITS)` bits so the value lies in
    /// `[-256, 256)` while retaining all `F` fractional bits.
    #[doc(hidden)]
    fn reduce_for_trig_val(self) -> Self;

    #[doc(hidden)]
    fn vec_from_slice(slice: &[Self]) -> FixedVector<Self>;

    #[doc(hidden)]
    fn vec_zeros(dim: usize) -> FixedVector<Self>;

    #[doc(hidden)]
    fn vec_as_slice(v: &FixedVector<Self>) -> &[Self];

    #[doc(hidden)]
    fn vec_length_squared_checked(v: &FixedVector<Self>) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn vec_scale_checked(v: &FixedVector<Self>, scalar: Self) -> Result<FixedVector<Self>, OverflowDetected>;

    /// Compute-tier `sqrt(1 + Σ x_i²)`, single rounding, fallible on overflow.
    #[doc(hidden)]
    fn hyperboloid_x0(spatial: &[Self]) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn manifold_distance(
        a: &FixedVector<Self>,
        b: &FixedVector<Self>,
        manifold_type: ManifoldType,
    ) -> Result<Self, OverflowDetected>;

    #[doc(hidden)]
    fn hyperbolic_norm(
        dim: usize,
        base: &FixedVector<Self>,
        tangent: &FixedVector<Self>,
    ) -> Self;

    #[doc(hidden)]
    fn hyperbolic_exp_map(
        dim: usize,
        base: &FixedVector<Self>,
        tangent: &FixedVector<Self>,
    ) -> Result<FixedVector<Self>, OverflowDetected>;
}

impl<S: Storage + WrappingStorage, const F: u32> FixedFormat for Fixed<S, F>
where
    Fixed<S, F>: FixedNum<Storage = S> + MatrixFunctions,
{
    const ZERO_VAL: Self = Fixed::ZERO;

    fn format_name() -> String {
        let int_bits = S::BITS - F;
        format!("Q{}.{}", int_bits, F)
    }

    #[inline(always)]
    fn vector_slice(v: &FixedVector<Self>) -> &[Self] {
        v.as_slice()
    }

    #[inline(always)]
    fn one_val() -> Self {
        Fixed::one()
    }

    #[inline(always)]
    fn try_from_int_val(v: i32) -> Result<Self, OverflowDetected> {
        Fixed::try_from_int(v)
    }

    #[inline(always)]
    fn is_zero_val(self) -> bool {
        self.is_zero()
    }

    #[inline(always)]
    fn abs_val(self) -> Self {
        self.abs()
    }

    #[inline(always)]
    fn try_add_val(self, rhs: Self) -> Result<Self, OverflowDetected> {
        self.try_add(rhs)
    }

    #[inline(always)]
    fn try_sub_val(self, rhs: Self) -> Result<Self, OverflowDetected> {
        self.try_sub(rhs)
    }

    #[inline(always)]
    fn try_mul_val(self, rhs: Self) -> Result<Self, OverflowDetected> {
        self.try_mul(rhs)
    }

    #[inline(always)]
    fn try_div_val(self, rhs: Self) -> Result<Self, OverflowDetected> {
        self.try_div(rhs)
    }

    #[inline(always)]
    fn try_sin_val(self) -> Result<Self, OverflowDetected> {
        self.try_sin()
    }

    #[inline(always)]
    fn try_sqrt_val(self) -> Result<Self, OverflowDetected> {
        self.try_sqrt()
    }

    #[inline(always)]
    fn try_inv_sqrt_val(self) -> Result<Self, OverflowDetected> {
        self.try_inv_sqrt()
    }

    #[inline(always)]
    fn wrapping_add_val(self, rhs: Self) -> Self {
        Fixed::from_raw(S::wrapping_add_raw(self.raw(), rhs.raw()))
    }

    #[inline(always)]
    fn wrapping_mul_val(self, rhs: Self) -> Self {
        let product = self.raw().mul_wide(rhs.raw());
        let mut scaled = product.shr_bits(F);
        if product.bit(F - 1) {
            scaled = scaled + <S::Compute as WideInt>::one();
        }
        Fixed::from_raw(S::truncate_wide(scaled))
    }

    #[inline(always)]
    fn wrapping_from_int_val(v: i32) -> Self {
        Fixed::from_raw(S::wrapping_from_int_raw::<F>(v))
    }

    #[inline(always)]
    fn frac_val(self) -> Self {
        let raw = self.raw();
        let floor_raw = raw.shr_bits(F).shl_bits(F);
        Fixed::from_raw(raw - floor_raw)
    }

    #[inline(always)]
    fn reduce_for_trig_val(self) -> Self {
        // Keep 9 signed integer bits ([-256, 256), ~81.5 full periods of 2π)
        // plus all F fractional bits. Keeps every `try_sin()` call inside
        // g_math's fast compute-tier engine across all formats.
        const KEEP_INT_BITS: u32 = 9;
        let keep = F + KEEP_INT_BITS;
        if keep >= S::BITS {
            return self;
        }
        let shift = S::BITS - keep;
        let raw = self.raw();
        Fixed::from_raw(raw.shl_bits(shift).shr_bits(shift))
    }

    #[inline]
    fn vec_from_slice(slice: &[Self]) -> FixedVector<Self> {
        FixedVector::from_slice(slice)
    }

    #[inline]
    fn vec_zeros(dim: usize) -> FixedVector<Self> {
        FixedVector::new(dim)
    }

    #[inline(always)]
    fn vec_as_slice(v: &FixedVector<Self>) -> &[Self] {
        v.as_slice()
    }

    fn vec_length_squared_checked(v: &FixedVector<Self>) -> Result<Self, OverflowDetected> {
        let mut acc = <Compute<Self> as WideInt>::zero();
        for &elem in v.as_slice() {
            let r = elem.raw();
            acc = acc
                .checked_add_wide(r.mul_wide(r))
                .ok_or(OverflowDetected::TierOverflow)?;
        }
        Ok(Fixed::from_raw(Self::downscale_to_storage(acc)?))
    }

    fn vec_scale_checked(
        v: &FixedVector<Self>,
        scalar: Self,
    ) -> Result<FixedVector<Self>, OverflowDetected> {
        let slice = v.as_slice();
        let mut out = Vec::with_capacity(slice.len());
        for &elem in slice {
            out.push(elem.try_mul(scalar)?);
        }
        Ok(FixedVector::from_slice(&out))
    }

    fn hyperboloid_x0(spatial: &[Self]) -> Result<Self, OverflowDetected> {
        let one = Self::one_storage();
        let mut acc = one.mul_wide(one);
        for &elem in spatial {
            let r = elem.raw();
            acc = acc
                .checked_add_wide(r.mul_wide(r))
                .ok_or(OverflowDetected::TierOverflow)?;
        }
        let root = Self::sqrt_at_compute_tier(acc);
        Ok(Fixed::from_raw(Self::downscale_to_storage(root)?))
    }

    fn manifold_distance(
        a: &FixedVector<Self>,
        b: &FixedVector<Self>,
        manifold_type: ManifoldType,
    ) -> Result<Self, OverflowDetected> {
        let len = a.len();
        match manifold_type {
            ManifoldType::Sphere => Sphere { dim: len - 1 }.distance(a, b),
            ManifoldType::Euclidean => EuclideanSpace { dim: len }.distance(a, b),
            ManifoldType::Hyperbolic => HyperbolicSpace { dim: len - 1 }.distance(a, b),
        }
    }

    #[inline]
    fn hyperbolic_norm(
        dim: usize,
        base: &FixedVector<Self>,
        tangent: &FixedVector<Self>,
    ) -> Self {
        HyperbolicSpace { dim }.norm(base, tangent)
    }

    #[inline]
    fn hyperbolic_exp_map(
        dim: usize,
        base: &FixedVector<Self>,
        tangent: &FixedVector<Self>,
    ) -> Result<FixedVector<Self>, OverflowDetected> {
        HyperbolicSpace { dim }.exp_map(base, tangent)
    }
}

/// Helper to create a zeroed Vec of length `n` (keeps callers `no_std` clean).
#[inline]
pub(crate) fn zero_vec<T: FixedFormat>(n: usize) -> Vec<T> {
    vec![T::ZERO_VAL; n]
}
