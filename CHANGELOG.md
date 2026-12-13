# Changelog

All notable changes to topon are documented here.

Versioning tracks hash output as well as API (see "Contract" in
the README): any release that changes hash output for any input bumps the
minor version; patch releases are bit-identical.

## 0.5.0 — 2026-12-13

### Breaking / Changed

- **`g_math` 0.7.7 → 0.8.0.** Public signatures re-export and accept `g_math 0.8`'s fixed-point formats (`Fixed<S, F>`, `Q64_64`, etc.); callers sharing `g_math` types must upgrade to `g_math 0.8` together.
- **Genuine prime table & `MAX_DIMENSION` `1144 → 1228`.** Picks up `g_math 0.8.0`'s fixed `PRIME_TABLE` (all 1,229 primes below 10,000, restoring the 152 primes congruent to `1 mod 30` and removing the 68 composites that were present in `0.7.x`). `MAX_PRIME_INDEX` and `MAX_DIMENSION` increase from `1144` to `1228`.
- **Golden vectors regenerated (`tests/golden.rs`).** Cases touching only primes `0..9` (`domain/s8`, `domain/e8`, `domain/h8`, `domain_hash/s8`) remain bit-identical to `0.4.0` across all six formats; cases indexing `nth_prime(10+)` (`s16`, `s128`, `h16`, `speed`) now use true prime square roots and `g_math 0.8.0`'s correctly rounded `FixedVector::normalize`.

## 0.4.0 — 2026-12-01

### Breaking / Changed

- **Precision formats are now Rust types, not compile-time env vars.**
  Removed `build.rs` and `GMATH_PROFILE` / `GMATH_FRAC_BITS`. Every hasher,
  trait, and helper (`GeometricHash<T>`, `DomainHash<T>`, `DomainHasher<T>`,
  `SpeedHasher<T>`, `HierarchicalHasher<T>`, `GeodesicWalk<T>`,
  `WalkLimits<T>`, `geodesic_distance<T>`, `eval::evaluate_hasher<T>`) is
  generic over any supported `g_math` format via the sealed `FixedFormat`
  trait, defaulting to `Q64_64` (`pub type FixedPoint = Q64_64`). Multiple
  precision formats (e.g., `Fixed<i32, 10>` for vocabulary embeddings and
  `Q64_64` for domains) now coexist in one binary with zero incremental-cache
  hazards.
- **Hash output moved (bounded trigonometric fold) — fixes 48× Domain S^128
  cliff.** `wave_fold()` now reduces the integer part modulo 512 (signed
  `[-256, 256)`, ~81.5 full periods of `2π`) while preserving every
  fractional bit before calling `try_sin()`. This keeps every `sin()` call
  inside `g_math`'s fast compute-tier engine across every format and
  dimension:
  - `DomainHasher` at `S^128` (Q64.64): **15.5 ms → 321.4 µs (48.3× faster,
    3,132 hashes/sec)**, and at `S^16` (Q32.32): **1.09 ms → 11.8 µs (~92×
    faster)**.
  - `SpeedHasher` vectors at `S^8` and `S^16` stay bit-identical to 0.3.1.
  - Golden vectors are now pinned for **all six formats** (`Q22.10`,
    `Q16.16`, `Q32.32`, `Q64.64`, `Q128.128`, `Q256.256`) in a single
    `cargo test` run (`tests/golden.rs`).
- **g_math 0.7.3 → 0.7.7** (output bit-identical across 0.7.6 → 0.7.7 on all six formats).
- **Tightened public surface.** `core` and `mixing` are now `pub(crate)` so
  only the documented public build surface (`GeometricHash`, `DomainHash`,
  the three hashers + `SpeedStream`, `FixedFormat` + format re-exports,
  `CoordinateConfig`, `ManifoldType`, `geodesic_distance`, `GeodesicWalk`,
  `LabelOrder`, `WalkLimits`, `ToponError`, `compat`, and `eval`) is exposed.
- **`#![no_std]` + `alloc` core (`eval` feature).** `eval` is now gated behind
  the default `eval` Cargo feature. With `--no-default-features`, core `topon`
  compiles `#![no_std]` + `alloc` with zero `std` imports and zero `f32`/`f64`
  tokens anywhere inside `topon` (bare-metal target compilation still awaits
  upstream `g_math` `no_std` support).

### Added

- **Streaming API for `SpeedHasher`**: `SpeedHasher::streaming()` returns a
  cloneable `SpeedStream` with `update(&mut self, &[u8])` and non-mutating
  `finalize(&self)` (allowing mid-stream prefix snapshots), bit-identical to
  one-shot `hash()`.
- **`compat::domain_to_coordinates_as::<T>()`** alongside
  `compat::domain_to_coordinates()` (Q64.64).
- **`Clone`/`Debug` derives** on `DomainHasher`, `SpeedHasher`,
  `HierarchicalHasher`, `SpeedStream`, `EvalResult`, `CollisionAnalysis`;
  `Debug`/`PartialEq`/`Eq` on `GeodesicWalk` and `WalkLimits`; `Hash` on
  `LabelOrder`.

### Performance

- **Zero-allocation modular wrapping (`core::wrapping`)**: replaced per-op
  heap `Vec<u8>` allocation in `truncate()` with native wrapping integer ops
  on `i32`/`i64`/`i128` and fixed stack buffers on `I256`/`I512`.
- **Two-instruction `frac(x)`**: computed directly via bit shifts on the raw
  two's-complement storage word (panic-free across all values, including
  values outside `i32`).
- **Stack-chunked `IrrationalMixer`**: processes input in 64-byte stack chunks
  instead of allocating an `O(input.len())` intermediate `Vec`.
- **Faster `HierarchicalHasher` hot path**: precomputes harmonic step sizes
  `1 / (d + 1)` at construction (eliminating one fixed-point division per
  `walk_step`) and removes redundant `Vec` copies in `finish()` and
  `project_to_manifold()`.
- Measured on x86-64 (Q64.64, `--release`, `g_math 0.7.6` vs 0.3.1 baseline
  on the same machine): Domain S^16 **1.8× faster** (42.6 µs), Domain S^128
  **48.3× faster** (321.4 µs), Speed S^16 **2.0× faster** (9.7 µs, 102k/s),
  Speed bulk **3.5× faster** (19.2 MB/s), Hierarchical H^16 **1.7–1.8×
  faster** (41.6 µs full / 15.1 µs leaf step).

### Fixed

- **Eliminated remaining safe-API panics**:
  - `WalkLimits` rejects negative `radius_budget` (`ToponError::InvalidConfig`).
  - `HierarchicalHasher::walk_step` / `finish` reject mismatched-dimension
    `GeodesicWalk`s (`InvalidConfig`) and empty labels (`InvalidDomain`), and
    use checked arithmetic throughout `build_tangent` and `hyperboloid_lift`
    (`MathOverflow`).
  - `geodesic_distance` validates matching vector lengths and minimum ambient
    dimension (`InvalidConfig`).
  - `sqrt_nth_prime` and `ChaoticMixer::new` return `InvalidConfig` instead of
    panicking on narrow integer splits like `Fixed<i32, 24>`.
  - `eval::evaluate_hasher` rejects empty domain slices (`InvalidDomain`) and
    uses checked arithmetic throughout.
- **`eval` accuracy fixes**:
  - `eval::collision_analysis` now reads `T::FRAC_BITS` directly (fixing
    custom splits like `Fixed<i32, 10>` previously misreported as 16 bits) and
    reports `SpeedHasher`'s 8-lane internal sponge capacity
    (`log2_speed_sponge_positions`).
  - `eval::max_abs_correlation` now strides deterministically across all
    dimension pairs rather than only checking dimensions 0 and 1 on wide
    configs.

## 0.3.1 — 2026-11-22

### Changed

- **g_math 0.7.0 → 0.7.3** (minimum raised to 0.7.3). Hash output is
  bit-identical: 493 raw coordinate vectors (all three modes, up to
  S^1144 and a 40 kB input) compared byte for byte against 0.7.0 at all five
  profiles. Faster on every profile; at embedded, speed mode 1.3–3.5×,
  hierarchical 4.1×, domain 1.2–1.9× (`examples/bench`, same machine).
  0.7.1 and 0.7.2 change nothing topon calls (decompositions; wide-integer
  signed products, which `core::wrapping` reaches only through magnitudes).

### Known

- **Domain mode at S^128 is ~40× slower than on g_math 0.6** (13.2 ms per
  hash at embedded on 0.7.3; 24.6 ms on 0.7.0, which 0.3.0 shipped; 0.33 ms
  on 0.6.1). g_math 0.7's correctly rounded `sin()` costs ~31 µs at Q64.64 for
  arguments of magnitude 2^25 and above, which the S^128 accumulator reaches.
  At `compact` (Q32.32) the slow path starts near 2^16, so domain mode is
  slow from S^16 up (1.09 ms per hash; S^8 186 µs). Speed and hierarchical
  modes are unaffected. The README performance figures are re-measured. A
  faster `sin` in g_math fixes this without changing any hash.

## 0.3.0 — 2026-10-17

### Changed

- **Hash output moved: g_math 0.6.1 → 0.7.0.** 0.7 rounds its
  transcendentals and closed-form hyperboloid maps correctly, so:
  - Hierarchical mode: every vector differs in the last places. Over 303
    paths at H^16 / Q64.64, 64% of components moved, by at most 6 units
    (3.3e-19).
  - Domain and speed mode: output moves only where a `sin()` fold lands on
    an argument 0.6 misrounded by one unit (of 200,000 random full-range
    arguments: 333 at Q32.32, 105 at Q64.64; at Q16.16, 10 of 2,000,000
    near the top of the range). The accumulators amplify
    that unit, so an affected vector differs entirely. Measured over 224
    vectors per mode: at Q64.64, 1 domain and 1 speed vector changed; more
    at the narrow profiles, where long input and high dimension mean more
    folds.

  3 of 15 golden fingerprints changed on the embedded profile (the
  hierarchical cases); the table in `tests/golden.rs` was regenerated with
  the tool and pinned. Per the hash stability policy this is a minor bump.
- **The accumulators wrap explicitly.** The mixers rely on overflow wrapping
  modulo the storage word as their reduction step. Since g_math 0.6.4 `+`,
  `*` and `from_int` panic on overflow instead, and 0.7 has no wrapping
  twin, so the bump alone panicked from safe code at realtime and compact
  (e.g. any input over 32,767 bytes at Q16.16). `core::wrapping` restores
  the 0.6.1 semantics: 600,000 random full-range operations per profile
  (realtime, compact, embedded) match 0.6.1 exactly. A new test,
  `overflowing_input_does_not_panic`, pins it at every profile.
- **`FixedVector` names its element.** g_math 0.7 makes the format a type and
  drops `FixedPoint` and the `GMATH_PROFILE` environment. Topon keeps the
  compile-time profile: `build.rs` maps `GMATH_PROFILE` (and `GMATH_FRAC_BITS`
  on realtime) to the new public alias `topon::FixedPoint`, and the API
  returns `FixedVector<FixedPoint>` where it returned `FixedVector`.
  Downstream code that named `g_math::...::FixedPoint` names
  `topon::FixedPoint` instead.

## 0.2.0 — 2026-08-31

### Changed

- **Hash output moved: g_math 0.4.33 → 0.6 (0.6.1).** The crossing includes
  g_math 0.5.0's rounding change (binary multiply now rounds to nearest instead
  of flooring; divide rounds to nearest instead of truncating), so fingerprints
  that pass through inexact products or quotients differ in the last place
  from 0.1.x. 3 of 15 golden fingerprints changed on the embedded
  profile; the table in `tests/golden.rs` was regenerated with the tool and
  pinned. Per the hash stability policy this is a minor bump. Also picks up
  the 0.5.0 `acos` fix on the realtime profile. 0.6.x itself is additive
  (certified intervals, exact predicates, fused quadratic form) and changes no
  result.

## 0.1.0 — 2026-08-07

Initial release. Licensed Apache-2.0.

Hardening applied before first publish:

- **Hasher constructors are fallible.** `DomainHasher::new`, `SpeedHasher::new`,
  `HierarchicalHasher::{new, with_separator, taxonomy, with_options}`,
  `speed_hasher`, `hierarchical_hasher` and `compat::domain_to_coordinates`
  return `Result<_, ToponError>`. Previously a `dimension` above the prime
  table's 1,145 entries panicked from safe code; it now returns
  `ToponError::InvalidConfig`. `domain_hasher()` stays infallible — the default
  config is valid by construction, pinned by a test.
- Added `CoordinateConfig::{new, validate}` and `MAX_DIMENSION` (1144).
  `dimension = 0` is rejected instead of yielding an empty vector.
- `ToponError` is `#[non_exhaustive]` and derives `Clone`/`PartialEq`/`Eq`;
  `ManifoldType` derives `Eq`/`Hash`; `CoordinateConfig` derives
  `PartialEq`/`Eq`.
- Removed the unused `mixing::lattice` module. It was unreachable (its only
  trait impl was crate-private), untested, and divided by zero for a
  zero-length constant bank.
- Removed `core::equidistribution::create_accumulator_bank` (unused).
- Added golden-vector tests (`tests/golden.rs`) pinning hash output for all
  three modes, the compat shim, and the normalization path, so an accidental
  output change fails CI instead of silently breaking stored coordinates.
- The 150k-path collision scan now keys on a profile-agnostic fingerprint;
  the whole suite builds and passes at all five profiles (previously
  `balanced` and `scientific` failed to compile the tests).
- `eval::evaluate_hasher` returns `Result` instead of panicking on a hasher
  error. This was reachable: `examples/compare.rs` scores a 9-label domain,
  which exceeds the hierarchical default depth cap, and aborted with
  `hash failed`. The example now raises the cap explicitly for the comparison.
- Added `examples/bench.rs`, the source of the README's performance figures.
- CI covers all five precision profiles (was two), and runs both examples.
- Hoisted redundant work out of two hot loops, both **bit-exact** (pinned by
  `tests/golden.rs`): `IrrationalMixer` no longer recomputes `byte_fp * pos_fp`
  once per output dimension (129× redundant at the S^128 default), and
  `ChaoticMixer` precomputes its `1/257` byte-normalization factor at
  construction instead of on every `mix()` call.
- **Manifold projection rewritten against g_math 0.4.33.** Sphere projection
  computes `1/‖v‖` once via `FixedPoint::try_inv_sqrt` and multiplies, instead
  of `normalized()`'s one division per component; the hyperboloid lift uses
  `fused::sqrt_sum_sq` so the squares, the accumulation and the square root
  stay at compute tier with a single rounding. Projection had measured at
  25–75% of total hash time and was the dominant cost in every sphere mode.

  | Config | before | after | |
  |---|---:|---:|---:|
  | domain S^16 | 70.7 µs | 64.5 µs | 1.1× |
  | domain S^128 | 438.6 µs | 330.8 µs | 1.3× |
  | speed S^16 | 39.3 µs | 31.9 µs | 1.2× |
  | speed S^128 | 159.0 µs | 83.4 µs | **1.9×** |

  This **changes hash output on the sphere** (`v * (1/‖v‖)` rounds differently
  from `v / ‖v‖`). Hyperbolic and Euclidean output is bit-identical — the
  fused lift happened to produce the same rounded values. Landed before first
  publish precisely so the faster output is the one frozen by the stability
  policy; after 0.1.0 this would have required a 0.2.0 and a migration for
  anyone with stored coordinates.
- Minimum g_math is now 0.4.33 (for `inv_sqrt` / `fused::inv_sqrt_sum_sq`).

- Three hashing modes behind the `GeometricHash` trait:
  - `DomainHasher` — domain names via irrational mixing (per-dimension √p
    constants, `sin()` wave folding), default S^128.
  - `SpeedHasher` — arbitrary bytes via an expanding multiply-mod-1 sponge;
    zero transcendentals in the absorb loop.
  - `HierarchicalHasher` — tree-structured input (domains, taxonomy paths)
    mapped into hyperbolic space via geodesic walks, with `WalkLimits`
    (depth cap 8, radius budget 12) and loud `DepthExceeded` failure.
- Incremental walk API (`walk_origin` / `walk_step` / `finish`) with cloneable
  `GeodesicWalk` for one-step-per-node taxonomy positioning.
- Evaluation harness (`eval`) — collision, distribution, correlation,
  effective dimensionality, avalanche; all distances geodesic.
- `compat::domain_to_coordinates` — free-function form of domain hashing, for
  callers that want a one-shot call rather than a reusable hasher.
- Compile-time precision profiles via `GMATH_PROFILE` (Q16.16 – Q256.256).
