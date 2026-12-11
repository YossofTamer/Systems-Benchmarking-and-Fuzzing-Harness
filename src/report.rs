use std::fs;

use crate::bench::BenchReport;
use crate::fuzz::{FuzzReport, ALL_MUTATORS};
use crate::sanitizer::SanitizerFinding;

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub fn write_bench_markdown(r: &BenchReport, path: &str) -> Result<(), String> {
    let md = format!(
        "# Benchmark Report: `{}`\n\n\
         | Metric | Value |\n\
         |---|---|\n\
         | Samples | {} (outliers: {}) |\n\
         | Failures | {} |\n\
         | Min / Max | {:.2} us / {:.2} us |\n\
         | Mean +- StdDev | {:.2} +- {:.2} us |\n\
         | Median (p50) | {:.2} us |\n\
         | p95 / p99 | {:.2} us / {:.2} us |\n\
         | IQR (Q1..Q3) | {:.2} us ({:.2}..{:.2}) |\n\
         | Throughput | {:.2} runs/sec |\n\
         | Avg CPU (user / kernel) | {:.2} us / {:.2} us |\n\
         | Peak Memory | {} KB |\n",
        r.target,
        r.stats.count,
        r.stats.outliers,
        r.failures,
        r.stats.min_us,
        r.stats.max_us,
        r.stats.mean_us,
        r.stats.std_dev_us,
        r.stats.median_us,
        r.stats.p95_us,
        r.stats.p99_us,
        r.stats.iqr_us,
        r.stats.q1_us,
        r.stats.q3_us,
        r.stats.throughput_ops_per_sec,
        r.avg_cpu_user_us,
        r.avg_cpu_kernel_us,
        r.max_peak_memory_kb
    );
    fs::write(path, md).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

pub fn write_fuzz_markdown(r: &FuzzReport, path: &str) -> Result<(), String> {
    let mut md = format!(
        "# Fuzzing Report: `{}`\n\n\
         - **Iterations:** {}\n\
         - **Unique Behaviors:** {}\n\
         - **Unique Crashes:** {}\n\
         - **Timeouts (Hangs):** {}\n\n\
         ## Crashes\n\n",
        r.target,
        r.iterations,
        r.unique_behaviors,
        r.crashes.len(),
        r.hangs
    );

    if r.crashes.is_empty() {
        md.push_str("_No crashes discovered in this run._\n\n");
    } else {
        md.push_str("| # | Signature | Raw Bytes | Minimized Bytes | Reproducer |\n|---|---|---|---|---|\n");
        for (i, c) in r.crashes.iter().enumerate() {
            md.push_str(&format!(
                "| {} | {} | {} | {} | `{}` |\n",
                i + 1,
                c.signature,
                c.raw_len,
                c.minimized_len,
                c.file_path
            ));
        }
        md.push('\n');
    }

    md.push_str("## UCB1 Mutator Statistics\n\n| Mutator | Pulls | Total Reward | Avg Reward |\n|---|---|---|---|\n");
    for (i, m) in ALL_MUTATORS.iter().enumerate() {
        let pulls = r.scheduler.pulls[i];
        let avg = if pulls > 0 {
            r.scheduler.rewards[i] / pulls as f64
        } else {
            0.0
        };
        md.push_str(&format!(
            "| `{}` | {} | {:.1} | {:.3} |\n",
            m.name(),
            pulls,
            r.scheduler.rewards[i],
            avg
        ));
    }

    fs::write(path, md).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

pub fn write_fuzz_json(r: &FuzzReport, path: &str) -> Result<(), String> {
    let crashes_json = r
        .crashes
        .iter()
        .map(|c| {
            format!(
                "{{\"signature\": \"{}\", \"raw_len\": {}, \"minimized_len\": {}, \"file_path\": \"{}\"}}",
                escape_json(&c.signature),
                c.raw_len,
                c.minimized_len,
                escape_json(&c.file_path)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");

    let json = format!(
        "{{\n\
         \x20 \"target\": \"{}\",\n\
         \x20 \"iterations\": {},\n\
         \x20 \"unique_behaviors\": {},\n\
         \x20 \"hangs\": {},\n\
         \x20 \"crashes\": [{}]\n\
         }}\n",
        escape_json(&r.target),
        r.iterations,
        r.unique_behaviors,
        r.hangs,
        crashes_json
    );
    fs::write(path, json).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

pub fn write_san_markdown(target: &str, f: &SanitizerFinding, path: &str) -> Result<(), String> {
    let md = format!(
        "# Sanitizer & Crash Report: `{}`\n\n\
         | Field | Value |\n\
         |---|---|\n\
         | Detector | {} |\n\
         | Bug Type | `{}` |\n\
         | Summary | {} |\n\
         | Exit Code | `{:?}` |\n\
         | Wall Time | {} us |\n\
         | Peak Memory | {} KB |\n",
        target, f.tool, f.bug_type, f.summary, f.exit_code, f.wall_time_us, f.peak_memory_kb
    );
    fs::write(path, md).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

pub fn write_san_json(target: &str, f: &SanitizerFinding, path: &str) -> Result<(), String> {
    let exit_str = match f.exit_code {
        Some(c) => c.to_string(),
        None => "null".to_string(),
    };
    let json = format!(
        "{{\n\
         \x20 \"target\": \"{}\",\n\
         \x20 \"tool\": \"{}\",\n\
         \x20 \"bug_type\": \"{}\",\n\
         \x20 \"summary\": \"{}\",\n\
         \x20 \"exit_code\": {},\n\
         \x20 \"wall_time_us\": {},\n\
         \x20 \"peak_memory_kb\": {}\n\
         }}\n",
        escape_json(target),
        escape_json(&f.tool),
        escape_json(&f.bug_type),
        escape_json(&f.summary),
        exit_str,
        f.wall_time_us,
        f.peak_memory_kb
    );
    fs::write(path, json).map_err(|e| format!("Failed to write '{}': {}", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_write_san_reports() {
        let finding = SanitizerFinding {
            tool: "AddressSanitizer".to_string(),
            bug_type: "heap-buffer-overflow".to_string(),
            summary: "ERROR: AddressSanitizer: heap-buffer-overflow".to_string(),
            exit_code: Some(1),
            wall_time_us: 1200,
            peak_memory_kb: 4096,
        };
        let md_path = std::env::temp_dir().join("harness_san_test.md");
        let json_path = std::env::temp_dir().join("harness_san_test.json");

        write_san_markdown("asan_demo.exe", &finding, md_path.to_str().unwrap()).unwrap();
        write_san_json("asan_demo.exe", &finding, json_path.to_str().unwrap()).unwrap();

        let md = fs::read_to_string(&md_path).unwrap();
        let js = fs::read_to_string(&json_path).unwrap();
        assert!(md.contains("heap-buffer-overflow"));
        assert!(js.contains("\"bug_type\": \"heap-buffer-overflow\""));

        let _ = fs::remove_file(md_path);
        let _ = fs::remove_file(json_path);
    }
}
