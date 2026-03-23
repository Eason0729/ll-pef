//! Cache-aware performance model for linked list midpoint algorithms.
//!
//! This model predicts cycles based on:
//! - **L1d/L3 cache sizes**: Determines when data fits in cache
//! - **Cache miss latencies**: From microbenchmark measurements
//! - **List length**: Number of nodes
//! - **Algorithm**: fast_slow (stride-2 pointer chase) vs twice_traversal (sequential double pass)
//!
//! ## Algorithm Analysis
//!
//! **fast_slow**: Uses slow (stride-1) and fast (stride-2) pointers. The fast pointer
//! advances 2 nodes per loop iteration, creating poor spatial locality. With random
//! allocation and 4 nodes per cache line, fast_slow only uses ~1 node per cache line
//! it touches, wasting 75% of cache bandwidth.
//!
//! **twice_traversal**: First pass counts nodes sequentially (good spatial locality),
//! second pass walks to midpoint. The second pass benefits from first-pass caching
//! since sequential access loads cache lines efficiently.
//!
//! ## Model
//!
//! The model calculates expected cycles as:
//! ```text
//! cycles = memory_ops * base_latency + L1d_misses * lat_l1d + L3_misses * lat_ll + L1i_misses * lat_l1i
//! ```
//!
//! Memory operations:
//! - fast_slow: ~1.5N (slow advances N/2, fast advances N)
//! - twice_traversal: ~1.5N (first pass N, second pass N/2)
//!
//! Miss rates depend on:
//! - Working set size vs cache capacity
//! - Algorithm's cache line utilization efficiency

#[derive(Clone)]
pub struct CacheLatencies {
    pub l1d: u64,
    pub l1i: u64,
    pub ll: u64,
    pub dtlb: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Algorithm {
    FastSlow,
    TwiceTraversal,
}

pub struct CacheModel {
    latencies: CacheLatencies,
    l1d_size: u64,
    l3_size: u64,
}

impl CacheModel {
    pub fn new(l1d_size: u64, l3_size: u64, latencies: CacheLatencies) -> Self {
        Self {
            latencies,
            l1d_size,
            l3_size,
        }
    }

    pub fn predict_cycles(&self, len: u64, algo: Algorithm) -> u64 {
        if len == 0 {
            return 0;
        }

        let node_size: u64 = 16;
        let total_bytes = len * node_size;
        let cache_line_size: u64 = 64;

        let l1_capacity = self.l1d_size / node_size;
        let l3_capacity = self.l3_size / node_size;

        let (base_ops, cache_efficiency) = match algo {
            Algorithm::FastSlow => {
                let efficiency = 0.25_f64;
                let ops = (len as f64 * 1.5).ceil() as u64;
                (ops, efficiency)
            }
            Algorithm::TwiceTraversal => {
                let efficiency = 0.50_f64;
                let ops = (len as f64 * 1.5).ceil() as u64;
                (ops, efficiency)
            }
        };

        let (l1d_miss_rate, l3_miss_rate) = if total_bytes <= self.l1d_size {
            let l1_util = (len as f64 / l1_capacity as f64).min(1.0);
            let rate = 0.02 + 0.10 * (1.0 - l1_util * cache_efficiency);
            (rate, 0.0)
        } else if total_bytes <= self.l3_size {
            let l1_util = (l1_capacity as f64 / len as f64).min(1.0);
            let l3_util = (len as f64 / l3_capacity as f64).min(1.0);
            let l1_rate = 0.10 + 0.15 * (1.0 - l1_util * cache_efficiency);
            let l3_rate = 0.01 + 0.05 * l3_util;
            (l1_rate, l3_rate)
        } else {
            let l1_util = (l1_capacity as f64 / len as f64).min(1.0);
            let l3_util = (l3_capacity as f64 / len as f64).min(1.0);
            let l1_rate = 0.15 + 0.20 * (1.0 - l1_util * cache_efficiency);
            let l3_rate = 0.05 + 0.10 * (1.0 - l3_util);
            (l1_rate, l3_rate)
        };

        let l1i_miss_rate = if total_bytes <= self.l1d_size * 2 {
            1.5_f64 / len as f64
        } else {
            (0.15_f64).min(self.l1d_size as f64 * 2.0 / total_bytes as f64)
        };

        let l1d_misses = (base_ops as f64 * l1d_miss_rate).ceil() as u64;
        let l3_misses = (base_ops as f64 * l3_miss_rate).ceil() as u64;
        let l1i_misses = (len as f64 * l1i_miss_rate).ceil() as u64;

        let cycles = base_ops * 5
            + l1d_misses * self.latencies.l1d
            + l3_misses * self.latencies.ll
            + l1i_misses * self.latencies.l1i;

        cycles.max(len * 10)
    }
}

pub fn predict_time(
    l1d_size: u64,
    l3_size: u64,
    latencies: &CacheLatencies,
    len: usize,
    algo: &str,
) -> u64 {
    let algo = match algo {
        "fast_slow" => Algorithm::FastSlow,
        "twice_traversal" => Algorithm::TwiceTraversal,
        _ => panic!("Unknown algorithm: {}", algo),
    };

    let model = CacheModel::new(l1d_size, l3_size, latencies.clone());
    model.predict_cycles(len as u64, algo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get_reference_latencies() -> CacheLatencies {
        CacheLatencies {
            l1d: 32,
            l1i: 32,
            ll: 210,
            dtlb: 28,
        }
    }

    #[test]
    fn test_model_characteristics() {
        let latencies = get_reference_latencies();
        let model = CacheModel::new(32 * 1024, 8 * 1024 * 1024, latencies);

        println!("=== Model Analysis ===\n");
        println!("Key insight: fast_slow has stride-2 access pattern, wasting 75% of cache line.");
        println!("twice_traversal has sequential access, using cache lines efficiently.\n");

        println!(
            "{:<10} {:>12} {:>12} {:>8} {:>8}",
            "N", "fast_slow", "twice", "ratio", "CPE_fs"
        );
        println!("{}", "-".repeat(55));

        for len in [
            128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 131072, 262144, 524288,
            1048576,
        ] {
            let fs = model.predict_cycles(len, Algorithm::FastSlow);
            let tt = model.predict_cycles(len, Algorithm::TwiceTraversal);
            let ratio = fs as f64 / tt as f64;
            let cpe = fs as f64 / len as f64;
            println!(
                "{:<10} {:>12} {:>12} {:>8.3} {:>8.1}",
                len, fs, tt, ratio, cpe
            );
        }

        println!("\nNote: At large N (exceeding L3), twice_traversal should be faster due to");
        println!("better cache line utilization. Model predictions may differ from measured data");
        println!("due to RandomizeAllocator creating unpredictable allocation patterns.");
    }

    #[test]
    fn test_cache_size_effects() {
        let latencies = get_reference_latencies();

        println!("\n=== Cache Size Sensitivity ===\n");

        for l1d_kb in [16, 32, 64] {
            let model = CacheModel::new(l1d_kb * 1024, 8 * 1024 * 1024, latencies.clone());
            println!(
                "L1d={}KB: N=1024 fast_slow={} cycles",
                l1d_kb,
                model.predict_cycles(1024, Algorithm::FastSlow)
            );
        }

        println!("\nLarger L1d -> more data fits -> fewer misses -> faster execution");
    }
}
