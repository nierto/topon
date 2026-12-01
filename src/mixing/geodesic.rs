//! Geodesic mixing — hyperbolic space geodesic walks.
//!
//! Exploits the exponential volume growth of hyperbolic space by parsing
//! input as a hierarchy of labels and walking along geodesics via `exp_map`.
//! Parent labels sit closer to the origin; deeper labels move outward.
//!
//! This mixer is special: it produces hyperboloid-model output directly
//! rather than raw components for generic manifold projection.
//!
//! ## Walk limits (radius budget + depth cap)
//!
//! Every walk is bounded by [`WalkLimits`]:
//!
//! - **Radius budget** (default 12.0): the cumulative geodesic step length is
//!   clamped so the walked point never leaves a ball of radius `radius_budget`
//!   around the origin. The hyperboloid time component is `x₀ = cosh(r)`, which
//!   grows exponentially in `r` while fixed-point range grows only linearly in
//!   bits — so the range is log-bounded in EVERY format and the budget is an
//!   intrinsic requirement, not a workaround. At Q22.10 (±2,097,151 integer
//!   range) `cosh(r)` overflows at r ≈ 15.2; budget 12 (cosh ≈ 81,377) leaves
//!   headroom for downstream tangent/exp_map arithmetic.
//! - **Depth cap** (default 8): paths deeper than `max_depth` non-empty labels
//!   are an upstream (taxonomy builder) bug and fail loudly with
//!   [`ToponError::DepthExceeded`] rather than silently truncating.
//!
//! With the default harmonic step schedule (step at depth d = 1/(d+1), which
//! shrinks with depth) a depth-8 walk uses at most H₈ ≈ 2.72 of the budget,
//! so the clamp never binds in normal operation — it is a safety invariant.

use alloc::vec::Vec;
use g_math::fixed_point::imperative::FixedVector;
use g_math::fixed_point::Q64_64;

use crate::core::constants::constant_bank;
use crate::core::equidistribution::wave_fold;
use crate::core::format::{zero_vec, FixedFormat};
use crate::core::manifold::hyperboloid_lift;
use crate::core::wrapping::{wrapping_add, wrapping_from_int, wrapping_mul};
use crate::ToponError;

/// Cap on how many harmonic step sizes (`1 / (depth + 1)`) are precomputed at
/// construction so large custom `max_depth` values do not over-allocate.
const MAX_PRECOMPUTED_STEPS: usize = 64;

/// Which end of the separated input is the hierarchy root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabelOrder {
    /// Root is the LAST label (domain names: `sub.example.com` → root `com`).
    /// This is the historical default.
    RootLast,
    /// Root is the FIRST label (taxonomy paths: `science/physics/quantum`).
    RootFirst,
}

/// Hard bounds on a geodesic walk. See module docs for rationale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkLimits<T: FixedFormat = Q64_64> {
    /// Maximum number of non-empty labels in one path.
    pub max_depth: usize,
    /// Maximum cumulative geodesic step length from the origin (must be >= 0).
    pub radius_budget: T,
}

impl<T: FixedFormat> Default for WalkLimits<T> {
    fn default() -> Self {
        WalkLimits {
            max_depth: 8,
            radius_budget: T::try_from_int_val(12).unwrap_or_else(|_| T::one_val()),
        }
    }
}

/// Incremental state of a geodesic walk down a hierarchy.
///
/// Obtained from [`HierarchicalHasher::walk_origin`](crate::HierarchicalHasher::walk_origin),
/// advanced one label at a time with
/// [`HierarchicalHasher::walk_step`](crate::HierarchicalHasher::walk_step),
/// finalized with [`HierarchicalHasher::finish`](crate::HierarchicalHasher::finish).
/// Cloning a walk at an interior node lets callers amortize shared prefixes:
/// positioning an entire taxonomy is one `walk_step` per tree NODE instead of
/// one full walk per LEAF.
#[derive(Clone, Debug, PartialEq)]
pub struct GeodesicWalk<T: FixedFormat = Q64_64> {
    point: FixedVector<T>,
    depth: usize,
    used_radius: T,
}

impl<T: FixedFormat> Eq for GeodesicWalk<T> {}

impl<T: FixedFormat> GeodesicWalk<T> {
    /// Current on-hyperboloid point (not yet re-lifted; see `finish`).
    pub fn point(&self) -> &FixedVector<T> {
        &self.point
    }

    /// Number of labels consumed so far.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Cumulative geodesic step length consumed from the radius budget.
    pub fn used_radius(&self) -> T {
        self.used_radius
    }
}

/// Geodesic mixer for tree-structured input.
#[derive(Clone, Debug)]
pub struct GeodesicMixer<T: FixedFormat> {
    constants: Vec<T>,
    step_sizes: Vec<T>,
    separator: u8,
    order: LabelOrder,
    limits: WalkLimits<T>,
}

impl<T: FixedFormat> GeodesicMixer<T> {
    /// # Errors
    ///
    /// [`ToponError::InvalidConfig`] if `dimension` is zero or exceeds the
    /// prime table / format range, or if `limits.radius_budget` is negative.
    pub fn with_order_and_limits(
        dimension: usize,
        separator: u8,
        order: LabelOrder,
        limits: WalkLimits<T>,
    ) -> Result<Self, ToponError> {
        if limits.radius_budget < T::ZERO_VAL {
            return Err(ToponError::InvalidConfig);
        }
        let constants = constant_bank::<T>(dimension)?;
        let precompute_count = limits.max_depth.min(MAX_PRECOMPUTED_STEPS);
        let mut step_sizes = Vec::with_capacity(precompute_count);
        for d in 0..precompute_count {
            let denom = T::try_from_int_val(d as i32 + 1).map_err(|_| ToponError::InvalidConfig)?;
            step_sizes.push(T::one_val().try_div_val(denom)?);
        }
        Ok(GeodesicMixer {
            constants,
            step_sizes,
            separator,
            order,
            limits,
        })
    }

    /// The configured walk limits.
    pub fn limits(&self) -> &WalkLimits<T> {
        &self.limits
    }

    /// Look up or compute the harmonic step size `1 / (depth + 1)`.
    #[inline]
    fn step_size_for(&self, depth: usize) -> Result<T, ToponError> {
        if let Some(&s) = self.step_sizes.get(depth) {
            return Ok(s);
        }
        let d_i32 = i32::try_from(depth)
            .ok()
            .and_then(|d| d.checked_add(1))
            .ok_or(ToponError::MathOverflow)?;
        let denom = T::try_from_int_val(d_i32)?;
        Ok(T::one_val().try_div_val(denom)?)
    }

    /// Hash a single label's bytes into a spatial direction vector.
    fn label_to_direction(
        &self,
        label: &[u8],
        depth: usize,
        dim: usize,
    ) -> Result<Vec<T>, ToponError> {
        let n = self.constants.len();
        let mut direction = zero_vec::<T>(dim);
        let depth_offset = depth.wrapping_mul(37);

        for (pos, &byte) in label.iter().enumerate() {
            let byte_fp = wrapping_from_int::<T>(byte as i32 + 1);
            let pos_fp = wrapping_from_int::<T>((pos as i32).wrapping_add(1));

            for (d, component) in direction.iter_mut().enumerate() {
                let c = self.constants[(pos + d + depth_offset) % n];
                *component =
                    wrapping_add(*component, wrapping_mul(wrapping_mul(byte_fp, c), pos_fp));
            }
        }

        for component in direction.iter_mut() {
            *component = wave_fold(*component)?;
        }

        Ok(direction)
    }

    /// Build a tangent vector at `point` on the hyperboloid from spatial components.
    fn build_tangent(
        &self,
        point: &FixedVector<T>,
        spatial: &[T],
        step_size: T,
        dim: usize,
    ) -> Result<FixedVector<T>, ToponError> {
        let p = T::vec_as_slice(point);
        // Minkowski orthogonality: v₀ = Σ(vᵢ · pᵢ) / p₀
        let mut spatial_dot = T::ZERO_VAL;
        for d in 0..dim {
            let prod = spatial[d].try_mul_val(p[d + 1])?;
            spatial_dot = spatial_dot.try_add_val(prod)?;
        }
        let v0 = spatial_dot.try_div_val(p[0])?;

        let mut tangent_components = Vec::with_capacity(dim + 1);
        tangent_components.push(v0);
        tangent_components.extend_from_slice(spatial);
        let tangent = T::vec_from_slice(&tangent_components);

        let norm = T::hyperbolic_norm(dim, point, &tangent);
        if norm.is_zero_val() {
            return Ok(tangent);
        }

        let scale = step_size.try_div_val(norm)?;
        Ok(T::vec_scale_checked(&tangent, scale)?)
    }

    /// Start a walk at the hyperboloid origin `(1, 0, ..., 0)`.
    pub fn walk_origin(&self, dimension: usize) -> GeodesicWalk<T> {
        let mut origin = zero_vec::<T>(dimension + 1);
        origin[0] = T::one_val();
        GeodesicWalk {
            point: T::vec_from_slice(&origin),
            depth: 0,
            used_radius: T::ZERO_VAL,
        }
    }

    /// Advance a walk by one label (one hierarchy level).
    ///
    /// The step length follows the harmonic depth-decay schedule
    /// `1 / (depth + 1)` — deeper labels take progressively smaller steps —
    /// and is clamped so `used_radius` never exceeds the radius budget.
    /// Exceeding `max_depth` fails loudly.
    ///
    /// # Errors
    ///
    /// - [`ToponError::InvalidDomain`] if `label` is empty.
    /// - [`ToponError::InvalidConfig`] if `walk` came from a hasher with a
    ///   different dimension.
    /// - [`ToponError::DepthExceeded`] if `walk.depth() >= max_depth`.
    /// - [`ToponError::MathOverflow`] if hyperbolic arithmetic overflows `T`.
    pub fn walk_step(
        &self,
        walk: &GeodesicWalk<T>,
        label: &[u8],
        dimension: usize,
    ) -> Result<GeodesicWalk<T>, ToponError> {
        if label.is_empty() {
            return Err(ToponError::InvalidDomain);
        }
        if T::vec_as_slice(&walk.point).len() != dimension + 1 {
            return Err(ToponError::InvalidConfig);
        }
        if walk.depth >= self.limits.max_depth {
            return Err(ToponError::DepthExceeded {
                max_depth: self.limits.max_depth,
            });
        }

        let spatial = self.label_to_direction(label, walk.depth, dimension)?;

        // Harmonic depth decay: step shrinks with depth (precomputed for common depths).
        let mut step_size = self.step_size_for(walk.depth)?;

        // Radius budget: clamp the step to whatever budget remains. The walked
        // point's distance from origin is bounded by the cumulative step
        // length (triangle inequality), so this bounds cosh(r) too.
        let remaining = self.limits.radius_budget.try_sub_val(walk.used_radius)?;
        if remaining <= T::ZERO_VAL {
            // Budget exhausted: the point stops moving. Unreachable with the
            // default limits (H₈ ≈ 2.72 < 12) — safety clamp only.
            return Ok(GeodesicWalk {
                point: walk.point.clone(),
                depth: walk.depth + 1,
                used_radius: walk.used_radius,
            });
        }
        if step_size > remaining {
            step_size = remaining;
        }

        let tangent = self.build_tangent(&walk.point, &spatial, step_size, dimension)?;
        let point = T::hyperbolic_exp_map(dimension, &walk.point, &tangent)?;
        let used_radius = walk.used_radius.try_add_val(step_size)?;

        Ok(GeodesicWalk {
            point,
            depth: walk.depth + 1,
            used_radius,
        })
    }

    /// Finalize a walk: re-project to enforce the hyperboloid constraint.
    ///
    /// # Errors
    ///
    /// - [`ToponError::InvalidConfig`] if `walk` came from a hasher with a
    ///   different dimension.
    /// - [`ToponError::MathOverflow`] if re-lifting overflows `T`.
    pub fn finish(
        &self,
        walk: &GeodesicWalk<T>,
        dimension: usize,
    ) -> Result<FixedVector<T>, ToponError> {
        let slice = T::vec_as_slice(&walk.point);
        if slice.len() != dimension + 1 {
            return Err(ToponError::InvalidConfig);
        }
        hyperboloid_lift(&slice[1..])
    }

    /// Mix input as a separator-delimited hierarchy, producing hyperboloid coordinates.
    pub fn mix_hierarchical(
        &self,
        input: &[u8],
        dimension: usize,
    ) -> Result<FixedVector<T>, ToponError> {
        let mut labels: Vec<&[u8]> = input.split(|&b| b == self.separator).collect();
        if self.order == LabelOrder::RootLast {
            labels.reverse();
        }

        let mut walk = self.walk_origin(dimension);
        for label in labels {
            if label.is_empty() {
                continue;
            }
            walk = self.walk_step(&walk, label, dimension)?;
        }

        self.finish(&walk, dimension)
    }
}
