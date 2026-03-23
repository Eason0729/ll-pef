#![feature(allocator_api)]
#![feature(ptr_alignment_type)]

mod alloc;
mod experiment;
mod latency;
mod model;
mod perf;

use std::process::ExitCode;

use clap::Parser;

use experiment::{FastSlow, ListConfig, TwiceTraversal};
use perf::{Benchmark, PerfConfig, PerfMeasurement, PerfStats};

#[derive(Parser)]
#[command(name = "ll-pef")]
#[command(about = "List layout performance evaluation framework")]
struct Cli {
    #[arg(long, default_value_t = 128)]
    min_len: usize,
    #[arg(long, default_value_t = 1048576)]
    max_len: usize,
    #[arg(long, default_value_t = 30)]
    iterations: usize,
    #[arg(long, default_value_t = 5)]
    warmup: usize,
}

fn next_len(len: usize) -> usize {
    len.saturating_mul(2).max(len + 1)
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    println!("=== Cache/TLB Miss Latency (cycles) ===");
    println!("{:<20} {:>15}", "Event", "Latency (cycles)");
    println!("{:<20} {:>15}", "L1i Miss", latency::measure_l1i_latency());
    println!("{:<20} {:>15}", "L1d Miss", latency::measure_l1d_latency());
    println!(
        "{:<20} {:>15}",
        "Ll (L3) Miss",
        latency::measure_ll_latency()
    );
    println!(
        "{:<20} {:>15}",
        "dTLB Miss",
        latency::measure_dtlb_latency()
    );
    println!();
    let perf_config = PerfConfig {
        cycles: true,
        instructions: true,
        cache_references: true,
        cache_misses: true,
        l1_d_cache_misses: true,
        l1_i_cache_misses: true,
        ll_cache_misses: true,
        dtlb_load_misses: true,
        dtlb_store_misses: true,
    };

    println!(
        "len,algo,samples,mean_cycles,median_cycles,min_cycles,p95_cycles,mean_l1_d_misses,mean_l1_i_misses,mean_ll_misses,mean_dtlb_load_misses,mean_dtlb_store_misses,cycles_per_instruction"
    );

    let lengths: Vec<usize> = {
        let mut lens = Vec::new();
        let mut len = cli.min_len.max(1);
        loop {
            lens.push(len);
            if len >= cli.max_len {
                break;
            }
            len = next_len(len);
        }
        lens
    };

    type AlgoBench = Benchmark<ListConfig>;
    let fast_slow_benches: Vec<AlgoBench> = lengths
        .iter()
        .map(|&l| {
            Benchmark::new(ListConfig { len: l })
                .perf_config(perf_config)
                .iterations(cli.iterations)
                .warmup_iterations(cli.warmup)
        })
        .collect();

    let twice_benches: Vec<AlgoBench> = lengths
        .iter()
        .map(|&l| {
            Benchmark::new(ListConfig { len: l })
                .perf_config(perf_config)
                .iterations(cli.iterations)
                .warmup_iterations(cli.warmup)
        })
        .collect();

    for _ in 0..cli.warmup {
        for i in 0..lengths.len() {
            fast_slow_benches[i].run_once::<FastSlow<std::alloc::System>>();
            twice_benches[i].run_once::<TwiceTraversal<std::alloc::System>>();
        }
    }

    let mut fast_slow_results: Vec<Vec<PerfMeasurement>> = vec![Vec::new(); lengths.len()];
    let mut twice_results: Vec<Vec<PerfMeasurement>> = vec![Vec::new(); lengths.len()];

    for _ in 0..cli.iterations {
        for i in 0..lengths.len() {
            fast_slow_results[i]
                .push(fast_slow_benches[i].run_once::<FastSlow<std::alloc::System>>());
            twice_results[i]
                .push(twice_benches[i].run_once::<TwiceTraversal<std::alloc::System>>());
        }
    }

    for (i, &len) in lengths.iter().enumerate() {
        let fast_slow = PerfStats::from_raw(&fast_slow_results[i]);
        let twice = PerfStats::from_raw(&twice_results[i]);
        print_stats("fast_slow", len, &fast_slow);
        print_stats("twice_traversal", len, &twice);
    }

    ExitCode::SUCCESS
}

fn print_stats(algo: &str, len: usize, stats: &PerfStats) {
    println!(
        "{},{},{},{},{},{},{},{},{},{},{},{},{:.3}",
        len,
        algo,
        stats.samples,
        stats.mean.cycles,
        stats.median.cycles,
        stats.min.cycles,
        stats.p95.cycles,
        stats.mean.l1_d_cache_misses,
        stats.mean.l1_i_cache_misses,
        stats.mean.ll_cache_misses,
        stats.mean.dtlb_load_misses,
        stats.mean.dtlb_store_misses,
        stats.mean.cycles_per_instruction()
    );
}
