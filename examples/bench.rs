//! Throughput benchmark for all three modes — the source of the numbers in
//! the README's Performance section.
//!
//! Run:
//!     cargo run --release --example bench
//!
//! Always build with `--release`: the fixed-point inner loops are 10–50×
//! slower unoptimized and debug numbers are meaningless.

use std::hint::black_box;
use std::time::{Duration, Instant};

use topon::{
    CoordinateConfig, DomainHasher, Fixed, FixedFormat, GeometricHash, HierarchicalHasher,
    ManifoldType, SpeedHasher, Q128_128, Q16_16, Q256_256, Q32_32, Q64_64,
};

/// Run `f` enough times to spend at least `MIN_TIME`, return per-call time.
fn time<F: FnMut()>(mut f: F) -> Duration {
    const MIN_TIME: Duration = Duration::from_millis(250);

    // Warm up caches and branch predictors.
    for _ in 0..16 {
        f();
    }

    let mut iters = 64u32;
    loop {
        let start = Instant::now();
        for _ in 0..iters {
            f();
        }
        let elapsed = start.elapsed();
        if elapsed >= MIN_TIME || iters > 1 << 24 {
            return elapsed / iters;
        }
        iters *= 4;
    }
}

fn per_sec(d: Duration) -> f64 {
    1.0 / d.as_secs_f64()
}

fn bench_format_row<T: FixedFormat>(domain: &[u8]) {
    let cfg = CoordinateConfig { dimension: 16, manifold_type: ManifoldType::Sphere };
    let d = DomainHasher::<T>::new(cfg.clone()).unwrap();
    let s = SpeedHasher::<T>::new(cfg).unwrap();

    let dt = time(|| {
        black_box(d.hash(black_box(domain)).unwrap());
    });
    let st = time(|| {
        black_box(s.hash(black_box(domain)).unwrap());
    });

    println!(
        "  {:<12} {:>9.1} µs {:>9.1} µs {:>11.1}×",
        T::format_name(),
        dt.as_secs_f64() * 1e6,
        st.as_secs_f64() * 1e6,
        dt.as_secs_f64() / st.as_secs_f64(),
    );
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("WARNING: debug build — rerun with --release for meaningful numbers.\n");
    }

    println!("Topon benchmark — default format: {}", Q64_64::format_name());
    println!("{}", "=".repeat(64));

    let domain = b"deep.sub.example.com";

    // ---- per-hash latency by mode and dimension (Q64.64) ----
    println!("\nSingle hash (Q64.64), input = {:?} ({} bytes)", "deep.sub.example.com", domain.len());
    println!("{:<12} {:>14} {:>14} {:>12}", "dimension", "domain mode", "speed mode", "speed/domain");
    for dim in [8usize, 16, 32, 128] {
        let cfg = CoordinateConfig { dimension: dim, manifold_type: ManifoldType::Sphere };
        let d = DomainHasher::<Q64_64>::new(cfg.clone()).unwrap();
        let s = SpeedHasher::<Q64_64>::new(cfg).unwrap();

        let dt = time(|| {
            black_box(d.hash(black_box(domain)).unwrap());
        });
        let st = time(|| {
            black_box(s.hash(black_box(domain)).unwrap());
        });

        println!(
            "S^{:<10} {:>9.1} µs {:>9.1} µs {:>11.1}×",
            dim,
            dt.as_secs_f64() * 1e6,
            st.as_secs_f64() * 1e6,
            dt.as_secs_f64() / st.as_secs_f64(),
        );
    }

    // ---- hashes per second at the two headline configs ----
    println!("\nThroughput (hashes/sec, Q64.64, 20-byte input)");
    for (label, dim) in [("S^16  (recommended)", 16usize), ("S^128 (default)", 128)] {
        let cfg = CoordinateConfig { dimension: dim, manifold_type: ManifoldType::Sphere };
        let d = DomainHasher::<Q64_64>::new(cfg.clone()).unwrap();
        let s = SpeedHasher::<Q64_64>::new(cfg).unwrap();
        let dt = time(|| {
            black_box(d.hash(black_box(domain)).unwrap());
        });
        let st = time(|| {
            black_box(s.hash(black_box(domain)).unwrap());
        });
        println!(
            "  {:<20} domain {:>10.0}/s    speed {:>10.0}/s",
            label,
            per_sec(dt),
            per_sec(st)
        );
    }

    // ---- across precision formats in one binary (S^16) ----
    println!("\nPrecision formats on S^16 (all coexisting in one binary)");
    println!("  {:<12} {:>12} {:>12} {:>12}", "format", "domain mode", "speed mode", "speed/domain");
    bench_format_row::<Fixed<i32, 10>>(domain);
    bench_format_row::<Q16_16>(domain);
    bench_format_row::<Q32_32>(domain);
    bench_format_row::<Q64_64>(domain);
    bench_format_row::<Q128_128>(domain);
    bench_format_row::<Q256_256>(domain);

    // ---- bulk byte throughput (speed mode is the arbitrary-bytes mode) ----
    println!("\nBulk throughput, speed mode on S^16 (Q64.64)");
    let cfg = CoordinateConfig { dimension: 16, manifold_type: ManifoldType::Sphere };
    let s = SpeedHasher::<Q64_64>::new(cfg).unwrap();
    for len in [64usize, 1024, 16_384, 262_144] {
        let buf: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let t = time(|| {
            black_box(s.hash(black_box(&buf)).unwrap());
        });
        println!(
            "  {:>8} B  {:>10.1} µs  {:>8.2} MB/s",
            len,
            t.as_secs_f64() * 1e6,
            (len as f64 / 1e6) / t.as_secs_f64()
        );
    }

    // ---- hierarchical: full hash vs incremental walk ----
    println!("\nHierarchical mode on H^16 (Q64.64, 3-level taxonomy path)");
    let hcfg = CoordinateConfig { dimension: 16, manifold_type: ManifoldType::Hyperbolic };
    let h = HierarchicalHasher::<Q64_64>::taxonomy(hcfg).unwrap();

    let full = time(|| {
        black_box(h.hash(black_box(b"science/physics/quantum")).unwrap());
    });
    println!(
        "  full hash per leaf      {:>10.1} µs  ({:.0}/s)",
        full.as_secs_f64() * 1e6,
        per_sec(full)
    );

    let origin = h.walk_origin();
    let root = h.walk_step(&origin, b"science").unwrap();
    let mid = h.walk_step(&root, b"physics").unwrap();
    let leaf_only = time(|| {
        let w = h.walk_step(black_box(&mid), black_box(b"quantum")).unwrap();
        black_box(h.finish(&w).unwrap());
    });
    println!(
        "  incremental leaf step   {:>10.1} µs  ({:.0}/s)   {:.1}× faster",
        leaf_only.as_secs_f64() * 1e6,
        per_sec(leaf_only),
        full.as_secs_f64() / leaf_only.as_secs_f64()
    );

    println!("\nNote: zero floating point anywhere — every figure above is");
    println!("fixed-point arithmetic with 0 ULP transcendentals.");
}
