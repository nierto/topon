//! Hierarchical-mode hardening suite.
//!
//! Covers: determinism, ancestry monotonicity, sibling separation, walk
//! limits (depth cap + radius budget), incremental-walk equivalence, and a
//! 150k-path collision scan — verified at both Q22.10 (`Fixed<i32, 10>`) and
//! Q64.64 (`Q64_64`).

use topon::{
    geodesic_distance, CoordinateConfig, Fixed, FixedFormat, FixedVector, GeometricHash,
    HierarchicalHasher, LabelOrder, ManifoldType, ToponError, WalkLimits, Q64_64,
};

mod common;

type Q22_10 = Fixed<i32, 10>;

const DIM: usize = 16;

fn config(dim: usize) -> CoordinateConfig {
    CoordinateConfig { dimension: dim, manifold_type: ManifoldType::Hyperbolic }
}

fn taxonomy_hasher<T: FixedFormat>() -> HierarchicalHasher<T> {
    HierarchicalHasher::<T>::taxonomy(config(DIM)).unwrap()
}

fn dist<T: FixedFormat>(a: &FixedVector<T>, b: &FixedVector<T>) -> f64 {
    common::to_f64(geodesic_distance(a, b, ManifoldType::Hyperbolic).unwrap())
}

// ============================================================================
// Determinism & incremental equivalence
// ============================================================================

fn check_determinism<T: FixedFormat>() {
    let h1 = taxonomy_hasher::<T>();
    let h2 = taxonomy_hasher::<T>();
    for path in ["science", "science/physics", "science/physics/quantum", "art/music/jazz"] {
        let a = h1.hash(path.as_bytes()).unwrap();
        let b = h2.hash(path.as_bytes()).unwrap();
        assert_eq!(T::vector_slice(&a), T::vector_slice(&b), "{} {path}", T::format_name());
    }
}

#[test]
fn taxonomy_hash_is_deterministic() {
    check_determinism::<Q22_10>();
    check_determinism::<Q64_64>();
}

fn check_incremental<T: FixedFormat>() {
    let h = taxonomy_hasher::<T>();
    let full = h.hash(b"science/physics/quantum").unwrap();

    let walk = h.walk_origin();
    let walk = h.walk_step(&walk, b"science").unwrap();
    let walk = h.walk_step(&walk, b"physics").unwrap();
    let walk = h.walk_step(&walk, b"quantum").unwrap();
    let inc = h.finish(&walk).unwrap();

    assert_eq!(T::vector_slice(&full), T::vector_slice(&inc), "{}", T::format_name());
}

#[test]
fn incremental_walk_matches_full_hash() {
    check_incremental::<Q22_10>();
    check_incremental::<Q64_64>();
}

#[test]
fn root_first_order_is_used_for_taxonomy() {
    let h = taxonomy_hasher::<Q64_64>();
    let a = h.hash(b"science/quantum").unwrap();
    let b = h.hash(b"quantum/science").unwrap();
    assert!(dist(&a, &b) > 1e-3, "root-first and root-last collapsed");
}

// ============================================================================
// Ancestry monotonicity: dist(parent, child) < dist(parent, stranger)
// ============================================================================

fn check_ancestry<T: FixedFormat>() {
    let h = taxonomy_hasher::<T>();

    let cases = [
        ("science", "science/physics", "art/music"),
        ("science", "science/biology", "law/contracts"),
        ("science/physics", "science/physics/quantum", "art/music/jazz"),
        ("art", "art/music", "science/physics"),
        ("code", "code/rust", "food/baking"),
        ("code/rust", "code/rust/traits", "science/physics/quantum"),
    ];

    for (parent, child, stranger) in cases {
        let p = h.hash(parent.as_bytes()).unwrap();
        let c = h.hash(child.as_bytes()).unwrap();
        let s = h.hash(stranger.as_bytes()).unwrap();
        let d_child = dist(&p, &c);
        let d_stranger = dist(&p, &s);
        assert!(
            d_child < d_stranger,
            "{}: ancestry violated: d({}, {}) = {:.4} >= d({}, {}) = {:.4}",
            T::format_name(), parent, child, d_child, parent, stranger, d_stranger
        );
    }
}

#[test]
fn ancestry_monotonicity() {
    check_ancestry::<Q22_10>();
    check_ancestry::<Q64_64>();
}

#[test]
fn parent_is_closer_to_child_than_to_grandchild_stranger() {
    for check in [
        || {
            let h = taxonomy_hasher::<Q22_10>();
            let p = h.hash(b"science").unwrap();
            let gc = h.hash(b"science/physics/quantum").unwrap();
            let s = h.hash(b"art/music/jazz").unwrap();
            assert!(dist(&p, &gc) < dist(&p, &s));
        },
        || {
            let h = taxonomy_hasher::<Q64_64>();
            let p = h.hash(b"science").unwrap();
            let gc = h.hash(b"science/physics/quantum").unwrap();
            let s = h.hash(b"art/music/jazz").unwrap();
            assert!(dist(&p, &gc) < dist(&p, &s));
        },
    ] {
        check();
    }
}

// ============================================================================
// Sibling separation & branch containment
// ============================================================================

fn check_siblings<T: FixedFormat>() {
    let h = taxonomy_hasher::<T>();
    let siblings = [
        "science/physics",
        "science/biology",
        "science/chemistry",
        "science/geology",
        "science/astronomy",
    ];
    let points: Vec<FixedVector<T>> = siblings.iter().map(|p| h.hash(p.as_bytes()).unwrap()).collect();

    for i in 0..points.len() {
        for j in (i + 1)..points.len() {
            let d = dist(&points[i], &points[j]);
            assert!(
                d > 0.05,
                "{}: siblings {} and {} nearly collide (d = {:.6})",
                T::format_name(), siblings[i], siblings[j], d
            );
        }
    }

    let parent = h.hash(b"science").unwrap();
    let other_root = h.hash(b"art").unwrap();
    for s in ["science/physics", "science/biology", "science/chemistry"] {
        let p = h.hash(s.as_bytes()).unwrap();
        assert!(
            dist(&parent, &p) < dist(&other_root, &p),
            "{}: {} drifted out of its parent branch", T::format_name(), s
        );
    }
}

#[test]
fn siblings_are_separated_and_within_branch() {
    check_siblings::<Q22_10>();
    check_siblings::<Q64_64>();
}

// ============================================================================
// Walk limits: depth cap + radius budget
// ============================================================================

#[test]
fn depth_beyond_max_fails_loudly() {
    let h = taxonomy_hasher::<Q64_64>();
    let too_deep = b"a/b/c/d/e/f/g/h/i";
    match h.hash(too_deep) {
        Err(ToponError::DepthExceeded { max_depth }) => assert_eq!(max_depth, 8),
        other => panic!("expected DepthExceeded, got {:?}", other.map(|_| "Ok(point)")),
    }
}

#[test]
fn depth_eight_is_accepted() {
    let h = taxonomy_hasher::<Q64_64>();
    let at_limit = b"a/b/c/d/e/f/g/h";
    let point = h.hash(at_limit).unwrap();
    assert_eq!(point.len(), DIM + 1);
}

#[test]
fn radius_budget_clamps_walk() {
    let budget = Q64_64::from_str("0.75");
    let limits = WalkLimits { max_depth: 8, radius_budget: budget };
    let h = HierarchicalHasher::<Q64_64>::with_options(
        config(DIM),
        b'/',
        LabelOrder::RootFirst,
        limits,
    )
    .unwrap();

    let point = h.hash(b"a/b/c/d/e/f/g/h").unwrap();

    let mut origin = FixedVector::<Q64_64>::new(DIM + 1);
    origin[0] = Q64_64::one();
    let r = dist(&origin, &point);
    assert!(r <= 0.75 + 0.01, "radius {} exceeds budget 0.75", r);
}

#[test]
fn default_walk_stays_far_inside_budget() {
    let h = taxonomy_hasher::<Q22_10>();
    let mut w = h.walk_origin();
    for label in [&b"a"[..], b"b", b"c", b"d", b"e", b"f", b"g", b"h"] {
        w = h.walk_step(&w, label).unwrap();
    }
    let used = w.used_radius().to_f64();
    assert!(used < 2.8, "harmonic walk used {} > H8", used);

    let point = h.finish(&w).unwrap();
    assert!(point[0].to_f64() < 10.0, "x0 = {} unexpectedly large", point[0].to_f64());
}

#[test]
fn depth_decay_steps_shrink() {
    let h = taxonomy_hasher::<Q64_64>();
    let mut w = h.walk_origin();
    let mut last_step = f64::INFINITY;
    for label in [&b"alpha"[..], b"beta", b"gamma", b"delta"] {
        let prev_used = w.used_radius().to_f64();
        w = h.walk_step(&w, label).unwrap();
        let step = w.used_radius().to_f64() - prev_used;
        assert!(step > 0.0, "step did not move");
        assert!(step < last_step, "step {} did not shrink (prev {})", step, last_step);
        last_step = step;
    }
}

fn check_hyperboloid_constraint<T: FixedFormat>() {
    let h = taxonomy_hasher::<T>();
    for path in ["a", "a/b", "science/physics/quantum/entanglement", "a/b/c/d/e/f/g/h"] {
        let p = h.hash(path.as_bytes()).unwrap();
        let s = T::vector_slice(&p);
        let spatial_sq: f64 = s[1..]
            .iter()
            .map(|&x| common::to_f64(x) * common::to_f64(x))
            .sum();
        let x0 = common::to_f64(s[0]);
        let constraint = x0 * x0 - spatial_sq;
        let tol = 5e-3 + 3.0 * x0 / 1024.0;
        assert!(
            (constraint - 1.0).abs() < tol,
            "{} {path}: x0² − Σxᵢ² = {constraint} (should be 1 ± {tol})",
            T::format_name()
        );
    }
}

#[test]
fn all_outputs_satisfy_hyperboloid_constraint() {
    check_hyperboloid_constraint::<Q22_10>();
    check_hyperboloid_constraint::<Q64_64>();
}

// ============================================================================
// Collision scan — 150k synthetic taxonomy paths (Q22.10)
// ============================================================================

/// Exact-collision scan over 150,000 distinct taxonomy paths in Q22.10
/// (the narrowest production vocabulary format).
#[test]
#[cfg_attr(debug_assertions, ignore = "minutes unoptimized — run with `cargo test --release`")]
fn collision_scan_150k_paths() {
    let h = taxonomy_hasher::<Q22_10>();

    let mut seen = std::collections::HashSet::with_capacity(150_000);
    let mut total = 0usize;

    let origin = h.walk_origin();
    for r in 0..30u32 {
        let root_label = format!("root{:02}", r);
        let root_walk = h.walk_step(&origin, root_label.as_bytes()).unwrap();
        for m in 0..50u32 {
            let mid_label = format!("mid{:02}", m);
            let mid_walk = h.walk_step(&root_walk, mid_label.as_bytes()).unwrap();
            for l in 0..100u32 {
                let leaf_label = format!("leaf{:03}", l);
                let leaf_walk = h.walk_step(&mid_walk, leaf_label.as_bytes()).unwrap();
                let point = h.finish(&leaf_walk).unwrap();

                let key = common::fingerprint_u64(&point);
                assert!(
                    seen.insert(key),
                    "exact collision at {}/{}/{}", root_label, mid_label, leaf_label
                );
                total += 1;
            }
        }
    }
    assert_eq!(total, 150_000);
}
