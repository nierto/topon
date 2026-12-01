//! Speed hashing mode — throughput-optimized for arbitrary byte input.
//!
//! Uses the expanding multiply-mod-1 sponge: input is absorbed into a small
//! fixed-width lane state in O(len) with ZERO transcendentals, then squeezed
//! with ONE `sin()` call per output dimension. The expanding map guarantees
//! a one-byte change anywhere in the input avalanches through the state.

use g_math::fixed_point::imperative::FixedVector;
use g_math::fixed_point::Q64_64;

use crate::core::config::CoordinateConfig;
use crate::core::format::FixedFormat;
use crate::core::manifold::{self, ManifoldType};
use crate::mixing::chaotic::{ChaoticMixer, ChaoticStream};
use crate::mixing::MixingStrategy;
use crate::{GeometricHash, ToponError};

/// Speed-optimized geometric hasher.
///
/// Uses the expanding multiply-mod-1 sponge — ergodic with positive Lyapunov
/// exponent, computed with only multiply/add/frac in the hot loop.
///
/// Generic over any supported `g_math` fixed-point format `T`, defaulting to
/// [`Q64_64`].
#[derive(Clone, Debug)]
pub struct SpeedHasher<T: FixedFormat = Q64_64> {
    config: CoordinateConfig,
    mixer: ChaoticMixer<T>,
}

/// Incremental streaming hasher created by [`SpeedHasher::streaming`].
///
/// Absorbs arbitrarily chunked byte input into the fixed 8-lane sponge state
/// and produces bit-identical output to [`SpeedHasher::hash`]. Calling
/// [`finalize`](Self::finalize) does not mutate the stream, so callers can
/// snapshot intermediate hashes or clone the state at prefixes.
#[derive(Clone, Debug)]
pub struct SpeedStream<'a, T: FixedFormat = Q64_64> {
    config: CoordinateConfig,
    inner: ChaoticStream<'a, T>,
}

impl<'a, T: FixedFormat> SpeedStream<'a, T> {
    /// Absorb a chunk of bytes into the sponge state.
    pub fn update(&mut self, input: &[u8]) {
        self.inner.update(input);
    }

    /// Finalize the absorbed bytes into a manifold point without consuming or
    /// mutating the stream state.
    pub fn finalize(&self) -> Result<FixedVector<T>, ToponError> {
        let num = manifold::raw_components(self.config.dimension, self.config.manifold_type);
        let components = self.inner.squeeze(num)?;
        let raw = T::vec_from_slice(&components);
        manifold::project_to_manifold(&raw, self.config.manifold_type)
    }
}

impl<T: FixedFormat> SpeedHasher<T> {
    /// Create a speed hasher.
    ///
    /// # Errors
    ///
    /// [`ToponError::InvalidConfig`] if `config` fails
    /// [`CoordinateConfig::validate`] — dimension zero, above `MAX_DIMENSION`,
    /// or beyond what `T`'s integer range can represent.
    pub fn new(config: CoordinateConfig) -> Result<Self, ToponError> {
        config.validate()?;
        let num = manifold::raw_components(config.dimension, config.manifold_type);
        Ok(SpeedHasher {
            mixer: ChaoticMixer::new(num)?,
            config,
        })
    }

    /// Start a streaming hash session backed by this hasher's precomputed
    /// constant bank.
    ///
    /// Feeding chunks via [`SpeedStream::update`] and calling
    /// [`SpeedStream::finalize`] produces bit-identical output to passing the
    /// concatenated bytes to [`GeometricHash::hash`].
    pub fn streaming(&self) -> SpeedStream<'_, T> {
        SpeedStream {
            config: self.config.clone(),
            inner: self.mixer.streaming(),
        }
    }
}

impl<T: FixedFormat> GeometricHash<T> for SpeedHasher<T> {
    fn name(&self) -> &str {
        "Speed (multiply-mod-1 sponge)"
    }

    fn hash(&self, input: &[u8]) -> Result<FixedVector<T>, ToponError> {
        let num = manifold::raw_components(self.config.dimension, self.config.manifold_type);
        let components = self.mixer.mix(input, num)?;
        let raw = T::vec_from_slice(&components);
        manifold::project_to_manifold(&raw, self.config.manifold_type)
    }

    fn output_dimension(&self) -> usize {
        match self.config.manifold_type {
            ManifoldType::Sphere | ManifoldType::Hyperbolic => self.config.dimension + 1,
            ManifoldType::Euclidean => self.config.dimension,
        }
    }

    fn manifold_type(&self) -> ManifoldType {
        self.config.manifold_type
    }
}
