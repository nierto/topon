//! Manifold types, projection, and geodesic distance.
//!
//! Projection and distance delegate to g_math's Riemannian manifold
//! implementations (`Sphere`, `EuclideanSpace`, `HyperbolicSpace`) rather
//! than reimplementing the geometry here.

use alloc::vec::Vec;
use g_math::fixed_point::imperative::FixedVector;

use super::format::FixedFormat;
use crate::ToponError;

/// Which manifold to project coordinates onto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManifoldType {
    /// Unit sphere S^n (ambient dimension = n+1).
    Sphere,
    /// Flat Euclidean R^n.
    Euclidean,
    /// Hyperboloid H^n.
    Hyperbolic,
}

/// Lift spatial components onto the hyperboloid: prepend `x₀ = √(1 + Σxᵢ²)`.
///
/// The single implementation of the hyperboloid constraint, shared by
/// manifold projection and the geodesic mixer's re-projection step.
///
/// Computed at compute tier with a single rounding at the end, and fallible on
/// overflow (returns [`ToponError::MathOverflow`] instead of panicking).
pub fn hyperboloid_lift<T: FixedFormat>(spatial: &[T]) -> Result<FixedVector<T>, ToponError> {
    let x0 = T::hyperboloid_x0(spatial)?;
    let mut components = Vec::with_capacity(spatial.len() + 1);
    components.push(x0);
    components.extend_from_slice(spatial);
    Ok(T::vec_from_slice(&components))
}

/// Project a raw coordinate vector onto the target manifold.
///
/// - **Sphere**: normalize to unit length (errors on the zero vector).
/// - **Euclidean**: pass through unchanged.
/// - **Hyperbolic**: hyperboloid model — prepend `x₀ = √(1 + Σxᵢ²)`.
pub fn project_to_manifold<T: FixedFormat>(
    raw: &FixedVector<T>,
    manifold_type: ManifoldType,
) -> Result<FixedVector<T>, ToponError> {
    match manifold_type {
        ManifoldType::Sphere => {
            let norm_sq = T::vec_length_squared_checked(raw)?;
            if norm_sq.is_zero_val() {
                return Err(ToponError::DegenerateVector);
            }
            // Reciprocal-multiply rather than `normalized()`, which divides
            // once per component. A fixed-point division costs ~200 multiplies,
            // so at S^128 this replaces ~129 divisions with one `inv_sqrt` and
            // 129 multiplies — the dominant cost in sphere-mode hashing.
            let inv_norm = norm_sq.try_inv_sqrt_val()?;
            Ok(T::vec_scale_checked(raw, inv_norm)?)
        }
        ManifoldType::Euclidean => Ok(raw.clone()),
        ManifoldType::Hyperbolic => hyperboloid_lift(T::vec_as_slice(raw)),
    }
}

/// Geodesic distance between two points on the given manifold.
///
/// Delegates to g_math's `Manifold::distance`: great-circle distance on the
/// sphere, straight-line distance in Euclidean space, and hyperbolic distance
/// on the hyperboloid. Both points must lie on the manifold (as all Topon
/// hash outputs do).
///
/// # Errors
///
/// - [`ToponError::InvalidConfig`] if `a` and `b` have different lengths, if
///   they are empty, or if a Sphere/Hyperbolic vector has fewer than 2
///   ambient components.
/// - [`ToponError::MathOverflow`] if the distance computation overflows `T`.
pub fn geodesic_distance<T: FixedFormat>(
    a: &FixedVector<T>,
    b: &FixedVector<T>,
    manifold_type: ManifoldType,
) -> Result<T, ToponError> {
    let a_len = T::vec_as_slice(a).len();
    let b_len = T::vec_as_slice(b).len();
    if a_len != b_len || a_len == 0 {
        return Err(ToponError::InvalidConfig);
    }
    if matches!(manifold_type, ManifoldType::Sphere | ManifoldType::Hyperbolic) && a_len < 2 {
        return Err(ToponError::InvalidConfig);
    }
    Ok(T::manifold_distance(a, b, manifold_type)?)
}

/// Number of raw components to generate before manifold projection.
pub fn raw_components(dimension: usize, manifold_type: ManifoldType) -> usize {
    match manifold_type {
        ManifoldType::Sphere => dimension + 1,
        ManifoldType::Euclidean | ManifoldType::Hyperbolic => dimension,
    }
}
