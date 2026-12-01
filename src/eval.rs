//! Evaluation harness for comparing geometric hashing approaches.
//!
//! Computes quantitative metrics over a shared test domain set:
//! collision resistance, distribution quality, inter-dimension
//! correlation, effective dimensionality, avalanche, and determinism.
//!
//! All distances are geodesic distances on the hasher's output manifold
//! (via g_math's `Manifold::distance`), not chordal ambient distances.
//!
//! # Floating point
//!
//! This is the one module in the crate that uses `f64` (and `std`), gated
//! behind the default `eval` feature, and only in the collision-analysis
//! *reporting* and display formatting paths ([`collision_analysis`],
//! [`print_collision_analysis`], [`print_comparison`]): describing a 2^1024
//! position space and its birthday bound means arithmetic in log₂ space, which
//! fixed-point cannot represent. Those values are derived from the
//! configuration, never from hash output, and never convert back into fixed
//! point. Every metric computed *from* hashes — distances, variances,
//! correlation, effective dimensionality — is computed in `T` throughout, and
//! every hash path in the crate is float-free.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use std::println;

use g_math::fixed_point::imperative::FixedVector;
use g_math::fixed_point::Q64_64;

use crate::core::format::{zero_vec, FixedFormat};
use crate::core::manifold::geodesic_distance;
use crate::mixing::chaotic::LANES as SPEED_SPONGE_LANES;
use crate::{GeometricHash, ManifoldType, ToponError};

// ============================================================================
// Result type
// ============================================================================

/// Evaluation results for a single approach.
#[derive(Clone, Debug)]
pub struct EvalResult<T: FixedFormat = Q64_64> {
    pub approach_name: String,
    /// Minimum pairwise geodesic distance (collision resistance).
    pub min_pairwise_distance: T,
    /// Mean pairwise geodesic distance.
    pub mean_pairwise_distance: T,
    /// Minimum geodesic distance under a single-bit input flip (avalanche).
    /// Should be the same order of magnitude as the mean pairwise distance;
    /// a near-zero value means single-byte changes barely move the output.
    pub min_avalanche_distance: T,
    /// Mean geodesic distance under single-bit input flips.
    pub mean_avalanche_distance: T,
    /// Per-component variance (spread in each dimension).
    pub component_variances: Vec<T>,
    /// Mean of component variances.
    pub mean_variance: T,
    /// Variance of component variances (low = uniform spread).
    pub variance_of_variances: T,
    /// Maximum absolute Pearson correlation between any sampled dimension pair.
    pub max_abs_correlation: T,
    /// Variance uniformity participation ratio `(Σ σᵢ²)² / Σ σᵢ⁴`.
    ///
    /// Measures how evenly variance is distributed across coordinate axes
    /// (closer to `output_dim` = more uniform marginal spread; combine with
    /// `max_abs_correlation` to verify axis independence).
    pub effective_dimensionality: T,
    /// Whether determinism check passed.
    pub determinism_verified: bool,
}

// ============================================================================
// Core evaluation
// ============================================================================

/// Evaluate a hasher over a set of test domains.
///
/// # Errors
///
/// - [`ToponError::InvalidDomain`] if `test_domains` is empty.
/// - Propagates any error the hasher or distance/metric computation returns —
///   most commonly [`ToponError::DepthExceeded`] when a hierarchical hasher is
///   given a test path deeper than its `max_depth`, or
///   [`ToponError::MathOverflow`] at a narrow format.
pub fn evaluate_hasher<T: FixedFormat>(
    hasher: &dyn GeometricHash<T>,
    test_domains: &[&str],
) -> Result<EvalResult<T>, ToponError> {
    if test_domains.is_empty() {
        return Err(ToponError::InvalidDomain);
    }

    let n = test_domains.len();
    let manifold = hasher.manifold_type();

    // Hash all domains
    let hashes: Vec<FixedVector<T>> = test_domains
        .iter()
        .map(|d| hasher.hash(d.as_bytes()))
        .collect::<Result<_, _>>()?;

    let output_dim = hasher.output_dimension();
    let n_i32 = i32::try_from(n).map_err(|_| ToponError::MathOverflow)?;
    let n_fp = T::try_from_int_val(n_i32)?;

    // --- Determinism check ---
    let mut determinism_verified = true;
    for d in test_domains {
        let h1 = hasher.hash(d.as_bytes())?;
        let h2 = hasher.hash(d.as_bytes())?;
        if !vectors_equal(&h1, &h2) {
            determinism_verified = false;
            break;
        }
    }

    // --- Pairwise distances ---
    let (min_dist, mean_dist) = pairwise_distances(&hashes, manifold)?;

    // --- Avalanche ---
    let (min_avalanche, mean_avalanche) = avalanche_distances(hasher, test_domains, manifold)?;

    // --- Per-component statistics ---
    let (means, variances) = component_statistics(&hashes, output_dim, n_fp)?;

    // --- Variance of variances ---
    let mean_var = mean_of(&variances)?;
    let var_of_var = variance_of(&variances, mean_var)?;

    // --- Inter-dimension correlation ---
    let max_corr = max_abs_correlation(&hashes, &means, &variances, output_dim)?;

    // --- Effective dimensionality (participation ratio of marginal variances) ---
    let eff_dim = participation_ratio(&variances)?;

    Ok(EvalResult {
        approach_name: hasher.name().to_string(),
        min_pairwise_distance: min_dist,
        mean_pairwise_distance: mean_dist,
        min_avalanche_distance: min_avalanche,
        mean_avalanche_distance: mean_avalanche,
        component_variances: variances,
        mean_variance: mean_var,
        variance_of_variances: var_of_var,
        max_abs_correlation: max_corr,
        effective_dimensionality: eff_dim,
        determinism_verified,
    })
}

// ============================================================================
// Metric implementations
// ============================================================================

fn vectors_equal<T: FixedFormat>(a: &FixedVector<T>, b: &FixedVector<T>) -> bool {
    T::vec_as_slice(a) == T::vec_as_slice(b)
}

fn pairwise_distances<T: FixedFormat>(
    hashes: &[FixedVector<T>],
    manifold: ManifoldType,
) -> Result<(T, T), ToponError> {
    let n = hashes.len();
    let mut min_dist: Option<T> = None;
    let mut sum_dist = T::ZERO_VAL;
    let mut count = 0i32;

    for i in 0..n {
        for j in (i + 1)..n {
            let d = geodesic_distance(&hashes[i], &hashes[j], manifold)?;
            if min_dist.is_none_or(|m| d < m) {
                min_dist = Some(d);
            }
            sum_dist = sum_dist.try_add_val(d)?;
            count = count.checked_add(1).ok_or(ToponError::MathOverflow)?;
        }
    }

    let mean_dist = if count > 0 {
        let count_fp = T::try_from_int_val(count)?;
        sum_dist.try_div_val(count_fp)?
    } else {
        T::ZERO_VAL
    };

    Ok((min_dist.unwrap_or(T::ZERO_VAL), mean_dist))
}

/// Avalanche metric: flip a single bit of one input byte (first, middle, and
/// last positions) and measure the geodesic distance between the original and
/// perturbed hashes. A healthy hash moves the output by the same order of
/// magnitude as the mean pairwise distance for ANY single-bit change.
fn avalanche_distances<T: FixedFormat>(
    hasher: &dyn GeometricHash<T>,
    test_domains: &[&str],
    manifold: ManifoldType,
) -> Result<(T, T), ToponError> {
    let mut min_dist: Option<T> = None;
    let mut sum_dist = T::ZERO_VAL;
    let mut count = 0i32;

    for domain in test_domains {
        let bytes = domain.as_bytes();
        if bytes.is_empty() {
            continue;
        }
        let original = hasher.hash(bytes)?;

        let mut positions = vec![0, bytes.len() / 2, bytes.len() - 1];
        positions.dedup();

        for pos in positions {
            let mut mutated = bytes.to_vec();
            mutated[pos] ^= 0x01; // minimal possible input change: one bit
            let perturbed = hasher.hash(&mutated)?;
            let d = geodesic_distance(&original, &perturbed, manifold)?;
            if min_dist.is_none_or(|m| d < m) {
                min_dist = Some(d);
            }
            sum_dist = sum_dist.try_add_val(d)?;
            count = count.checked_add(1).ok_or(ToponError::MathOverflow)?;
        }
    }

    let mean_dist = if count > 0 {
        let count_fp = T::try_from_int_val(count)?;
        sum_dist.try_div_val(count_fp)?
    } else {
        T::ZERO_VAL
    };

    Ok((min_dist.unwrap_or(T::ZERO_VAL), mean_dist))
}

fn component_statistics<T: FixedFormat>(
    hashes: &[FixedVector<T>],
    output_dim: usize,
    n_fp: T,
) -> Result<(Vec<T>, Vec<T>), ToponError> {
    let mut means = zero_vec::<T>(output_dim);
    let mut variances = zero_vec::<T>(output_dim);

    // Compute means
    for (d, mean_slot) in means.iter_mut().enumerate() {
        let mut sum = T::ZERO_VAL;
        for h in hashes {
            sum = sum.try_add_val(T::vec_as_slice(h)[d])?;
        }
        *mean_slot = sum.try_div_val(n_fp)?;
    }

    // Compute variances
    for d in 0..output_dim {
        let mut sum_sq = T::ZERO_VAL;
        for h in hashes {
            let diff = T::vec_as_slice(h)[d].try_sub_val(means[d])?;
            let sq = diff.try_mul_val(diff)?;
            sum_sq = sum_sq.try_add_val(sq)?;
        }
        variances[d] = sum_sq.try_div_val(n_fp)?;
    }

    Ok((means, variances))
}

fn mean_of<T: FixedFormat>(values: &[T]) -> Result<T, ToponError> {
    if values.is_empty() {
        return Ok(T::ZERO_VAL);
    }
    let mut sum = T::ZERO_VAL;
    for &v in values {
        sum = sum.try_add_val(v)?;
    }
    let len_i32 = i32::try_from(values.len()).map_err(|_| ToponError::MathOverflow)?;
    Ok(sum.try_div_val(T::try_from_int_val(len_i32)?)?)
}

fn variance_of<T: FixedFormat>(values: &[T], mean: T) -> Result<T, ToponError> {
    if values.is_empty() {
        return Ok(T::ZERO_VAL);
    }
    let mut sum_sq = T::ZERO_VAL;
    for &v in values {
        let diff = v.try_sub_val(mean)?;
        sum_sq = sum_sq.try_add_val(diff.try_mul_val(diff)?)?;
    }
    let len_i32 = i32::try_from(values.len()).map_err(|_| ToponError::MathOverflow)?;
    Ok(sum_sq.try_div_val(T::try_from_int_val(len_i32)?)?)
}

fn max_abs_correlation<T: FixedFormat>(
    hashes: &[FixedVector<T>],
    means: &[T],
    variances: &[T],
    output_dim: usize,
) -> Result<T, ToponError> {
    if output_dim < 2 {
        return Ok(T::ZERO_VAL);
    }
    let n_i32 = i32::try_from(hashes.len()).map_err(|_| ToponError::MathOverflow)?;
    let n_fp = T::try_from_int_val(n_i32)?;
    let mut max_corr = T::ZERO_VAL;

    // Precompute standard deviations once.
    let mut stds = Vec::with_capacity(output_dim);
    for &var in variances {
        stds.push(var.try_sqrt_val()?);
    }

    // Stride deterministically across ALL upper-triangular dimension pairs so
    // high-dimensional hashers (e.g. S^128) sample pairs throughout the space
    // rather than only checking dimensions 0 and 1.
    let total_pairs = output_dim * (output_dim - 1) / 2;
    let max_pairs = 200usize;
    let stride = (total_pairs / max_pairs).max(1);
    let mut pair_idx = 0usize;

    for d1 in 0..output_dim {
        let std_d1 = stds[d1];
        for d2 in (d1 + 1)..output_dim {
            let check = pair_idx.is_multiple_of(stride);
            pair_idx += 1;
            if !check {
                continue;
            }
            let std_d2 = stds[d2];
            if std_d1.is_zero_val() || std_d2.is_zero_val() {
                continue;
            }

            let mut cov = T::ZERO_VAL;
            for h in hashes {
                let s = T::vec_as_slice(h);
                let a = s[d1].try_sub_val(means[d1])?;
                let b = s[d2].try_sub_val(means[d2])?;
                cov = cov.try_add_val(a.try_mul_val(b)?)?;
            }
            cov = cov.try_div_val(n_fp)?;

            let denom = std_d1.try_mul_val(std_d2)?;
            if denom.is_zero_val() {
                continue;
            }
            let corr = cov.try_div_val(denom)?;
            let abs_corr = corr.abs_val();
            if abs_corr > max_corr {
                max_corr = abs_corr;
            }
        }
    }

    Ok(max_corr)
}

fn participation_ratio<T: FixedFormat>(variances: &[T]) -> Result<T, ToponError> {
    let mut sum_lambda = T::ZERO_VAL;
    let mut sum_lambda_sq = T::ZERO_VAL;

    for &v in variances {
        sum_lambda = sum_lambda.try_add_val(v)?;
        sum_lambda_sq = sum_lambda_sq.try_add_val(v.try_mul_val(v)?)?;
    }

    if sum_lambda_sq.is_zero_val() {
        return Ok(T::ZERO_VAL);
    }

    Ok(sum_lambda.try_mul_val(sum_lambda)?.try_div_val(sum_lambda_sq)?)
}

// ============================================================================
// Collision probability analysis
// ============================================================================

/// Collision analysis for a geometric hash space.
///
/// All computations in log₂ space to handle astronomically large numbers.
#[derive(Clone, Debug)]
pub struct CollisionAnalysis {
    /// Fixed-point format fractional bits (`T::FRAC_BITS`).
    pub frac_bits: u32,
    /// Intrinsic dimension n (degrees of freedom in the output).
    pub intrinsic_dim: u32,
    /// log₂(distinguishable positions) on the manifold (full-dimension capacity).
    pub log2_positions: f64,
    /// log₂(birthday bound) — population at 50% collision probability.
    pub log2_birthday_bound: f64,
    /// log₂(internal sponge capacity) for `SpeedHasher` (`min(dim, 8) × frac_bits`).
    ///
    /// `SpeedHasher` absorbs into a fixed 8-lane sponge state before squeezing
    /// to `dim` coordinates, so its distinguishable output space is capped at
    /// `8 × frac_bits` bits when `intrinsic_dim > 8`.
    pub log2_speed_sponge_positions: f64,
    /// Maximum input length in bytes.
    pub max_input_bytes: u32,
    /// log₂(possible inputs) — upper bound on distinct inputs.
    pub log2_possible_inputs: f64,
    /// Collision probability for specific population sizes.
    pub population_probs: Vec<(u64, f64)>,
}

/// Compute collision analysis for a given format `T` and configuration.
///
/// `intrinsic_dim` is the number of free degrees of freedom:
/// - Sphere S^n: n (the sphere constraint removes 1 from n+1 ambient dims)
/// - Euclidean R^n: n
/// - Hyperbolic H^n: n (hyperboloid constraint removes 1)
///
/// `max_input_bytes`: maximum domain length (253 for DNS).
pub fn collision_analysis<T: FixedFormat>(
    intrinsic_dim: u32,
    _manifold: ManifoldType,
    max_input_bytes: u32,
) -> CollisionAnalysis {
    let k = T::FRAC_BITS;

    // Distinguishable positions:
    // Each of the intrinsic_dim free components has 2^k distinct values
    // in the range covered by sin folding (roughly [-1, 1]).
    // Total positions ≈ (2^k)^n = 2^{k*n}
    let log2_positions = (k as f64) * (intrinsic_dim as f64);

    // SpeedHasher absorbs into a fixed 8-lane sponge, capping its internal
    // entropy at min(intrinsic_dim, LANES) * k bits.
    let effective_speed_dims = intrinsic_dim.min(SPEED_SPONGE_LANES as u32);
    let log2_speed_sponge_positions = (k as f64) * (effective_speed_dims as f64);

    // Birthday bound: collision at 50% when m ≈ √(π/2 · N)
    // log₂(m) ≈ log₂(positions)/2 + log₂(√(π/2)), where log₂(√(π/2)) ≈ 0.3257
    let log2_birthday = log2_positions / 2.0 + 0.3257;

    // Possible inputs: after normalization (lowercase, a-z 0-9 hyphen dot ≈ 38 chars)
    let log2_inputs_practical = (max_input_bytes as f64) * (38.0_f64).log2();

    let populations: Vec<u64> = vec![
        1_000,           // small network
        1_000_000,       // million domains
        1_000_000_000,   // billion domains
        350_000_000_000, // ~all possible .com domains
    ];

    let population_probs: Vec<(u64, f64)> = populations
        .iter()
        .map(|&m| {
            let log2_m = (m as f64).log2();
            let log2_exponent = 2.0 * log2_m - 1.0 - log2_positions;
            let prob = if log2_exponent > 0.0 {
                1.0
            } else if log2_exponent < -53.0 {
                0.0
            } else {
                let exponent = 2.0_f64.powf(log2_exponent);
                1.0 - (-exponent).exp()
            };
            (m, prob)
        })
        .collect();

    CollisionAnalysis {
        frac_bits: k,
        intrinsic_dim,
        log2_positions,
        log2_birthday_bound: log2_birthday,
        log2_speed_sponge_positions,
        max_input_bytes,
        log2_possible_inputs: log2_inputs_practical,
        population_probs,
    }
}

/// Print collision analysis report for format `T`.
pub fn print_collision_analysis<T: FixedFormat>(
    dim: u32,
    manifold: ManifoldType,
    max_input_bytes: u32,
) {
    let ca = collision_analysis::<T>(dim, manifold, max_input_bytes);
    let manifold_name = match manifold {
        ManifoldType::Sphere => format!("S^{}", dim),
        ManifoldType::Euclidean => format!("R^{}", dim),
        ManifoldType::Hyperbolic => format!("H^{}", dim),
    };

    println!("Collision Probability Analysis");
    println!("==============================");
    println!();
    println!("  Format:            {}", T::format_name());
    println!("  Fractional bits:   {} bits per component", ca.frac_bits);
    println!("  Manifold:          {}", manifold_name);
    println!("  Intrinsic dim:     {}", ca.intrinsic_dim);
    println!("  Max input:         {} bytes (DNS limit: 253)", ca.max_input_bytes);
    println!();
    println!("  Distinguishable positions:  2^{:.0}", ca.log2_positions);
    println!(
        "  Birthday bound (50%):       2^{:.1}  ({:.1e} domains)",
        ca.log2_birthday_bound,
        2.0_f64.powf(ca.log2_birthday_bound.min(1023.0)),
    );
    if dim > SPEED_SPONGE_LANES as u32 {
        let speed_bb = ca.log2_speed_sponge_positions / 2.0 + 0.3257;
        println!(
            "  SpeedHasher 8-lane cap:     2^{:.0} positions (birthday bound 2^{:.1})",
            ca.log2_speed_sponge_positions, speed_bb
        );
    }
    println!(
        "  Possible inputs (practical): 2^{:.0}  (alphabet ~38)",
        ca.log2_possible_inputs
    );
    println!();
    println!("  Population        | P(collision)       | Safety margin (bits)");
    println!("  ------------------+--------------------+---------------------");

    for &(m, prob) in &ca.population_probs {
        let log2_m = (m as f64).log2();
        let margin = ca.log2_birthday_bound - log2_m;
        let prob_str = if prob == 0.0 {
            let log2_prob = 2.0 * log2_m - 1.0 - ca.log2_positions;
            format!("< 2^{:.0} (≈0)", log2_prob)
        } else if prob >= 0.999 {
            "≈ 1.0 (certain)".to_string()
        } else {
            format!("{:.2e}", prob)
        };
        println!(
            "  {:>16}  |  {:<18} |  {:.0}",
            format_population(m),
            prob_str,
            margin
        );
    }
    println!();

    if ca.log2_positions > ca.log2_possible_inputs {
        println!(
            "  --> Output space (2^{:.0}) EXCEEDS input space (2^{:.0}).",
            ca.log2_positions, ca.log2_possible_inputs
        );
        println!("      Collisions are limited by hash quality, not space size.");
    } else {
        println!(
            "  --> Input space (2^{:.0}) exceeds output space (2^{:.0}).",
            ca.log2_possible_inputs, ca.log2_positions
        );
        println!(
            "      Pigeonhole: collisions guaranteed for >2^{:.0} inputs.",
            ca.log2_positions
        );
    }
    println!();

    println!("  Dimension scaling (birthday bound for 50% collision):");
    println!("  -------------------------------------------------------");
    for &d in &[8, 16, 32, 64, 128, 256, 512] {
        let log2_pos = (ca.frac_bits as f64) * (d as f64);
        let log2_bb = log2_pos / 2.0 + 0.3257;
        let feasible = format!("2^{:.0}", log2_pos);
        let birthday = format!("2^{:.0}", log2_bb);
        println!(
            "    dim {:>4}:  positions = {:<12}  birthday bound = {}",
            d, feasible, birthday
        );
    }
    println!();
}

fn format_population(m: u64) -> String {
    if m >= 1_000_000_000_000 {
        format!("{:.0}T", m as f64 / 1e12)
    } else if m >= 1_000_000_000 {
        format!("{:.0}B", m as f64 / 1e9)
    } else if m >= 1_000_000 {
        format!("{:.0}M", m as f64 / 1e6)
    } else if m >= 1_000 {
        format!("{:.0}K", m as f64 / 1e3)
    } else {
        format!("{}", m)
    }
}

// ============================================================================
// Display
// ============================================================================

/// Print a comparison table of evaluation results.
pub fn print_comparison<T: FixedFormat>(results: &[EvalResult<T>]) {
    println!("╔══════════════════════════════════╦══════════════╦══════════════╦══════════════╦══════════════╦══════════════╦══════════════╦══════════════╦═══════╗");
    println!("║ Approach                         ║ Min Dist     ║ Mean Dist    ║ Aval Min     ║ Aval Mean    ║ Mean Var     ║ Max |Corr|   ║ Eff Dim      ║ Det?  ║");
    println!("╠══════════════════════════════════╬══════════════╬══════════════╬══════════════╬══════════════╬══════════════╬══════════════╬══════════════╬═══════╣");

    for r in results {
        println!(
            "║ {:<32} ║ {:>12} ║ {:>12} ║ {:>12} ║ {:>12} ║ {:>12} ║ {:>12} ║ {:>12} ║ {:<5} ║",
            r.approach_name,
            format_fp(r.min_pairwise_distance),
            format_fp(r.mean_pairwise_distance),
            format_fp(r.min_avalanche_distance),
            format_fp(r.mean_avalanche_distance),
            format_fp(r.mean_variance),
            format_fp(r.max_abs_correlation),
            format_fp(r.effective_dimensionality),
            if r.determinism_verified { "yes" } else { "NO" },
        );
    }

    println!("╚══════════════════════════════════╩══════════════╩══════════════╩══════════════╩══════════════╩══════════════╩══════════════╩══════════════╩═══════╝");
    println!();
    println!("Legend (all distances geodesic on the output manifold):");
    println!("  Min Dist  — minimum pairwise distance (higher = better collision resistance)");
    println!("  Mean Dist — mean pairwise distance");
    println!("  Aval Min  — minimum distance under a single-bit input flip");
    println!("              (should be the same order as Mean Dist; ~0 = broken diffusion)");
    println!("  Aval Mean — mean distance under single-bit input flips");
    println!("  Mean Var  — mean per-component variance (higher = better spread)");
    println!("  Max |Corr|— worst inter-dimension Pearson correlation (lower = more independent)");
    println!("  Eff Dim   — marginal variance participation ratio (closer to output_dim = better)");
    println!("  Det?      — determinism check passed");
}

fn format_fp<T: FixedFormat>(v: T) -> String {
    let approx = f64::from_bits(T::float_bits(v.raw_storage(), 52, 11));
    format!("{:.6}", approx)
}
