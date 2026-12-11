use std::fs;
use std::time::Duration;

use crate::runner::{run_target, RunStatus};
use crate::stats::{compute_stats, welch_t_test, BenchStats, ComparisonVerdict};

pub struct BenchConfig {
    pub target: String,
    pub target_args: Vec<String>,
    pub stdin_data: Vec<u8>,
    pub warmup: usize,
    pub iterations: usize,
    pub timeout_ms: u64,
    pub out_json: Option<String>,
}

pub struct BenchReport {
    pub target: String,
    pub stats: BenchStats,
    pub avg_cpu_user_us: f64,
    pub avg_cpu_kernel_us: f64,
    pub max_peak_memory_kb: u64,
    pub failures: usize,
    pub samples_us: Vec<f64>,
}

pub fn run_benchmark(cfg: &BenchConfig) -> Result<BenchReport, String> {
    let timeout = Duration::from_millis(cfg.timeout_ms);

    // Warmup phase (discarded so OS cache & CPU frequency settle)
    for _ in 0..cfg.warmup {
        let _ = run_target(&cfg.target, &cfg.target_args, &cfg.stdin_data, timeout)?;
    }

    let mut samples_us = Vec::with_capacity(cfg.iterations);
    let mut cpu_user_sum: u64 = 0;
    let mut cpu_kernel_sum: u64 = 0;
    let mut max_peak_memory_kb: u64 = 0;
    let mut failures: usize = 0;

    for _ in 0..cfg.iterations {
        let res = run_target(&cfg.target, &cfg.target_args, &cfg.stdin_data, timeout)?;
        samples_us.push(res.wall_time.as_secs_f64() * 1_000_000.0);
        cpu_user_sum += res.cpu_user_us;
        cpu_kernel_sum += res.cpu_kernel_us;
        if res.peak_memory_kb > max_peak_memory_kb {
            max_peak_memory_kb = res.peak_memory_kb;
        }
        if res.status != RunStatus::Success {
            failures += 1;
        }
    }

    let stats = compute_stats(&samples_us)
        .ok_or_else(|| "No samples collected (iterations must be > 0)".to_string())?;
    let n = cfg.iterations as f64;

    Ok(BenchReport {
        target: cfg.target.clone(),
        stats,
        avg_cpu_user_us: cpu_user_sum as f64 / n,
        avg_cpu_kernel_us: cpu_kernel_sum as f64 / n,
        max_peak_memory_kb,
        failures,
        samples_us,
    })
}

pub fn print_bench_report(r: &BenchReport) {
    println!("=== Benchmark Report: {} ===", r.target);
    println!("Samples        : {} (outliers: {})", r.stats.count, r.stats.outliers);
    println!("Failures       : {}", r.failures);
    println!("Min / Max (us) : {:.2} / {:.2}", r.stats.min_us, r.stats.max_us);
    println!("Mean +- StdDev : {:.2} +- {:.2} us", r.stats.mean_us, r.stats.std_dev_us);
    println!(
        "Median / p95 / p99 : {:.2} / {:.2} / {:.2} us",
        r.stats.median_us, r.stats.p95_us, r.stats.p99_us
    );
    println!("Throughput     : {:.2} runs/sec", r.stats.throughput_ops_per_sec);
    println!(
        "Avg CPU (u/k)  : {:.2} / {:.2} us",
        r.avg_cpu_user_us, r.avg_cpu_kernel_us
    );
    println!("Peak Memory    : {} KB", r.max_peak_memory_kb);
}

pub fn save_bench_json(r: &BenchReport, path: &str) -> Result<(), String> {
    let samples_str = r
        .samples_us
        .iter()
        .map(|v| format!("{:.3}", v))
        .collect::<Vec<_>>()
        .join(", ");

    let escaped_target = r.target.replace('\\', "\\\\").replace('"', "\\\"");
    let json = format!(
        "{{\n\
         \x20 \"target\": \"{}\",\n\
         \x20 \"count\": {},\n\
         \x20 \"mean_us\": {:.3},\n\
         \x20 \"median_us\": {:.3},\n\
         \x20 \"p95_us\": {:.3},\n\
         \x20 \"p99_us\": {:.3},\n\
         \x20 \"std_dev_us\": {:.3},\n\
         \x20 \"outliers\": {},\n\
         \x20 \"peak_memory_kb\": {},\n\
         \x20 \"failures\": {},\n\
         \x20 \"samples_us\": [{}]\n\
         }}\n",
        escaped_target,
        r.stats.count,
        r.stats.mean_us,
        r.stats.median_us,
        r.stats.p95_us,
        r.stats.p99_us,
        r.stats.std_dev_us,
        r.stats.outliers,
        r.max_peak_memory_kb,
        r.failures,
        samples_str
    );

    fs::write(path, json).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

/// Extract the `"samples_us": [...]` array from a saved benchmark JSON file.
pub fn load_samples_from_json(path: &str) -> Result<Vec<f64>, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("Failed to read '{}': {}", path, e))?;
    let key_idx = content
        .find("\"samples_us\"")
        .ok_or_else(|| format!("Missing \"samples_us\" in '{}'", path))?;
    let after_key = &content[key_idx..];
    let open_bracket = after_key
        .find('[')
        .ok_or_else(|| format!("Malformed \"samples_us\" in '{}'", path))?;
    let close_bracket = after_key[open_bracket..]
        .find(']')
        .ok_or_else(|| format!("Unclosed \"samples_us\" array in '{}'", path))?;

    let inner = &after_key[open_bracket + 1..open_bracket + close_bracket];
    let mut samples = Vec::new();
    for tok in inner.split(',') {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            let val: f64 = trimmed
                .parse()
                .map_err(|e| format!("Invalid sample '{}': {}", trimmed, e))?;
            samples.push(val);
        }
    }
    Ok(samples)
}

pub fn run_compare(path_a: &str, path_b: &str) -> Result<(), String> {
    let a = load_samples_from_json(path_a)?;
    let b = load_samples_from_json(path_b)?;
    let res = welch_t_test(&a, &b, 0.05)
        .ok_or_else(|| "Need at least 2 samples in each file to run Welch's t-test".to_string())?;

    let verdict_str = match res.verdict {
        ComparisonVerdict::SignificantRegression => "SIGNIFICANT REGRESSION (slower)",
        ComparisonVerdict::SignificantImprovement => "SIGNIFICANT IMPROVEMENT (faster)",
        ComparisonVerdict::NoSignificantChange => "NO SIGNIFICANT CHANGE (noise)",
    };

    println!("=== Welch's t-test Comparison ===");
    println!("Baseline ({}) : mean = {:.2} us (n={})", path_a, res.mean_a, a.len());
    println!("Current  ({}) : mean = {:.2} us (n={})", path_b, res.mean_b, b.len());
    println!("Delta          : {:+.2}%", res.pct_change);
    println!("t-statistic    : {:.4} (df = {:.2})", res.t_stat, res.df);
    println!("p-value        : {:.6}", res.p_value);
    println!("Verdict (a=0.05): {}", verdict_str);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_json_roundtrip_samples() {
        let r = BenchReport {
            target: "demo_target.exe".to_string(),
            stats: compute_stats(&[100.0, 105.0, 110.0]).unwrap(),
            avg_cpu_user_us: 10.0,
            avg_cpu_kernel_us: 5.0,
            max_peak_memory_kb: 2048,
            failures: 0,
            samples_us: vec![100.0, 105.0, 110.0],
        };
        let tmp = std::env::temp_dir().join("harness_bench_test.json");
        let tmp_str = tmp.to_str().unwrap();
        save_bench_json(&r, tmp_str).unwrap();
        let loaded = load_samples_from_json(tmp_str).unwrap();
        assert_eq!(loaded, vec![100.0, 105.0, 110.0]);
        let _ = fs::remove_file(tmp);
    }
}
