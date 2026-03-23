use perf_event_open::config::{Cpu, Opts, Proc};
use perf_event_open::count::Counter;
use perf_event_open::event::hw::{Hardware, Op, OpResult, Type};
use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous, munmap};

fn get_l3_cache_size() -> usize {
    let size_path = "/sys/devices/system/cpu/cpu0/cache/index3/size";
    let size_str = std::fs::read_to_string(size_path).unwrap_or_else(|_| "3072K".to_string());
    let size_str = size_str.trim();
    let size_bytes = if size_str.ends_with('K') {
        size_str[..size_str.len() - 1]
            .parse::<usize>()
            .unwrap_or(3072)
            * 1024
    } else if size_str.ends_with('M') {
        size_str[..size_str.len() - 1].parse::<usize>().unwrap_or(3) * 1024 * 1024
    } else {
        size_str.parse::<usize>().unwrap_or(3072 * 1024)
    };
    size_bytes
}

fn flush_l3_cache() {
    let l3_size = get_l3_cache_size();
    let size = l3_size * 2;
    let ptr = match unsafe {
        mmap_anonymous(
            std::ptr::null_mut(),
            size,
            ProtFlags::READ | ProtFlags::WRITE,
            MapFlags::PRIVATE,
        )
    } {
        Ok(p) => p,
        Err(_) => return,
    };
    let slice = unsafe { std::slice::from_raw_parts_mut(ptr as *mut u8, size) };
    let mut counter: u8 = 0;
    for byte in slice.iter_mut() {
        counter = counter.wrapping_add(1);
        *byte = counter;
    }
    unsafe {
        munmap(ptr, size).ok();
    }
}

#[derive(Clone, Copy, Default)]
pub struct PerfConfig {
    pub cycles: bool,
    pub instructions: bool,
    pub cache_references: bool,
    pub cache_misses: bool,
    pub l1_d_cache_misses: bool,
    pub l1_i_cache_misses: bool,
    pub ll_cache_misses: bool,
    pub dtlb_load_misses: bool,
    pub dtlb_store_misses: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PerfMeasurement {
    pub cycles: u64,
    pub instructions: u64,
    pub cache_references: u64,
    pub cache_misses: u64,
    pub l1_d_cache_misses: u64,
    pub l1_i_cache_misses: u64,
    pub ll_cache_misses: u64,
    pub dtlb_load_misses: u64,
    pub dtlb_store_misses: u64,
}

impl PerfMeasurement {
    pub fn cycles_per_instruction(&self) -> f64 {
        if self.instructions == 0 {
            0.0
        } else {
            self.cycles as f64 / self.instructions as f64
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PerfStats {
    pub mean: PerfMeasurement,
    pub median: PerfMeasurement,
    pub std_dev: PerfMeasurement,
    pub min: PerfMeasurement,
    pub max: PerfMeasurement,
    pub p95: PerfMeasurement,
    pub trimmed_mean_10: PerfMeasurement,
    pub samples: usize,
}

pub struct PerfCounters {
    cycles: Option<Counter>,
    instructions: Option<Counter>,
    cache_references: Option<Counter>,
    cache_misses: Option<Counter>,
    l1_d_cache_misses: Option<Counter>,
    l1_i_cache_misses: Option<Counter>,
    ll_cache_misses: Option<Counter>,
    dtlb_load_misses: Option<Counter>,
    dtlb_store_misses: Option<Counter>,
}

impl PerfCounters {
    pub fn new(config: PerfConfig) -> Self {
        let target = (Proc::CURRENT, Cpu::ALL);
        let opts = Opts::default();

        Self {
            cycles: config
                .cycles
                .then(|| Counter::new(Hardware::CpuCycle, target, &opts).unwrap()),
            instructions: config
                .instructions
                .then(|| Counter::new(Hardware::Instr, target, &opts).unwrap()),
            cache_references: config
                .cache_references
                .then(|| Counter::new(Hardware::CacheAccess, target, &opts).unwrap()),
            cache_misses: config
                .cache_misses
                .then(|| Counter::new(Hardware::CacheMiss, target, &opts).unwrap()),
            l1_d_cache_misses: config.l1_d_cache_misses.then(|| {
                Counter::new(
                    Hardware::Cache(Type::L1d, Op::Read, OpResult::Miss),
                    target,
                    &opts,
                )
                .unwrap()
            }),
            l1_i_cache_misses: config.l1_i_cache_misses.then(|| {
                Counter::new(
                    Hardware::Cache(Type::L1i, Op::Read, OpResult::Miss),
                    target,
                    &opts,
                )
                .unwrap()
            }),
            ll_cache_misses: match config.ll_cache_misses {
                true => Counter::new(
                    Hardware::Cache(Type::Ll, Op::Read, OpResult::Miss),
                    target,
                    &opts,
                )
                .ok(),
                false => None,
            },
            dtlb_load_misses: config.dtlb_load_misses.then(|| {
                Counter::new(
                    Hardware::Cache(Type::Dtlb, Op::Read, OpResult::Miss),
                    target,
                    &opts,
                )
                .unwrap()
            }),
            dtlb_store_misses: config.dtlb_store_misses.then(|| {
                Counter::new(
                    Hardware::Cache(Type::Dtlb, Op::Write, OpResult::Miss),
                    target,
                    &opts,
                )
                .unwrap()
            }),
        }
    }

    pub fn start(&self) {
        flush_l3_cache();
        if let Some(c) = &self.cycles {
            c.enable().ok();
        }
        if let Some(c) = &self.instructions {
            c.enable().ok();
        }
        if let Some(c) = &self.cache_references {
            c.enable().ok();
        }
        if let Some(c) = &self.cache_misses {
            c.enable().ok();
        }
        if let Some(c) = &self.l1_d_cache_misses {
            c.enable().ok();
        }
        if let Some(c) = &self.l1_i_cache_misses {
            c.enable().ok();
        }
        if let Some(c) = &self.ll_cache_misses {
            c.enable().ok();
        }
        if let Some(c) = &self.dtlb_load_misses {
            c.enable().ok();
        }
        if let Some(c) = &self.dtlb_store_misses {
            c.enable().ok();
        }
    }

    pub fn stop(&self) {
        if let Some(c) = &self.cycles {
            c.disable().ok();
        }
        if let Some(c) = &self.instructions {
            c.disable().ok();
        }
        if let Some(c) = &self.cache_references {
            c.disable().ok();
        }
        if let Some(c) = &self.cache_misses {
            c.disable().ok();
        }
        if let Some(c) = &self.l1_d_cache_misses {
            c.disable().ok();
        }
        if let Some(c) = &self.l1_i_cache_misses {
            c.disable().ok();
        }
        if let Some(c) = &self.ll_cache_misses {
            c.disable().ok();
        }
        if let Some(c) = &self.dtlb_load_misses {
            c.disable().ok();
        }
        if let Some(c) = &self.dtlb_store_misses {
            c.disable().ok();
        }
    }

    pub fn read(&mut self) -> PerfMeasurement {
        PerfMeasurement {
            cycles: self
                .cycles
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            instructions: self
                .instructions
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            cache_references: self
                .cache_references
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            cache_misses: self
                .cache_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            l1_d_cache_misses: self
                .l1_d_cache_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            l1_i_cache_misses: self
                .l1_i_cache_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            ll_cache_misses: self
                .ll_cache_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            dtlb_load_misses: self
                .dtlb_load_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
            dtlb_store_misses: self
                .dtlb_store_misses
                .as_mut()
                .map(|c| c.stat().unwrap().count)
                .unwrap_or(0),
        }
    }

    pub fn clear(&mut self) {
        if let Some(c) = &mut self.cycles {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.instructions {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.cache_references {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.cache_misses {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.l1_d_cache_misses {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.l1_i_cache_misses {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.ll_cache_misses {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.dtlb_load_misses {
            c.clear_count().ok();
        }
        if let Some(c) = &mut self.dtlb_store_misses {
            c.clear_count().ok();
        }
    }
}

pub struct Benchmark<C> {
    config: C,
    perf_config: PerfConfig,
    pub iterations: usize,
    pub warmup_iterations: usize,
    _phantom: std::marker::PhantomData<C>,
}

impl<C: Clone> Benchmark<C> {
    pub fn new(config: C) -> Self {
        Self {
            config,
            perf_config: PerfConfig::default(),
            iterations: 100,
            warmup_iterations: 3,
            _phantom: std::marker::PhantomData,
        }
    }

    pub fn perf_config(mut self, perf_config: PerfConfig) -> Self {
        self.perf_config = perf_config;
        self
    }

    pub fn iterations(mut self, iterations: usize) -> Self {
        self.iterations = iterations;
        self
    }

    pub fn warmup_iterations(mut self, warmup_iterations: usize) -> Self {
        self.warmup_iterations = warmup_iterations;
        self
    }

    pub fn run_once<E: crate::experiment::Experiment<Config = C>>(&self) -> PerfMeasurement {
        let mut exp = E::prepare(self.config.clone());
        let mut counters = PerfCounters::new(self.perf_config);
        counters.clear();
        counters.start();
        exp.run();
        counters.stop();
        let result = counters.read();
        E::clean(exp);
        result
    }

    pub fn run<E: crate::experiment::Experiment<Config = C>>(&self) -> PerfStats {
        let raw = self.run_raw::<E>();
        PerfStats::from_raw(&raw)
    }

    pub fn run_raw<E: crate::experiment::Experiment<Config = C>>(&self) -> Vec<PerfMeasurement> {
        for _ in 0..self.warmup_iterations {
            self.run_once::<E>();
        }

        let mut results = Vec::with_capacity(self.iterations);
        for _ in 0..self.iterations {
            results.push(self.run_once::<E>());
        }
        results
    }
}

impl PerfStats {
    pub fn from_raw(results: &[PerfMeasurement]) -> Self {
        let n = results.len();
        if n == 0 {
            return Self::default();
        }

        let mut sorted = results.to_vec();
        sorted.sort_by_key(|m| m.cycles);

        let mean = Self::compute_mean(results);
        let median = Self::compute_percentile(&sorted, 50);
        let min = Self::compute_min(results);
        let max = Self::compute_max(results);
        let p95 = Self::compute_percentile(&sorted, 95);
        let std_dev = Self::compute_std_dev(results, &mean);
        let trimmed_mean_10 = Self::compute_trimmed_mean(&sorted, 0.1);

        Self {
            mean,
            median,
            std_dev,
            min,
            max,
            p95,
            trimmed_mean_10,
            samples: n,
        }
    }

    fn compute_mean(results: &[PerfMeasurement]) -> PerfMeasurement {
        let n = results.len() as u64;
        PerfMeasurement {
            cycles: results.iter().map(|r| r.cycles).sum::<u64>() / n,
            instructions: results.iter().map(|r| r.instructions).sum::<u64>() / n,
            cache_references: results.iter().map(|r| r.cache_references).sum::<u64>() / n,
            cache_misses: results.iter().map(|r| r.cache_misses).sum::<u64>() / n,
            l1_d_cache_misses: results.iter().map(|r| r.l1_d_cache_misses).sum::<u64>() / n,
            l1_i_cache_misses: results.iter().map(|r| r.l1_i_cache_misses).sum::<u64>() / n,
            ll_cache_misses: results.iter().map(|r| r.ll_cache_misses).sum::<u64>() / n,
            dtlb_load_misses: results.iter().map(|r| r.dtlb_load_misses).sum::<u64>() / n,
            dtlb_store_misses: results.iter().map(|r| r.dtlb_store_misses).sum::<u64>() / n,
        }
    }

    fn compute_min(results: &[PerfMeasurement]) -> PerfMeasurement {
        PerfMeasurement {
            cycles: results.iter().map(|r| r.cycles).min().unwrap(),
            instructions: results.iter().map(|r| r.instructions).min().unwrap(),
            cache_references: results.iter().map(|r| r.cache_references).min().unwrap(),
            cache_misses: results.iter().map(|r| r.cache_misses).min().unwrap(),
            l1_d_cache_misses: results.iter().map(|r| r.l1_d_cache_misses).min().unwrap(),
            l1_i_cache_misses: results.iter().map(|r| r.l1_i_cache_misses).min().unwrap(),
            ll_cache_misses: results.iter().map(|r| r.ll_cache_misses).min().unwrap(),
            dtlb_load_misses: results.iter().map(|r| r.dtlb_load_misses).min().unwrap(),
            dtlb_store_misses: results.iter().map(|r| r.dtlb_store_misses).min().unwrap(),
        }
    }

    fn compute_max(results: &[PerfMeasurement]) -> PerfMeasurement {
        PerfMeasurement {
            cycles: results.iter().map(|r| r.cycles).max().unwrap(),
            instructions: results.iter().map(|r| r.instructions).max().unwrap(),
            cache_references: results.iter().map(|r| r.cache_references).max().unwrap(),
            cache_misses: results.iter().map(|r| r.cache_misses).max().unwrap(),
            l1_d_cache_misses: results.iter().map(|r| r.l1_d_cache_misses).max().unwrap(),
            l1_i_cache_misses: results.iter().map(|r| r.l1_i_cache_misses).max().unwrap(),
            ll_cache_misses: results.iter().map(|r| r.ll_cache_misses).max().unwrap(),
            dtlb_load_misses: results.iter().map(|r| r.dtlb_load_misses).max().unwrap(),
            dtlb_store_misses: results.iter().map(|r| r.dtlb_store_misses).max().unwrap(),
        }
    }

    fn compute_percentile(sorted: &[PerfMeasurement], p: u64) -> PerfMeasurement {
        if sorted.is_empty() {
            return PerfMeasurement::default();
        }
        let idx = ((p as f64 / 100.0) * sorted.len() as f64).ceil() as usize;
        let idx = idx.min(sorted.len() - 1).max(0);
        sorted[idx].clone()
    }

    fn compute_std_dev(results: &[PerfMeasurement], mean: &PerfMeasurement) -> PerfMeasurement {
        let n = results.len() as f64;
        PerfMeasurement {
            cycles: ((results
                .iter()
                .map(|r| (r.cycles as f64 - mean.cycles as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            instructions: ((results
                .iter()
                .map(|r| (r.instructions as f64 - mean.instructions as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            cache_references: ((results
                .iter()
                .map(|r| (r.cache_references as f64 - mean.cache_references as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            cache_misses: ((results
                .iter()
                .map(|r| (r.cache_misses as f64 - mean.cache_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            l1_d_cache_misses: ((results
                .iter()
                .map(|r| (r.l1_d_cache_misses as f64 - mean.l1_d_cache_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            l1_i_cache_misses: ((results
                .iter()
                .map(|r| (r.l1_i_cache_misses as f64 - mean.l1_i_cache_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            ll_cache_misses: ((results
                .iter()
                .map(|r| (r.ll_cache_misses as f64 - mean.ll_cache_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            dtlb_load_misses: ((results
                .iter()
                .map(|r| (r.dtlb_load_misses as f64 - mean.dtlb_load_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
            dtlb_store_misses: ((results
                .iter()
                .map(|r| (r.dtlb_store_misses as f64 - mean.dtlb_store_misses as f64).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()) as u64,
        }
    }

    fn compute_trimmed_mean(sorted: &[PerfMeasurement], trim: f64) -> PerfMeasurement {
        if sorted.is_empty() {
            return PerfMeasurement::default();
        }
        let skip = ((sorted.len() as f64 * trim) as usize).max(1);
        let trimmed = &sorted[skip..sorted.len().saturating_sub(skip)];
        if trimmed.is_empty() {
            return sorted[0].clone();
        }
        Self::compute_mean(trimmed)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_trimmed_mean() {
        let sorted = vec![
            PerfMeasurement {
                cycles: 100,
                ..Default::default()
            },
            PerfMeasurement {
                cycles: 200,
                ..Default::default()
            },
            PerfMeasurement {
                cycles: 300,
                ..Default::default()
            },
            PerfMeasurement {
                cycles: 400,
                ..Default::default()
            },
            PerfMeasurement {
                cycles: 500,
                ..Default::default()
            },
        ];
        let result = PerfStats::compute_trimmed_mean(&sorted, 0.2);
        assert_eq!(result.cycles, 300);
    }
}
