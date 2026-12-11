use std::fs;
use std::time::Duration;

use crate::runner::{run_target, RunResult, RunStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizerFinding {
    pub tool: String,
    pub bug_type: String,
    pub summary: String,
    pub exit_code: Option<i32>,
    pub wall_time_us: u64,
    pub peak_memory_kb: u64,
}

/// Parse ASan / UBSan / Rust panic / Win32 NTSTATUS diagnostics from a `RunResult`.
pub fn analyze_run(res: &RunResult) -> SanitizerFinding {
    let stderr_str = String::from_utf8_lossy(&res.stderr);
    let wall_time_us = res.wall_time.as_micros() as u64;

    // 1. Check for AddressSanitizer diagnostics
    for line in stderr_str.lines() {
        if let Some(pos) = line.find("ERROR: AddressSanitizer:") {
            let after = line[pos + "ERROR: AddressSanitizer:".len()..].trim();
            let bug_type = after
                .split_whitespace()
                .next()
                .unwrap_or("asan-error")
                .to_string();
            return SanitizerFinding {
                tool: "AddressSanitizer".to_string(),
                bug_type,
                summary: line.trim().to_string(),
                exit_code: res.exit_code,
                wall_time_us,
                peak_memory_kb: res.peak_memory_kb,
            };
        }
    }

    // 2. Check for UndefinedBehaviorSanitizer diagnostics
    for line in stderr_str.lines() {
        if line.contains("runtime error:") {
            return SanitizerFinding {
                tool: "UndefinedBehaviorSanitizer".to_string(),
                bug_type: "undefined-behavior".to_string(),
                summary: line.trim().to_string(),
                exit_code: res.exit_code,
                wall_time_us,
                peak_memory_kb: res.peak_memory_kb,
            };
        }
    }

    // 3. Check for Rust panic
    for line in stderr_str.lines() {
        if line.contains("panicked at") {
            return SanitizerFinding {
                tool: "RustRuntime".to_string(),
                bug_type: "panic".to_string(),
                summary: line.trim().to_string(),
                exit_code: res.exit_code,
                wall_time_us,
                peak_memory_kb: res.peak_memory_kb,
            };
        }
    }

    // 4. Fallback to Win32 RunStatus
    match &res.status {
        RunStatus::Success => SanitizerFinding {
            tool: "Win32Runner".to_string(),
            bug_type: "none".to_string(),
            summary: "Target exited cleanly with no sanitizer or crash findings.".to_string(),
            exit_code: res.exit_code,
            wall_time_us,
            peak_memory_kb: res.peak_memory_kb,
        },
        RunStatus::Timeout => SanitizerFinding {
            tool: "Win32JobObject".to_string(),
            bug_type: "timeout".to_string(),
            summary: "Target exceeded timeout and was terminated via Job Object.".to_string(),
            exit_code: None,
            wall_time_us,
            peak_memory_kb: res.peak_memory_kb,
        },
        RunStatus::Crash(sig) => SanitizerFinding {
            tool: "Win32Exception".to_string(),
            bug_type: "crash".to_string(),
            summary: sig.clone(),
            exit_code: res.exit_code,
            wall_time_us,
            peak_memory_kb: res.peak_memory_kb,
        },
        RunStatus::NonZeroExit(code) => SanitizerFinding {
            tool: "Win32Runner".to_string(),
            bug_type: "non-zero-exit".to_string(),
            summary: format!("Target exited with non-zero code {}", code),
            exit_code: res.exit_code,
            wall_time_us,
            peak_memory_kb: res.peak_memory_kb,
        },
    }
}

pub struct SanConfig {
    pub target: String,
    pub target_args: Vec<String>,
    pub stdin_data: Vec<u8>,
    pub timeout_ms: u64,
    pub report_md: Option<String>,
    pub report_json: Option<String>,
}

pub fn load_input_bytes(input_str: Option<&str>, file_path: Option<&str>) -> Result<Vec<u8>, String> {
    if let Some(path) = file_path {
        fs::read(path).map_err(|e| format!("Failed to read input file '{}': {}", path, e))
    } else if let Some(s) = input_str {
        Ok(s.as_bytes().to_vec())
    } else {
        Ok(Vec::new())
    }
}

pub fn run_san(cfg: &SanConfig) -> Result<SanitizerFinding, String> {
    let res = run_target(
        &cfg.target,
        &cfg.target_args,
        &cfg.stdin_data,
        Duration::from_millis(cfg.timeout_ms),
    )?;
    Ok(analyze_run(&res))
}

pub fn print_san_finding(target: &str, f: &SanitizerFinding) {
    println!("=== Sanitizer / Crash Analysis: {} ===", target);
    println!("Detector     : {}", f.tool);
    println!("Bug Type     : {}", f.bug_type);
    println!("Summary      : {}", f.summary);
    println!("Exit Code    : {:?}", f.exit_code);
    println!("Wall Time    : {} us", f.wall_time_us);
    println!("Peak Memory  : {} KB", f.peak_memory_kb);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_result(status: RunStatus, exit_code: Option<i32>, stderr: &[u8]) -> RunResult {
        RunResult {
            status,
            exit_code,
            wall_time: Duration::from_micros(500),
            cpu_user_us: 100,
            cpu_kernel_us: 50,
            peak_memory_kb: 1024,
            stdout: Vec::new(),
            stderr: stderr.to_vec(),
        }
    }

    #[test]
    fn test_parse_asan_heap_overflow() {
        let log = b"=================================================================\n\
                    ==1234==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x1234\n\
                    WRITE of size 4 at 0x1234 thread T0\n";
        let res = mock_result(RunStatus::Crash("AddressSanitizer".into()), Some(1), log);
        let finding = analyze_run(&res);
        assert_eq!(finding.tool, "AddressSanitizer");
        assert_eq!(finding.bug_type, "heap-buffer-overflow");
    }

    #[test]
    fn test_parse_ubsan_and_rust_panic() {
        let ubsan_log = b"demo.c:12:5: runtime error: signed integer overflow: 2147483647 + 1\n";
        let f1 = analyze_run(&mock_result(RunStatus::NonZeroExit(1), Some(1), ubsan_log));
        assert_eq!(f1.tool, "UndefinedBehaviorSanitizer");
        assert_eq!(f1.bug_type, "undefined-behavior");

        let panic_log = b"thread 'main' panicked at src/bin/demo_target.rs:27:9:\nTriggered!\n";
        let f2 = analyze_run(&mock_result(RunStatus::Crash("Rust Panic".into()), Some(101), panic_log));
        assert_eq!(f2.tool, "RustRuntime");
        assert_eq!(f2.bug_type, "panic");
    }
}
