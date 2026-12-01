//! # Topon — Geodineum Geometric Hash Library
//!
//! Deterministic geometric hashing that maps arbitrary input to points on
//! Riemannian manifolds. Unlike traditional hashes, Topon output has meaningful
//! geometric structure: distances, geodesics, and containment.
//!
//! ## Modes
//!
//! - [`mode::domain`] — Domain name hashing (irrational mixing, proven quality)
//! - [`mode::speed`] — Throughput-optimized (expanding multiply-mod-1 sponge,
//!   including streaming via [`SpeedStream`])
//! - [`mode::hierarchical`] — Tree-structured input on hyperbolic space
//!
//! ## Formats
//!
//! Every hasher is generic over any `g_math` fixed-point format implementing
//! [`FixedFormat`], defaulting to [`Q64_64`]. Multiple formats (e.g.
//! `Fixed<i32, 10>` for vocabulary embeddings and [`Q64_64`] for domains) can
//! coexist in the same binary with zero environment variables or build scripts.
//!
//! ## Quick start
//!
//! ```rust,no_run
//! use topon::{domain_hasher, DomainHash};
//!
//! let hasher = domain_hasher();
//! let coords = hasher.hash_domain("example.geo").unwrap();
//! ```
//!
//! ## Hash stability
//!
//! Hash *values* are part of the public contract, not just the API. Until
//! 1.0 output may change between releases: any release that changes output
//! for any input bumps the minor version; patch releases are bit-identical.
//! Output depends on the chosen fixed-point format `T` — coordinates are
//! comparable only across the same format.

// Core topon uses `#![no_std]` + `alloc` (with zero floating-point tokens).
// Only the optional `eval` feature (and unit tests) pulls in `std`.
#![no_std]
// Determinism is the crate's core guarantee; no part of it needs `unsafe`.
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(any(feature = "eval", test))]
extern crate std;

pub use g_math::fixed_point::{
    Fixed, FixedVector, Q128_128, Q16_16, Q256_256, Q32_32, Q64_64,
};

/// Default fixed-point format (`Q64.64`).
pub type FixedPoint = Q64_64;

pub(crate) mod core;
pub(crate) mod mixing;

pub mod compat;
#[cfg(feature = "eval")]
pub mod eval;
pub mod mode;

// Re-export key types for convenience
pub use crate::core::config::{CoordinateConfig, MAX_DIMENSION};
pub use crate::core::format::FixedFormat;
pub use crate::core::manifold::{geodesic_distance, ManifoldType};
pub use crate::mixing::geodesic::{GeodesicWalk, LabelOrder, WalkLimits};
pub use mode::domain::DomainHasher;
pub use mode::hierarchical::HierarchicalHasher;
pub use mode::speed::{SpeedHasher, SpeedStream};

// ============================================================================
// Error type
// ============================================================================

/// Errors returned by Topon operations.
///
/// Non-exhaustive: new variants may be added in future releases without a
/// major version bump, so downstream `match` arms need a `_` fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToponError {
    /// Input is empty or invalid.
    InvalidDomain,
    /// Underlying g_math overflow during computation.
    MathOverflow,
    /// Dimension, manifold, walk limit, or vector length configuration is
    /// invalid — e.g. dimension is zero, exceeds [`MAX_DIMENSION`] or the
    /// format's range, `radius_budget < 0`, or vector dimensions disagree.
    InvalidConfig,
    /// A zero vector cannot be projected onto the target manifold.
    DegenerateVector,
    /// A hierarchical path has more labels than the configured `max_depth`.
    /// Deep paths are an upstream (taxonomy) bug — fail loudly, never truncate.
    DepthExceeded { max_depth: usize },
}

impl ::core::fmt::Display for ToponError {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            ToponError::InvalidDomain => write!(f, "invalid input"),
            ToponError::MathOverflow => write!(f, "arithmetic overflow"),
            ToponError::InvalidConfig => write!(f, "invalid configuration"),
            ToponError::DegenerateVector => write!(f, "degenerate zero vector"),
            ToponError::DepthExceeded { max_depth } => {
                write!(f, "hierarchy deeper than max_depth = {}", max_depth)
            }
        }
    }
}

impl ::core::error::Error for ToponError {}

impl From<g_math::fixed_point::imperative::OverflowDetected> for ToponError {
    fn from(_: g_math::fixed_point::imperative::OverflowDetected) -> Self {
        ToponError::MathOverflow
    }
}

// ============================================================================
// Core trait
// ============================================================================

/// Core geometric hashing trait.
///
/// Maps raw byte input to a `FixedVector<T>` on a Riemannian manifold.
/// All implementations guarantee determinism, boundedness, and zero float.
pub trait GeometricHash<T: FixedFormat = Q64_64> {
    /// Human-readable name for this hasher.
    fn name(&self) -> &str;

    /// Hash raw bytes to a coordinate vector on the configured manifold.
    fn hash(&self, input: &[u8]) -> Result<FixedVector<T>, ToponError>;

    /// Number of components in the output vector.
    fn output_dimension(&self) -> usize;

    /// The manifold type of the output.
    fn manifold_type(&self) -> ManifoldType;
}

/// Domain-name convenience trait — automatically derived for all `GeometricHash` types.
///
/// Adds `hash_domain()` which normalizes the domain string (lowercase, trim,
/// strip trailing dots) before hashing.
pub trait DomainHash<T: FixedFormat = Q64_64>: GeometricHash<T> {
    fn hash_domain(&self, domain: &str) -> Result<FixedVector<T>, ToponError> {
        let normalized = crate::core::normalize::normalize_domain(domain)?;
        self.hash(normalized.as_bytes())
    }
}

/// Blanket implementation: every `GeometricHash<T>` is also a `DomainHash<T>`.
impl<T: FixedFormat, H: GeometricHash<T>> DomainHash<T> for H {}

// ============================================================================
// Factory functions (default Q64_64 format)
// ============================================================================

/// Create the default domain hasher (irrational mixing, `S^128`, `Q64.64`).
///
/// Infallible: the default [`CoordinateConfig`] is always valid (pinned by
/// `default_config_is_valid`).
///
/// Note that `S^128` is the *quality* default, not the fastest one — it makes
/// 129 passes over the input. For throughput-sensitive callers, construct a
/// [`DomainHasher`] at a smaller dimension, or use [`speed_hasher`].
pub fn domain_hasher() -> DomainHasher<Q64_64> {
    DomainHasher::<Q64_64>::new(CoordinateConfig::default())
        .expect("the default CoordinateConfig is always valid")
}

/// Create a `Q64.64` speed-optimized hasher for arbitrary byte input.
///
/// # Errors
///
/// [`ToponError::InvalidConfig`] if `config` fails [`CoordinateConfig::validate`].
pub fn speed_hasher(config: CoordinateConfig) -> Result<SpeedHasher<Q64_64>, ToponError> {
    SpeedHasher::<Q64_64>::new(config)
}

/// Create a `Q64.64` hierarchical hasher for tree-structured input.
///
/// # Errors
///
/// [`ToponError::InvalidConfig`] if `config` fails [`CoordinateConfig::validate`].
pub fn hierarchical_hasher(
    config: CoordinateConfig,
) -> Result<HierarchicalHasher<Q64_64>, ToponError> {
    HierarchicalHasher::<Q64_64>::new(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the invariant that `domain_hasher()`'s `expect` relies on.
    #[test]
    fn default_config_is_valid() {
        CoordinateConfig::default()
            .validate()
            .expect("default config must stay valid");
        let _ = domain_hasher();
    }
}
