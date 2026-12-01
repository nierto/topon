//! Core mathematical foundations for geometric hashing.
//!
//! This module provides the shared primitives used by all mixing strategies
//! and modes: fixed-point format abstraction, irrational constant generation,
//! the Weyl equidistribution engine, manifold projection, domain normalization,
//! wrapping modular arithmetic, and configuration types.

pub mod config;
pub mod constants;
pub mod equidistribution;
pub mod format;
pub mod manifold;
pub mod normalize;
pub mod wrapping;
