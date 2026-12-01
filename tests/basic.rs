//! Core invariants: determinism, manifold constraints, avalanche, streaming
//! equivalence, error handling, and edge-case inputs across all six formats
//! and all three hashing modes — tested in a single `cargo test` run.

use topon::{
    geodesic_distance, CoordinateConfig, DomainHasher, Fixed, FixedFormat, GeometricHash,
    HierarchicalHasher, LabelOrder, ManifoldType, SpeedHasher, ToponError, WalkLimits, Q128_128,
    Q16_16, Q256_256, Q32_32, Q64_64,
};

mod common;
use common::to_f64;

type Q22_10 = Fixed<i32, 10>;

const DIM: usize = 8;

fn sphere_config() -> CoordinateConfig {
    CoordinateConfig { dimension: DIM, manifold_type: ManifoldType::Sphere }
}

fn hyperbolic_config() -> CoordinateConfig {
    CoordinateConfig { dimension: DIM, manifold_type: ManifoldType::Hyperbolic }
}

fn all_hashers<T: FixedFormat>() -> Vec<Box<dyn GeometricHash<T>>> {
    vec![
        Box::new(DomainHasher::<T>::new(sphere_config()).unwrap()),
        Box::new(SpeedHasher::<T>::new(sphere_config()).unwrap()),
        Box::new(HierarchicalHasher::<T>::new(hyperbolic_config()).unwrap()),
    ]
}

fn check_format_invariants<T: FixedFormat>() {
    let fmt = T::format_name();

    // 1. Determinism across calls
    for hasher in all_hashers::<T>() {
        let a = hasher.hash(b"example.com").unwrap();
        let b = hasher.hash(b"example.com").unwrap();
        assert_eq!(T::vector_slice(&a), T::vector_slice(&b), "{fmt} {}", hasher.name());
    }

    // 2. Sphere outputs have unit norm
    for hasher in [
        Box::new(DomainHasher::<T>::new(sphere_config()).unwrap()) as Box<dyn GeometricHash<T>>,
        Box::new(SpeedHasher::<T>::new(sphere_config()).unwrap()) as Box<dyn GeometricHash<T>>,
    ] {
        let h = hasher.hash(b"example.com").unwrap();
        let norm: f64 = T::vector_slice(&h)
            .iter()
            .map(|&x| to_f64(x) * to_f64(x))
            .sum::<f64>()
            .sqrt();
        assert!((norm - 1.0).abs() < 5e-3, "{fmt} {}: norm = {}", hasher.name(), norm);
    }

    // 3. Hyperboloid outputs satisfy constraint x0^2 - sum(xi^2) = 1
    let hier = HierarchicalHasher::<T>::new(hyperbolic_config()).unwrap();
    let h = hier.hash(b"deep.sub.example.com").unwrap();
    let s = T::vector_slice(&h);
    let spatial_sq: f64 = s[1..]
        .iter()
        .map(|&x| to_f64(x) * to_f64(x))
        .sum();
    let constraint = to_f64(s[0]) * to_f64(s[0]) - spatial_sq;
    assert!((constraint - 1.0).abs() < 5e-3, "{fmt} constraint = {constraint}");

    // 4. Speed hasher avalanche floor (regression for old contracting tent map)
    let speed = SpeedHasher::<T>::new(sphere_config()).unwrap();
    let base = vec![b'a'; 200];
    for pos in [0usize, 100, 199] {
        let mut mutated = base.clone();
        mutated[pos] ^= 0x01;
        let h1 = speed.hash(&base).unwrap();
        let h2 = speed.hash(&mutated).unwrap();
        let d = to_f64(geodesic_distance(&h1, &h2, ManifoldType::Sphere).unwrap());
        assert!(d > 0.3, "{fmt} speed flip at byte {pos} moved output only {d}");
    }

    // 5. Domain hasher avalanche floor
    let dom = DomainHasher::<T>::new(sphere_config()).unwrap();
    let h1 = dom.hash(b"example.com").unwrap();
    let h2 = dom.hash(b"fxample.com").unwrap();
    let d = to_f64(geodesic_distance(&h1, &h2, ManifoldType::Sphere).unwrap());
    assert!(d > 0.3, "{fmt} domain flip moved output only {d}");

    // 6. Empty input does not panic
    for hasher in all_hashers::<T>() {
        let point = hasher.hash(b"").unwrap();
        assert_eq!(T::vector_slice(&point).len(), hasher.output_dimension(), "{fmt}");
    }

    // 7. Distinct inputs are distant
    for hasher in all_hashers::<T>() {
        let inputs: [&[u8]; 4] = [b"a.com", b"b.com", b"example.com", b"example.org"];
        let hashes: Vec<_> = inputs.iter().map(|i| hasher.hash(i).unwrap()).collect();
        for i in 0..hashes.len() {
            for j in (i + 1)..hashes.len() {
                let d = to_f64(geodesic_distance(&hashes[i], &hashes[j], hasher.manifold_type()).unwrap());
                assert!(d > 1e-6, "{fmt} {}: {:?} and {:?} nearly collide ({d})", hasher.name(), inputs[i], inputs[j]);
            }
        }
    }

    // 8. Streaming SpeedHasher matches one-shot bit-identically across chunking patterns
    let payload: Vec<u8> = (0..500u32).map(|i| (i.wrapping_mul(31) % 256) as u8).collect();
    let oneshot = speed.hash(&payload).unwrap();

    for chunk_size in [1usize, 3, 7, 16, 64, 500] {
        let mut stream = speed.streaming();
        for chunk in payload.chunks(chunk_size) {
            stream.update(chunk);
        }
        let streamed = stream.finalize().unwrap();
        assert_eq!(
            T::vector_slice(&oneshot),
            T::vector_slice(&streamed),
            "{fmt} streaming chunk_size={chunk_size} diverged from oneshot"
        );
    }

    // Streaming snapshot mid-way does not corrupt subsequent updates.
    let mut stream = speed.streaming();
    stream.update(&payload[..123]);
    let prefix_snap = stream.finalize().unwrap();
    assert_eq!(
        T::vector_slice(&prefix_snap),
        T::vector_slice(&speed.hash(&payload[..123]).unwrap()),
        "{fmt} prefix snapshot diverged"
    );
    stream.update(&payload[123..]);
    let full_after_snap = stream.finalize().unwrap();
    assert_eq!(
        T::vector_slice(&full_after_snap),
        T::vector_slice(&oneshot),
        "{fmt} finalize after snapshot diverged"
    );
}

#[test]
fn core_invariants_across_all_formats() {
    check_format_invariants::<Q22_10>();
    check_format_invariants::<Q16_16>();
    check_format_invariants::<Q32_32>();
    check_format_invariants::<Q64_64>();
    check_format_invariants::<Q128_128>();
    check_format_invariants::<Q256_256>();
}

/// Inputs that overflow the storage word must wrap, not panic. Past 32,767
/// bytes the position no longer fits Q16.16, and the accumulators overflow
/// it on far shorter input; g_math 0.6.4+ operators panic on overflow, so
/// this pins the explicit wrap in `core::wrapping` across formats.
#[test]
fn overflowing_input_does_not_panic() {
    // No '.' (the hierarchical separator): one 33 kB label, not a deep path.
    let long: Vec<u8> = (0..33_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .map(|b| if b == b'.' { b'a' } else { b })
        .collect();

    for hasher in all_hashers::<Q16_16>() {
        let point = hasher.hash(&long).unwrap();
        assert_eq!(point.len(), hasher.output_dimension());
    }
    for hasher in all_hashers::<Q32_32>() {
        let point = hasher.hash(&long).unwrap();
        assert_eq!(point.len(), hasher.output_dimension());
    }
    for hasher in all_hashers::<Q64_64>() {
        let point = hasher.hash(&long).unwrap();
        assert_eq!(point.len(), hasher.output_dimension());
    }
}

#[test]
fn multiple_formats_coexist_in_one_process() {
    let cfg = CoordinateConfig::new(16, ManifoldType::Sphere).unwrap();
    let h_narrow = SpeedHasher::<Q22_10>::new(cfg.clone()).unwrap();
    let h_default = SpeedHasher::<Q64_64>::new(cfg).unwrap();

    let p_narrow = h_narrow.hash(b"coexistence").unwrap();
    let p_default = h_default.hash(b"coexistence").unwrap();
    assert_eq!(p_narrow.len(), 17);
    assert_eq!(p_default.len(), 17);
}

#[test]
fn validation_rejects_invalid_walk_and_distance_inputs() {
    // Negative radius_budget rejected at construction.
    let neg_limits = WalkLimits::<Q64_64> {
        max_depth: 8,
        radius_budget: Q64_64::from_int(-1),
    };
    assert_eq!(
        HierarchicalHasher::<Q64_64>::with_options(
            hyperbolic_config(),
            b'/',
            LabelOrder::RootFirst,
            neg_limits
        )
        .unwrap_err(),
        ToponError::InvalidConfig
    );

    // Mismatched GeodesicWalk dimension rejected cleanly instead of panicking.
    let h8 = HierarchicalHasher::<Q64_64>::taxonomy(
        CoordinateConfig::new(8, ManifoldType::Hyperbolic).unwrap(),
    )
    .unwrap();
    let h16 = HierarchicalHasher::<Q64_64>::taxonomy(
        CoordinateConfig::new(16, ManifoldType::Hyperbolic).unwrap(),
    )
    .unwrap();
    let w8 = h8.walk_step(&h8.walk_origin(), b"science").unwrap();
    assert_eq!(h16.walk_step(&w8, b"physics"), Err(ToponError::InvalidConfig));
    assert_eq!(h16.finish(&w8), Err(ToponError::InvalidConfig));

    // Empty label rejected by walk_step.
    assert_eq!(h8.walk_step(&w8, b""), Err(ToponError::InvalidDomain));

    // Mismatched vector lengths rejected by geodesic_distance.
    let p8 = h8.finish(&w8).unwrap();
    let p16 = h16.hash(b"science").unwrap();
    assert_eq!(
        geodesic_distance(&p8, &p16, ManifoldType::Hyperbolic),
        Err(ToponError::InvalidConfig)
    );
    let empty = topon::FixedVector::<Q64_64>::new(0);
    assert_eq!(
        geodesic_distance(&empty, &empty, ManifoldType::Euclidean),
        Err(ToponError::InvalidConfig)
    );
    let one = topon::FixedVector::<Q64_64>::new(1);
    assert_eq!(
        geodesic_distance(&one, &one, ManifoldType::Sphere),
        Err(ToponError::InvalidConfig)
    );
}

#[test]
fn narrow_integer_split_rejects_unrepresentable_config_without_panicking() {
    // Fixed<i32, 24> (Q8.24) has integer range [-128, 128); SpeedHasher needs
    // prime 96 (= 509) and 257, so construction must return InvalidConfig, not panic.
    let cfg = CoordinateConfig::new(8, ManifoldType::Sphere).unwrap();
    assert_eq!(
        SpeedHasher::<Fixed<i32, 24>>::new(cfg).unwrap_err(),
        ToponError::InvalidConfig
    );
    // DomainHasher at dim 3 needs only primes 2, 3, 5, 7 (all < 128) and succeeds!
    let small_cfg = CoordinateConfig::new(3, ManifoldType::Sphere).unwrap();
    let h = DomainHasher::<Fixed<i32, 24>>::new(small_cfg).unwrap();
    assert_eq!(h.hash(b"example.com").unwrap().len(), 4);
}

#[cfg(feature = "eval")]
#[test]
fn eval_handles_empty_corpus_and_exact_frac_bits() {
    let h = SpeedHasher::<Q64_64>::new(sphere_config()).unwrap();
    assert_eq!(
        topon::eval::evaluate_hasher(&h, &[]).unwrap_err(),
        ToponError::InvalidDomain
    );

    // Collision analysis reads T::FRAC_BITS directly (10 for Q22.10, not hardcoded 16).
    let ca = topon::eval::collision_analysis::<Q22_10>(16, ManifoldType::Sphere, 253);
    assert_eq!(ca.frac_bits, 10);
    assert_eq!(ca.log2_positions, 160.0);
    assert_eq!(ca.log2_speed_sponge_positions, 80.0);
}
