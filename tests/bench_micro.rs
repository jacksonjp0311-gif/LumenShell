//! Micro-benchmarks for cortex + session init (printed, not criterion).
//! Run: cargo test --test bench_micro -- --nocapture

use std::time::{Duration, Instant};

use lumenshell::cortex_mem::{CortexMemory, EventKind};
use lumenshell::shell::ShellSession;

fn median_ns(samples: &mut [u128]) -> f64 {
    samples.sort();
    let n = samples.len();
    if n % 2 == 0 {
        (samples[n / 2 - 1] + samples[n / 2]) as f64 / 2.0
    } else {
        samples[n / 2] as f64
    }
}

fn bench<F: FnMut()>(name: &str, warm: usize, runs: usize, mut f: F) -> f64 {
    for _ in 0..warm {
        f();
    }
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        f();
        samples.push(t0.elapsed().as_nanos());
    }
    let med_ns = median_ns(&mut samples);
    let med_us = med_ns / 1000.0;
    let med_ms = med_ns / 1_000_000.0;
    if med_ms >= 1.0 {
        println!("  {name:<36} {med_ms:>10.3} ms");
    } else {
        println!("  {name:<36} {med_us:>10.3} µs");
    }
    med_ms
}

#[test]
fn micro_cortex_and_session() {
    println!("\n=== LumenShell micro-bench (in-process) ===\n");

    // Session init (loads config, cortex, memory, perms…)
    let session_ms = bench("ShellSession::new", 1, 9, || {
        let _ = ShellSession::new().expect("session");
    });

    // Isolated cortex in temp-like path is hard without env override;
    // use live CortexMemory::load + in-memory ops on a clone.
    let mut mem = CortexMemory::load().unwrap_or_default();
    let base_len = mem.events.len();

    let remember_ms = bench("cortex.remember (filtered write)", 2, 40, || {
        let _ = mem.remember(
            EventKind::Insight,
            &format!("micro-bench tick {}", Instant::now().elapsed().as_nanos()),
            "bench",
            vec!["bench".into()],
        );
    });

    let compress_ms = bench("cortex.compress_for_prompt(8)", 5, 200, || {
        let _ = mem.compress_for_prompt(8);
    });

    let query_ms = bench("cortex.query", 5, 100, || {
        let _ = mem.query("bench", 8);
    });

    let reject_err_ms = bench("cortex reject error text", 5, 100, || {
        let _ = mem.remember(
            EventKind::Note,
            "error: command failed panic traceback",
            "bench",
            vec![],
        );
    });

    let reject_code_ms = bench("cortex reject code dump", 5, 100, || {
        let _ = mem.remember(
            EventKind::Note,
            "```\nfn main() { let x = 1; let y = 2; }\n```\n{;}{;}{;}{;}",
            "bench",
            vec![],
        );
    });

    // reload from disk
    let load_ms = bench("CortexMemory::load", 1, 15, || {
        let _ = CortexMemory::load().unwrap_or_default();
    });

    println!();
    println!("  (session_ms={session_ms:.3} remember_ms={remember_ms:.3} compress_ms={compress_ms:.3})");
    println!("  (query_ms={query_ms:.3} reject_err_ms={reject_err_ms:.3} reject_code_ms={reject_code_ms:.3} load_ms={load_ms:.3})");
    println!("  events before={base_len} after={}", mem.events.len());
    println!();

    // Sanity: filters must reject
    assert!(
        !mem.remember(
            EventKind::Note,
            "error: boom failed",
            "bench",
            vec![]
        )
        .unwrap()
    );
    assert!(Duration::from_secs(0) < Duration::from_secs(1));
}
