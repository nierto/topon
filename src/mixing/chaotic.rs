//! Chaotic mixing — expanding multiply-mod-1 sponge (speed mode).
//!
//! Absorbs input into a small fixed-width state (`LANES` fixed-point lanes,
//! independent of output dimension) via the expanding map
//!
//! ```text
//! lane ← frac(lane · √P + injection)
//! ```
//!
//! `frac(x · √P)` is a beta-transformation with irrational base — ergodic
//! with positive Lyapunov exponent `ln(√P)`, so a perturbation *grows* every
//! step instead of decaying. On Q-format storage the same operation is
//! exactly Knuth's multiplicative hashing, which is why it stays
//! well-behaved in exact binary fixed point (piecewise-linear maps like the
//! tent map collapse there: each doubling shifts in a zero bit).
//!
//! Cost: O(len + dim) — `LANES` multiply-adds per input byte, zero
//! transcendentals in the absorb loop, and ONE `sin()` per output dimension
//! in the squeeze step.

use alloc::vec::Vec;

use crate::core::constants::{constant_bank, sqrt_nth_prime};
use crate::core::equidistribution::{frac, wave_fold};
use crate::core::format::FixedFormat;
use crate::core::wrapping::{wrapping_add, wrapping_from_int, wrapping_mul};
use crate::ToponError;

use super::MixingStrategy;

/// Number of state lanes. Total internal state = `LANES × frac_bits` bits.
pub(crate) const LANES: usize = 8;

/// Cross-lane diffusion rounds after absorption, so the final input bytes
/// avalanche through the full state before squeezing.
const FINALIZE_ROUNDS: usize = 4;

/// Prime-table offset for the per-lane multipliers: √p₉₆..√p₁₀₃ ≈ 22.4–23.9,
/// giving ~4.5 bits of expansion per absorb step.
const MULTIPLIER_BASE: usize = 96;

/// Speed-optimized mixing via an expanding multiply-mod-1 sponge.
#[derive(Clone, Debug)]
pub struct ChaoticMixer<T: FixedFormat> {
    /// √p bank used for byte injection and the squeeze step.
    constants: Vec<T>,
    /// Per-lane expanding multipliers (large √p, pairwise distinct).
    multipliers: [T; LANES],
    /// 1/257, the byte-normalization factor. Precomputed because division is
    /// ~200× the cost of a multiply in fixed point, and this value is
    /// constant across every hash.
    inv_257: T,
}

impl<T: FixedFormat> ChaoticMixer<T> {
    /// # Errors
    ///
    /// [`ToponError::InvalidConfig`] if `num_constants` exceeds the prime table
    /// or `T`'s integer range cannot represent the required constants.
    pub fn new(num_constants: usize) -> Result<Self, ToponError> {
        let mut multipliers = [T::ZERO_VAL; LANES];
        for (i, m) in multipliers.iter_mut().enumerate() {
            *m = sqrt_nth_prime::<T>(MULTIPLIER_BASE + i)?;
        }
        let denom = T::try_from_int_val(257).map_err(|_| ToponError::InvalidConfig)?;
        let inv_257 = T::one_val().try_div_val(denom)?;
        Ok(ChaoticMixer {
            constants: constant_bank::<T>(num_constants.max(LANES))?,
            multipliers,
            inv_257,
        })
    }

    /// Deterministic nonzero lane seeds: `frac(√P_i · (i + 1))`.
    fn seed_lanes(&self) -> [T; LANES] {
        let mut lanes = [T::ZERO_VAL; LANES];
        for (i, lane) in lanes.iter_mut().enumerate() {
            *lane = frac(wrapping_mul(
                self.multipliers[i],
                wrapping_from_int::<T>(i as i32 + 1),
            ));
        }
        lanes
    }

    /// Create an incremental sponge stream over this mixer.
    pub fn streaming(&self) -> ChaoticStream<'_, T> {
        ChaoticStream {
            mixer: self,
            lanes: self.seed_lanes(),
            pos: 0,
        }
    }
}

/// Incremental absorption state for [`ChaoticMixer`].
#[derive(Clone, Debug)]
pub struct ChaoticStream<'a, T: FixedFormat> {
    mixer: &'a ChaoticMixer<T>,
    lanes: [T; LANES],
    pos: usize,
}

impl<'a, T: FixedFormat> ChaoticStream<'a, T> {
    /// Absorb a chunk of bytes into the sponge state (zero transcendentals).
    pub fn update(&mut self, input: &[u8]) {
        let n = self.mixer.constants.len();
        let inv_257 = self.mixer.inv_257;
        let mut pos = self.pos;

        // Every byte perturbs every lane; the expanding multiplier then
        // amplifies that perturbation by ~√P per subsequent step, so early
        // bytes influence the state MORE than late ones, never less.
        for &byte in input {
            let byte_norm = wrapping_mul(wrapping_from_int::<T>(byte as i32 + 1), inv_257);
            for (i, lane) in self.lanes.iter_mut().enumerate() {
                let injection = wrapping_mul(byte_norm, self.mixer.constants[(pos + i) % n]);
                *lane = frac(wrapping_add(
                    wrapping_mul(*lane, self.mixer.multipliers[i]),
                    injection,
                ));
            }
            pos = pos.wrapping_add(1);
        }

        self.pos = pos;
    }

    /// Finalize and squeeze `num_components` raw coordinates without mutating
    /// the stream state (allowing intermediate snapshots as well as terminal
    /// finalization).
    pub fn squeeze(&self, num_components: usize) -> Result<Vec<T>, ToponError> {
        let n = self.mixer.constants.len();
        let mut lanes = self.lanes;

        // Phase 2: Finalize — cross-lane diffusion so the last bytes of the
        // input avalanche through all lanes. Still zero transcendentals.
        for _ in 0..FINALIZE_ROUNDS {
            for i in 0..LANES {
                let neighbor = lanes[(i + 1) % LANES];
                lanes[i] = frac(wrapping_add(
                    wrapping_mul(lanes[i], self.mixer.multipliers[i]),
                    neighbor,
                ));
            }
        }

        // Phase 3: Squeeze — ONE sin() per output dimension. Each dimension
        // pairs the lanes with a shifted window of the √p bank; since the
        // bank holds at least num_components constants, the windows are
        // distinct for every dimension regardless of bank size.
        let mut components = Vec::with_capacity(num_components);
        for d in 0..num_components {
            let mut acc = T::ZERO_VAL;
            for (i, &lane) in lanes.iter().enumerate() {
                acc = wrapping_add(acc, wrapping_mul(lane, self.mixer.constants[(d + i) % n]));
            }
            components.push(wave_fold(wrapping_mul(acc, self.mixer.constants[d % n]))?);
        }

        Ok(components)
    }
}

impl<T: FixedFormat> MixingStrategy<T> for ChaoticMixer<T> {
    fn mix(&self, input: &[u8], num_components: usize) -> Result<Vec<T>, ToponError> {
        let mut stream = self.streaming();
        stream.update(input);
        stream.squeeze(num_components)
    }
}
