//! Free-function convenience API.
//!
//! Provides [`domain_to_coordinates`] (default [`Q64_64`]) and
//! [`domain_to_coordinates_as`] (any [`FixedFormat`]) for
//! callers that want to hash a single domain in one call rather than construct
//! and hold a [`DomainHasher`].
//!
//! Prefer building a hasher directly when hashing more than once: the
//! constructor precomputes a bank of `√p` constants (one square root per
//! output dimension), so these functions pay that cost on every call.

use g_math::fixed_point::imperative::FixedVector;
use g_math::fixed_point::Q64_64;

use crate::core::config::CoordinateConfig;
use crate::core::format::FixedFormat;
use crate::mode::domain::DomainHasher;
use crate::{DomainHash, ToponError};

/// Generate a deterministic `Q64.64` coordinate vector from a domain name.
///
/// Equivalent to `DomainHasher::<Q64_64>::new(config)?.hash_domain(domain)`.
///
/// # Errors
///
/// [`ToponError::InvalidConfig`] if `config` is out of range,
/// [`ToponError::InvalidDomain`] if `domain` normalizes to the empty string.
pub fn domain_to_coordinates(
    domain: &str,
    config: &CoordinateConfig,
) -> Result<FixedVector<Q64_64>, ToponError> {
    domain_to_coordinates_as::<Q64_64>(domain, config)
}

/// Generate a deterministic coordinate vector from a domain name in format `T`.
///
/// Equivalent to `DomainHasher::<T>::new(config)?.hash_domain(domain)`.
///
/// # Errors
///
/// [`ToponError::InvalidConfig`] if `config` is out of range for `T`,
/// [`ToponError::InvalidDomain`] if `domain` normalizes to the empty string.
pub fn domain_to_coordinates_as<T: FixedFormat>(
    domain: &str,
    config: &CoordinateConfig,
) -> Result<FixedVector<T>, ToponError> {
    let hasher = DomainHasher::<T>::new(config.clone())?;
    hasher.hash_domain(domain)
}
