# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

Topon is a deterministic geometric hashing library (part of the Geodineum ecosystem): it maps byte input to points on Riemannian manifolds (sphere, Euclidean, hyperbolic) so hashed values have meaningful geometry — geodesic distances, containment, hierarchy. All arithmetic is fixed-point via the `g_math` crate; there is zero floating-point in any hash path, which is what makes output bit-identical across platforms.

## Commands

Precision formats are Rust types (`Q64_64` by default, or `Fixed<i32, 10>`, `Q16_16`, `Q32_32`, `Q128_128`, `Q256_256`), not compile-time environment variables — multiple formats coexist in one build and every format is tested in a single `cargo test` run.

```bash
cargo build                                   # default features (includes `eval`)
cargo build --no-default-features             # `#![no_std]` + `alloc` core (zero `std` or `f64` inside topon)
cargo test --release                          # all tests across all 6 formats + 150k collision scan
cargo test --test hierarchical                # one test file
cargo test ancestry_monotonicity              # single test by name
cargo run --release --example compare         # evaluation harness (all 3 modes, metrics)
cargo run --release --example bench           # throughput figures quoted in the README
cargo run --release --example vocab_bench     # 150k-path Q22.10 taxonomy walk benchmark
```

There is no lint/format config beyond default `cargo clippy` / `cargo fmt`.

## Critical dependency rule

`g_math` must stay a **registry dependency**, never `path = "../gMath"`. A path dep is a distinct crate from the registry one even at the same version, so a downstream consumer that also pulls g_math through another registry crate ends up with two `FixedVector` types that do not unify. For cross-repo work against an unpublished gMath, put a `[patch.crates-io]` in the *consuming binary's* manifest instead. The full rationale is in the comment in `Cargo.toml` — keep it there.

## Architecture

Three layers, composed bottom-up (`src/`):

- **`core/`** (`pub(crate)`) — shared mathematical primitives. `format.rs` defines the sealed `FixedFormat` trait implemented for every valid `g_math::fixed_point::Fixed<S, F>` type (`i32` splits `2..=30`, `Q32_32`, `Q64_64`, `Q128_128`, `Q256_256`). `equidistribution.rs` is the heart: `WeylAccumulator<T>` implements Weyl equidistribution (`{n·√p mod 1}` for per-dimension distinct primes) with `wave_fold()` (`sin()` after reducing the integer part to `[-256, 256)`, keeping all `F` fractional bits and staying inside `g_math`'s fast trig engine). Accumulator `+`/`*` deliberately *wrap* via zero-allocation `core/wrapping.rs` (native wrapping integer ops on `i32`/`i64`/`i128` and fixed stack buffers on `I256`/`I512`; g_math ≥0.6.4 operators panic on overflow, so never use plain `+`/`*`/`from_int` on unbounded accumulator state). `manifold.rs` handles fallible projection and geodesic distance; `constants.rs` generates the √p bank; `normalize.rs` normalizes domain strings.
- **`mixing/`** (`pub(crate)`) — byte-mixing strategies implementing the crate-private `MixingStrategy<T>` trait (bytes → raw components in ~(-1,1), pre-projection): `irrational` (domain mode, stack-chunked), `chaotic` (speed mode's expanding `x ← frac(x·√P + injection)` sponge, with incremental `ChaoticStream`), and `geodesic` (special case — produces hyperboloid points directly instead of raw components, with precomputed harmonic step sizes).
- **`mode/`** (`pub`) — the user-facing hashers, generic over `T: FixedFormat = Q64_64`, implementing `GeometricHash<T>` (`lib.rs`): `DomainHasher<T>` (irrational mixing, default S^128), `SpeedHasher<T>` (throughput, arbitrary bytes, plus `SpeedHasher::streaming()` → `SpeedStream`), `HierarchicalHasher<T>` (tree-structured input → hyperbolic space).

`eval.rs` (gated behind default feature `eval`) is the metrics harness (collision, distribution, correlation, marginal participation ratio, avalanche — all distances geodesic, never chordal). `compat.rs` provides free-function `domain_to_coordinates()` / `domain_to_coordinates_as::<T>()` convenience wrappers.

Every `GeometricHash<T>` gets `hash_domain()` for free via the blanket `DomainHash<T>` impl.

## Invariants that CI enforces

- **No panics from safe API.** Every hasher constructor validates its `CoordinateConfig` (`1..=MAX_DIMENSION`, where `MAX_DIMENSION = 1144` is the prime-table bound), format integer range, and `WalkLimits` (`radius_budget >= 0`), returning `ToponError::InvalidConfig`. `geodesic_distance`, `walk_step`, and `finish` validate vector lengths and labels rather than panicking. `domain_hasher()` is the one infallible constructor; its `expect` is pinned by `default_config_is_valid`.
- **Hash output is a public contract.** `tests/golden.rs` pins fingerprints for all three modes across all six formats (`Q22.10`, `Q16.16`, `Q32.32`, `Q64.64`, `Q128.128`, `Q256.256`). If output changes, that test fails — do not re-pin it without a deliberate minor-version bump and a CHANGELOG entry (see the README's hash stability policy).
- **`#![no_std]` + `alloc` core.** Core `topon` compiles with `--no-default-features` using zero `std` imports and zero `f32`/`f64` tokens (`eval` is the sole `std`/`f64` module).

## Hierarchical mode invariants

The geodesic walk (`mixing/geodesic.rs`) is the most subtle part; its constraints exist because `cosh(r)` grows exponentially while fixed-point range grows linearly in bits:

- **`WalkLimits<T>`** bounds every walk: radius budget (default 12, must be >= 0) keeps the hyperboloid time component `cosh(r)` in range at every format (Q22.10 overflows at r ≈ 15.2); depth cap (default 8) makes over-deep paths fail loudly with `ToponError::DepthExceeded` — never silently truncate, deep paths are an upstream taxonomy bug.
- **`LabelOrder`** matters: `RootLast` for domain names (`sub.example.com`, root `com`), `RootFirst` for taxonomy paths (`science/physics/quantum`) via `HierarchicalHasher::taxonomy()`.
- The **incremental walk API** (`walk_origin` / `walk_step` / `finish`, with `GeodesicWalk<T>` cloneable at interior nodes) exists so a whole taxonomy costs one step per tree *node* instead of one full walk per *leaf* — this is how a downstream vocabulary loader positions 150k tokens. Don't break prefix-sharing semantics: `tests/hierarchical.rs::incremental_walk_matches_full_hash` pins incremental output to full-hash output.

Geometric properties (ancestry monotonicity, sibling separation, hyperboloid constraint) are all pinned by `tests/hierarchical.rs` — treat those tests as the spec.
