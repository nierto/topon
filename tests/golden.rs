//! Known-answer (golden vector) tests — the enforcement mechanism for the
//! hash stability policy in the README.
//!
//! `determinism_across_calls` in `basic.rs` only proves that two calls in one
//! process agree; it cannot notice that a refactor changed the algorithm.
//! These tests pin the actual output across **every** supported precision
//! format (`Q22.10`, `Q16.16`, `Q32.32`, `Q64.64`, `Q128.128`, `Q256.256`) in
//! a single test run so any accidental change to mixing constants, fold
//! schedules, walk schedules, or normalization fails loudly and forces a
//! deliberate version bump.
//!
//! ## Regenerating (only for a deliberate, version-bumped output change)
//!
//! ```text
//! cargo test --release --test golden -- --ignored --nocapture regenerate
//! ```
//!
//! That prints the current fingerprints for every format; paste them into
//! the tables below and bump the minor version per the stability policy.

use topon::{
    compat, CoordinateConfig, DomainHash, DomainHasher, Fixed, FixedFormat, GeometricHash,
    HierarchicalHasher, LabelOrder, ManifoldType, SpeedHasher, WalkLimits, Q128_128, Q16_16,
    Q256_256, Q32_32, Q64_64,
};

mod common;
use common::fingerprint;

type Q22_10 = Fixed<i32, 10>;

// ============================================================================
// Pinned golden vectors per format (regenerated for 0.4.0)
// ============================================================================

const CASES_Q22_10: &[(&str, &str)] = &[
    ("domain/s8/example.com", "62c5c59209564b58"),
    ("domain/s8/example.org", "4da39d0c8c2258b7"),
    ("domain/s8/empty", "5a5c60794c2529dc"),
    ("domain/s16/example.com", "06ee96f2bc06635e"),
    ("domain/e8/example.com", "5a3ef1a43f249bfc"),
    ("domain/h8/example.com", "b7f1cf4f8b75d87d"),
    ("domain/s128/example.com", "3f9ad763bdd58f3e"),
    ("speed/s8/example.com", "fb4ad64dca9c5e24"),
    ("speed/s8/binary", "6528cd9b733215ba"),
    ("speed/s16/long-4kb", "ca0db23fdeae0165"),
    ("hier/h16/deep.sub.example.com", "50e592d8aebdc3bc"),
    ("hier/h16/taxonomy", "e786109c63ab69b4"),
    ("hier/h16/taxonomy-depth8", "b3aaefaeffa54450"),
    ("compat/s16/example.com", "06ee96f2bc06635e"),
    ("domain_hash/s8/UPPER.COM", "0fdf172a772b9451"),
];
const CASES_Q16_16: &[(&str, &str)] = &[
    ("domain/s8/example.com", "374ea9500da67af0"),
    ("domain/s8/example.org", "abb7d7437a35f88c"),
    ("domain/s8/empty", "79ebaf69f164c345"),
    ("domain/s16/example.com", "7974138c2ac49824"),
    ("domain/e8/example.com", "3f707a6f0762a846"),
    ("domain/h8/example.com", "8dcbedf1ab23ccf3"),
    ("domain/s128/example.com", "8025dca578f5fbc1"),
    ("speed/s8/example.com", "7eb647a69614e21c"),
    ("speed/s8/binary", "da33d840c7155a9d"),
    ("speed/s16/long-4kb", "ac6f5fd08f71e39c"),
    ("hier/h16/deep.sub.example.com", "0e46d337614d7814"),
    ("hier/h16/taxonomy", "01edb1b88fac0561"),
    ("hier/h16/taxonomy-depth8", "e437632ad2eff69d"),
    ("compat/s16/example.com", "7974138c2ac49824"),
    ("domain_hash/s8/UPPER.COM", "badaf3281594017d"),
];
const CASES_Q32_32: &[(&str, &str)] = &[
    ("domain/s8/example.com", "530a6a46fcc4a005"),
    ("domain/s8/example.org", "16e47284dd904617"),
    ("domain/s8/empty", "cfbe4f85baf937f9"),
    ("domain/s16/example.com", "bb9736587e9983d3"),
    ("domain/e8/example.com", "f0e323f027fe100c"),
    ("domain/h8/example.com", "258544addabdaa67"),
    ("domain/s128/example.com", "6b5895b9c2a44b35"),
    ("speed/s8/example.com", "3a57d6eab5cc7574"),
    ("speed/s8/binary", "5ab9b97682716efd"),
    ("speed/s16/long-4kb", "90de00c6eb63c925"),
    ("hier/h16/deep.sub.example.com", "a3c8bc1b127a01c4"),
    ("hier/h16/taxonomy", "bfecb1a54f7add19"),
    ("hier/h16/taxonomy-depth8", "2d5b92548a015ad6"),
    ("compat/s16/example.com", "bb9736587e9983d3"),
    ("domain_hash/s8/UPPER.COM", "0ccaecc7c5ce6910"),
];
const CASES_Q64_64: &[(&str, &str)] = &[
    ("domain/s8/example.com", "187b41018800ad15"),
    ("domain/s8/example.org", "5489ec49085cdd49"),
    ("domain/s8/empty", "05726d41aa77b778"),
    ("domain/s16/example.com", "f83daf3a1b0f9a1d"),
    ("domain/e8/example.com", "ac2d3cd5286a5329"),
    ("domain/h8/example.com", "a1952ae63ebe20b7"),
    ("domain/s128/example.com", "0ba3124b8c7ad733"),
    ("speed/s8/example.com", "1dcc9d46541a0cb9"),
    ("speed/s8/binary", "79a708e6dcc5b3b9"),
    ("speed/s16/long-4kb", "627cc66d9228f09b"),
    ("hier/h16/deep.sub.example.com", "c034987aebbf5120"),
    ("hier/h16/taxonomy", "e0db4125988c3dd4"),
    ("hier/h16/taxonomy-depth8", "71c052b308c9b0ae"),
    ("compat/s16/example.com", "f83daf3a1b0f9a1d"),
    ("domain_hash/s8/UPPER.COM", "8d90a2e431cdfe11"),
];
const CASES_Q128_128: &[(&str, &str)] = &[
    ("domain/s8/example.com", "d7e292c9b2d1d52b"),
    ("domain/s8/example.org", "7527f2e2f748760e"),
    ("domain/s8/empty", "011d7f0606d70f8b"),
    ("domain/s16/example.com", "f65321383b890230"),
    ("domain/e8/example.com", "749ace61a5e70f1d"),
    ("domain/h8/example.com", "2cc8842abee44328"),
    ("domain/s128/example.com", "6000c63dccd79bbf"),
    ("speed/s8/example.com", "5595180b604fdc87"),
    ("speed/s8/binary", "8b73929d86ce25f1"),
    ("speed/s16/long-4kb", "1ec60648a5672faf"),
    ("hier/h16/deep.sub.example.com", "856b3dda7dad7f0f"),
    ("hier/h16/taxonomy", "804d61b9f369f258"),
    ("hier/h16/taxonomy-depth8", "6dd460f8e19255d2"),
    ("compat/s16/example.com", "f65321383b890230"),
    ("domain_hash/s8/UPPER.COM", "a397725eff303a66"),
];
const CASES_Q256_256: &[(&str, &str)] = &[
    ("domain/s8/example.com", "cdafdc4c1e6f46ac"),
    ("domain/s8/example.org", "b0a69868e2655edc"),
    ("domain/s8/empty", "20be64a91db416a2"),
    ("domain/s16/example.com", "a0e669ce1f13ab75"),
    ("domain/e8/example.com", "0a7c65a76e68618a"),
    ("domain/h8/example.com", "26b0b71cd34fca73"),
    ("domain/s128/example.com", "413cc4d71afd8335"),
    ("speed/s8/example.com", "e4d221e06b367e80"),
    ("speed/s8/binary", "6bfe13dbfee51edb"),
    ("speed/s16/long-4kb", "7265a6a6980204be"),
    ("hier/h16/deep.sub.example.com", "90a136d9797a1b5e"),
    ("hier/h16/taxonomy", "4f4431335016a858"),
    ("hier/h16/taxonomy-depth8", "acc39f12c89135f9"),
    ("compat/s16/example.com", "a0e669ce1f13ab75"),
    ("domain_hash/s8/UPPER.COM", "09fccf59eb3ca2cf"),
];

// ============================================================================
// Case construction — one place, used by both the assertion and regeneration
// ============================================================================

fn cfg_for(dim: usize, m: ManifoldType) -> CoordinateConfig {
    CoordinateConfig { dimension: dim, manifold_type: m }
}

/// Compute every case's fingerprint for format `T`.
fn compute_all<T: FixedFormat>() -> Vec<(&'static str, String)> {
    use ManifoldType::{Euclidean, Hyperbolic, Sphere};

    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut push = |name: &'static str, fp: String| out.push((name, fp));

    // ---- domain mode ----
    let d_s8 = DomainHasher::<T>::new(cfg_for(8, Sphere)).unwrap();
    push("domain/s8/example.com", fingerprint(&d_s8.hash(b"example.com").unwrap()));
    push("domain/s8/example.org", fingerprint(&d_s8.hash(b"example.org").unwrap()));
    push("domain/s8/empty", fingerprint(&d_s8.hash(b"").unwrap()));

    let d_s16 = DomainHasher::<T>::new(cfg_for(16, Sphere)).unwrap();
    push("domain/s16/example.com", fingerprint(&d_s16.hash(b"example.com").unwrap()));

    let d_e8 = DomainHasher::<T>::new(cfg_for(8, Euclidean)).unwrap();
    push("domain/e8/example.com", fingerprint(&d_e8.hash(b"example.com").unwrap()));

    let d_h8 = DomainHasher::<T>::new(cfg_for(8, Hyperbolic)).unwrap();
    push("domain/h8/example.com", fingerprint(&d_h8.hash(b"example.com").unwrap()));

    // The default config, which `domain_hasher()` returns.
    let d_default = DomainHasher::<T>::new(CoordinateConfig::default()).unwrap();
    push("domain/s128/example.com", fingerprint(&d_default.hash(b"example.com").unwrap()));

    // ---- speed mode ----
    let s_s8 = SpeedHasher::<T>::new(cfg_for(8, Sphere)).unwrap();
    push("speed/s8/example.com", fingerprint(&s_s8.hash(b"example.com").unwrap()));
    let binary: Vec<u8> = (0..=255u8).collect();
    push("speed/s8/binary", fingerprint(&s_s8.hash(&binary).unwrap()));

    let s_s16 = SpeedHasher::<T>::new(cfg_for(16, Sphere)).unwrap();
    let long: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
    push("speed/s16/long-4kb", fingerprint(&s_s16.hash(&long).unwrap()));

    // ---- hierarchical mode ----
    let h_dom = HierarchicalHasher::<T>::new(cfg_for(16, Hyperbolic)).unwrap();
    push(
        "hier/h16/deep.sub.example.com",
        fingerprint(&h_dom.hash(b"deep.sub.example.com").unwrap()),
    );

    let h_tax = HierarchicalHasher::<T>::taxonomy(cfg_for(16, Hyperbolic)).unwrap();
    push("hier/h16/taxonomy", fingerprint(&h_tax.hash(b"science/physics/quantum").unwrap()));
    push("hier/h16/taxonomy-depth8", fingerprint(&h_tax.hash(b"a/b/c/d/e/f/g/h").unwrap()));

    // ---- compat shim (free-function surface) ----
    push(
        "compat/s16/example.com",
        fingerprint(&compat::domain_to_coordinates_as::<T>("example.com", &cfg_for(16, Sphere)).unwrap()),
    );

    // ---- normalization path (hash_domain, not hash) ----
    push(
        "domain_hash/s8/UPPER.COM",
        fingerprint(&d_s8.hash_domain("  UPPER.COM.  ").unwrap()),
    );

    out
}

fn verify_format<T: FixedFormat>(cases: &[(&str, &str)]) {
    let computed = compute_all::<T>();
    assert_eq!(
        computed.len(),
        cases.len(),
        "{}: case list and pinned table are out of sync",
        T::format_name()
    );

    let mut drift: Vec<String> = Vec::new();
    for ((name, actual), (pinned_name, expected)) in computed.iter().zip(cases) {
        assert_eq!(name, pinned_name, "{}: case order changed", T::format_name());
        if actual != expected {
            drift.push(format!("  {name}\n    expected {expected}\n    actual   {actual}"));
        }
    }

    assert!(
        drift.is_empty(),
        "{}: hash output changed for {} case(s) — this is a BREAKING output change.\n\
         If deliberate: bump the minor version per the README stability policy, \
         regenerate with `cargo test --release --test golden -- --ignored --nocapture regenerate`, and \
         note it in CHANGELOG.md.\n{}",
        T::format_name(),
        drift.len(),
        drift.join("\n")
    );
}

fn print_table<T: FixedFormat>(const_name: &str) {
    println!("const {const_name}: &[(&str, &str)] = &[");
    for (name, fp) in compute_all::<T>() {
        println!("    ({:?}, {:?}),", name, fp);
    }
    println!("];");
}

// ============================================================================
// Tests
// ============================================================================

#[test]
fn golden_vectors_are_stable() {
    verify_format::<Q22_10>(CASES_Q22_10);
    verify_format::<Q16_16>(CASES_Q16_16);
    verify_format::<Q32_32>(CASES_Q32_32);
    verify_format::<Q64_64>(CASES_Q64_64);
    verify_format::<Q128_128>(CASES_Q128_128);
    verify_format::<Q256_256>(CASES_Q256_256);
}

#[test]
fn output_is_stable_across_instances() {
    assert_eq!(compute_all::<Q22_10>(), compute_all::<Q22_10>());
    assert_eq!(compute_all::<Q16_16>(), compute_all::<Q16_16>());
    assert_eq!(compute_all::<Q32_32>(), compute_all::<Q32_32>());
    assert_eq!(compute_all::<Q64_64>(), compute_all::<Q64_64>());
    assert_eq!(compute_all::<Q128_128>(), compute_all::<Q128_128>());
    assert_eq!(compute_all::<Q256_256>(), compute_all::<Q256_256>());
}

#[test]
#[ignore = "regeneration tool: run with --nocapture to print the CASES tables"]
fn regenerate() {
    print_table::<Q22_10>("CASES_Q22_10");
    print_table::<Q16_16>("CASES_Q16_16");
    print_table::<Q32_32>("CASES_Q32_32");
    print_table::<Q64_64>("CASES_Q64_64");
    print_table::<Q128_128>("CASES_Q128_128");
    print_table::<Q256_256>("CASES_Q256_256");
}

// ============================================================================
// Config validation — never panic from safe code
// ============================================================================

#[test]
fn oversized_dimension_is_rejected_not_panicked() {
    let cfg = cfg_for(topon::MAX_DIMENSION + 1, ManifoldType::Sphere);
    assert_eq!(cfg.validate(), Err(topon::ToponError::InvalidConfig));
    assert!(DomainHasher::<Q64_64>::new(cfg.clone()).is_err());
    assert!(SpeedHasher::<Q64_64>::new(cfg.clone()).is_err());
    assert!(HierarchicalHasher::<Q64_64>::new(cfg.clone()).is_err());
    assert!(topon::speed_hasher(cfg.clone()).is_err());
    assert!(topon::hierarchical_hasher(cfg.clone()).is_err());
    assert!(compat::domain_to_coordinates("example.com", &cfg).is_err());
    assert!(HierarchicalHasher::<Q64_64>::with_options(
        cfg,
        b'/',
        LabelOrder::RootFirst,
        WalkLimits::default()
    )
    .is_err());
}

#[test]
fn zero_dimension_is_rejected() {
    for m in [ManifoldType::Sphere, ManifoldType::Euclidean, ManifoldType::Hyperbolic] {
        let cfg = cfg_for(0, m);
        assert_eq!(cfg.validate(), Err(topon::ToponError::InvalidConfig), "{m:?}");
        assert!(DomainHasher::<Q64_64>::new(cfg.clone()).is_err(), "{m:?}");
        assert!(SpeedHasher::<Q64_64>::new(cfg.clone()).is_err(), "{m:?}");
        assert!(HierarchicalHasher::<Q64_64>::new(cfg).is_err(), "{m:?}");
    }
}

#[test]
fn max_dimension_is_accepted() {
    let cfg = cfg_for(topon::MAX_DIMENSION, ManifoldType::Sphere);
    assert_eq!(cfg.validate(), Ok(()));
    let h = DomainHasher::<Q64_64>::new(cfg).expect("MAX_DIMENSION must be constructible");
    assert_eq!(h.hash(b"example.com").unwrap().len(), topon::MAX_DIMENSION + 1);
}

#[test]
fn validated_constructor_matches_validate() {
    assert!(CoordinateConfig::new(16, ManifoldType::Sphere).is_ok());
    assert!(CoordinateConfig::new(0, ManifoldType::Sphere).is_err());
    assert!(CoordinateConfig::new(topon::MAX_DIMENSION + 1, ManifoldType::Sphere).is_err());
}
