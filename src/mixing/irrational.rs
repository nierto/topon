//! Irrational mixing — the proven-quality strategy.
//!
//! Each dimension gets a unique `√p` constant. Input bytes are mixed via
//! dual-constant addressing with periodic `sin()` folding every 4 bytes.
//! Best empirical metrics of all strategies (eff dim 16.3/17, min dist 0.74
//! on S^16).

use alloc::vec::Vec;

use crate::core::constants::constant_bank;
use crate::core::equidistribution::WeylAccumulator;
use crate::core::format::FixedFormat;
use crate::core::wrapping::{wrapping_from_int, wrapping_mul};
use crate::ToponError;

use super::MixingStrategy;

const FOLD_PERIOD: usize = 4;
const CHUNK_SIZE: usize = 64;

/// Irrational mixing with per-dimension `√p` constants.
#[derive(Clone, Debug)]
pub struct IrrationalMixer<T: FixedFormat> {
    constants: Vec<T>,
}

impl<T: FixedFormat> IrrationalMixer<T> {
    /// # Errors
    ///
    /// [`ToponError::InvalidConfig`] if `num_constants` exceeds the prime table
    /// or `T`'s integer range.
    pub fn new(num_constants: usize) -> Result<Self, ToponError> {
        Ok(IrrationalMixer {
            constants: constant_bank::<T>(num_constants.max(1))?,
        })
    }
}

impl<T: FixedFormat> MixingStrategy<T> for IrrationalMixer<T> {
    fn mix(&self, input: &[u8], num_components: usize) -> Result<Vec<T>, ToponError> {
        let n = self.constants.len();
        let mut accumulators: Vec<WeylAccumulator<T>> = (0..num_components)
            .map(|d| WeylAccumulator::with_constant(self.constants[d % n], d))
            .collect();

        // Process input in stack-allocated 64-byte chunks: avoids an O(len)
        // heap allocation for `positional` while keeping the precomputed
        // `byte_fp * pos_fp` values hot in L1 cache across all dimensions.
        let mut chunk_buf = [T::ZERO_VAL; CHUNK_SIZE];
        for (chunk_idx, chunk) in input.chunks(CHUNK_SIZE).enumerate() {
            let base_pos = chunk_idx * CHUNK_SIZE;
            for (offset, &byte) in chunk.iter().enumerate() {
                let pos = base_pos + offset;
                chunk_buf[offset] = wrapping_mul(
                    wrapping_from_int::<T>(byte as i32 + 1),
                    wrapping_from_int::<T>((pos as i32).wrapping_add(1)),
                );
            }
            let positional = &chunk_buf[..chunk.len()];
            for (dim_index, acc) in accumulators.iter_mut().enumerate() {
                for (offset, &base) in positional.iter().enumerate() {
                    let pos = base_pos + offset;
                    // Dual-constant addressing: coprime strides avoid alignment
                    let secondary = self.constants[(pos * 7 + dim_index * 3 + 1) % n];
                    let contribution = wrapping_mul(base, secondary);
                    acc.absorb_with_periodic_fold(contribution, pos, FOLD_PERIOD)?;
                }
            }
        }

        accumulators.iter().map(|acc| Ok(acc.fold()?)).collect()
    }
}
