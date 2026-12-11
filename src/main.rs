use std::env;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

// Holds the result of running a target program one time.
struct RunResult {
    status: String,    // "OK", "TIMEOUT", "CRASH", or "ERROR"
    detail: String,    // Short explanation of what happened
    exit_code: i32,    // Exit number (-1 if killed)
    time_us: u128,     // Time taken in microseconds
}

// Runs `target` once, sends `input` to stdin, and kills it if it passes `timeout_ms`.
fn run_once(target: &str, input: &[u8], timeout_ms: u64) -> Result<RunResult, String> {
    let start = Instant::now();

    let mut child = Command::new(target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start '{}': {}", target, e))?;

    // Send input bytes to the target program
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }

    // Wait for the program to finish, or kill it on timeout
    let timeout = Duration::from_millis(timeout_ms);
    let mut finished = false;
    while start.elapsed() < timeout {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            finished = true;
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }

    let time_us = start.elapsed().as_micros();

    if !finished {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(RunResult {
            status: "TIMEOUT".to_string(),
            detail: format!("Killed after {} ms", timeout_ms),
            exit_code: -1,
            time_us,
        });
    }

    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let code = output.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let (status, detail) = classify_outcome(code, &stderr);

    Ok(RunResult { status, detail, exit_code: code, time_us })
}

// Decides if a run was OK, a Crash, or an Error using exit code and stderr.
fn classify_outcome(code: i32, stderr: &str) -> (String, String) {
    if stderr.contains("ERROR: AddressSanitizer") {
        return ("CRASH".to_string(), "AddressSanitizer memory error".to_string());
    }
    if stderr.contains("runtime error:") {
        return ("CRASH".to_string(), "UndefinedBehaviorSanitizer error".to_string());
    }
    if stderr.contains("panicked at") {
        return ("CRASH".to_string(), "Rust Panic".to_string());
    }
    if code == 0 {
        return ("OK".to_string(), "Clean exit".to_string());
    }

    let ucode = code as u32;
    if ucode == 0xC000_0005 {
        return ("CRASH".to_string(), "Access Violation (0xC0000005)".to_string());
    }
    if ucode == 0xC000_0094 {
        return ("CRASH".to_string(), "Divide by Zero (0xC0000094)".to_string());
    }
    if ucode == 0xC000_00FD {
        return ("CRASH".to_string(), "Stack Overflow (0xC00000FD)".to_string());
    }

    ("ERROR".to_string(), format!("Non-zero exit ({})", code))
}

// Counts outliers using Tukey's IQR rule: outside [Q1 - 1.5*IQR, Q3 + 1.5*IQR].
fn count_iqr_outliers(sorted: &[f64]) -> usize {
    if sorted.len() < 4 {
        return 0;
    }
    let q1 = sorted[sorted.len() / 4];
    let q3 = sorted[(sorted.len() * 3) / 4];
    let iqr = q3 - q1;
    let low = q1 - 1.5 * iqr;
    let high = q3 + 1.5 * iqr;

    let mut count = 0;
    for &x in sorted {
        if x < low || x > high {
            count += 1;
        }
    }
    count
}

// Benchmark mode: 2 warmup runs + N timed runs -> stats + report.json.
fn cmd_bench(target: &str, iters: usize, input: &[u8]) -> Result<(), String> {
    for _ in 0..2 {
        run_once(target, input, 2000)?;
    }

    let mut times = Vec::new();
    let mut failures = 0;
    for _ in 0..iters {
        let res = run_once(target, input, 2000)?;
        if res.status != "OK" {
            failures += 1;
        }
        times.push(res.time_us as f64);
    }

    times.sort_by(|a, b| a.total_cmp(b));
    let min = times[0];
    let max = times[times.len() - 1];
    let median = times[times.len() / 2];

    let mut sum = 0.0;
    for &t in &times {
        sum += t;
    }
    let mean = sum / (times.len() as f64);
    let outliers = count_iqr_outliers(&times);
    let ops_sec = if mean > 0.0 { 1_000_000.0 / mean } else { 0.0 };

    println!("=== BENCHMARK REPORT ===");
    println!("Target     : {}", target);
    println!("Samples    : {} (outliers: {}, failures: {})", iters, outliers, failures);
    println!("Min / Max  : {:.1} us / {:.1} us", min, max);
    println!("Mean       : {:.1} us", mean);
    println!("Median     : {:.1} us", median);
    println!("Throughput : {:.1} runs/sec", ops_sec);

    let json = format!(
        "{{\"mode\":\"bench\",\"samples\":{},\"mean_us\":{:.2},\"median_us\":{:.2},\"min_us\":{:.2},\"max_us\":{:.2},\"outliers\":{},\"ops_sec\":{:.2}}}\n",
        iters, mean, median, min, max, outliers, ops_sec
    );
    let _ = fs::write("report.json", json);
    Ok(())
}

// Simple random number generator (xorshift64).
fn next_rand(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

// Randomly mutates `buf` (bit flip, replace byte, insert byte, or delete byte).
fn mutate(buf: &mut Vec<u8>, rng: &mut u64) {
    if buf.is_empty() {
        buf.push((next_rand(rng) % 256) as u8);
        return;
    }
    let idx = (next_rand(rng) as usize) % buf.len();
    let choice = next_rand(rng) % 4;
    if choice == 0 {
        buf[idx] ^= 1 << (next_rand(rng) % 8);
    } else if choice == 1 {
        buf[idx] = (next_rand(rng) % 256) as u8;
    } else if choice == 2 {
        buf.insert(idx, (next_rand(rng) % 256) as u8);
    } else if buf.len() > 1 {
        buf.remove(idx);
    }
}

// Removes bytes one by one as long as the smaller input still crashes.
fn minimize_crash(target: &str, input: &[u8], timeout_ms: u64) -> Vec<u8> {
    let mut best = input.to_vec();
    let mut i = 0;
    while i < best.len() && best.len() > 1 {
        let mut shorter = best.clone();
        shorter.remove(i);
        if let Ok(res) = run_once(target, &shorter, timeout_ms) {
            if res.status == "CRASH" {
                best = shorter;
                continue;
            }
        }
        i += 1;
    }
    best
}

// Fuzz mode: mutates `seed_str` repeatedly to find crashes and timeouts.
fn cmd_fuzz(target: &str, iters: usize, seed_str: &str, timeout_ms: u64) -> Result<(), String> {
    let _ = fs::create_dir_all("crashes");
    let mut rng: u64 = 0x1234_5678_9ABC_DEF0;
    let mut crashes = 0;
    let mut hangs = 0;

    for i in 0..iters {
        let mut candidate = seed_str.as_bytes().to_vec();
        let steps = (next_rand(&mut rng) % 2) + 1;
        for _ in 0..steps {
            mutate(&mut candidate, &mut rng);
        }

        let res = run_once(target, &candidate, timeout_ms)?;
        if res.status == "TIMEOUT" {
            hangs += 1;
        } else if res.status == "CRASH" {
            crashes += 1;
            let mini = minimize_crash(target, &candidate, timeout_ms);
            let path = format!("crashes/crash_{}.bin", crashes);
            let _ = fs::write(&path, &mini);
            println!("[Iter {}] CRASH ({}) | {} -> {} bytes -> {}", i + 1, res.detail, candidate.len(), mini.len(), path);
        }
    }

    println!("=== FUZZ REPORT ===");
    println!("Target     : {}", target);
    println!("Iterations : {}", iters);
    println!("Crashes    : {}", crashes);
    println!("Timeouts   : {}", hangs);

    let json = format!("{{\"mode\":\"fuzz\",\"iterations\":{},\"crashes\":{},\"timeouts\":{}}}\n", iters, crashes, hangs);
    let _ = fs::write("report.json", json);
    Ok(())
}

// Sanitizer mode: runs one input and prints the crash/sanitizer result.
fn cmd_san(target: &str, input: &[u8], timeout_ms: u64) -> Result<(), String> {
    let res = run_once(target, input, timeout_ms)?;
    println!("=== SANITIZER / CRASH REPORT ===");
    println!("Target     : {}", target);
    println!("Status     : {}", res.status);
    println!("Detail     : {}", res.detail);
    println!("Exit Code  : {}", res.exit_code);
    println!("Time       : {} us", res.time_us);

    let json = format!("{{\"mode\":\"san\",\"status\":\"{}\",\"detail\":\"{}\",\"time_us\":{}}}\n", res.status, res.detail, res.time_us);
    let _ = fs::write("report.json", json);
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        println!("Usage: harness <bench|fuzz|san> <target.exe> ...");
        std::process::exit(1);
    }

    let cmd = args[1].as_str();
    let target = &args[2];

    let result = if cmd == "bench" {
        let iters = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20);
        let input = args.get(4).map(|s| s.as_bytes()).unwrap_or(b"B12345");
        cmd_bench(target, iters, input)
    } else if cmd == "fuzz" {
        let iters = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(250);
        let seed = args.get(4).map(|s| s.as_str()).unwrap_or("FUZ[");
        let timeout = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(200);
        cmd_fuzz(target, iters, seed, timeout)
    } else if cmd == "san" {
        let input = args.get(3).map(|s| s.as_bytes()).unwrap_or(b"FUZZ");
        let timeout = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(500);
        cmd_san(target, input, timeout)
    } else {
        Err(format!("Unknown command: {}", cmd))
    };

    if let Err(e) = result {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_crash_and_sanitizer() {
        assert_eq!(classify_outcome(0, ""), ("OK".to_string(), "Clean exit".to_string()));
        assert_eq!(
            classify_outcome(1, "ERROR: AddressSanitizer: heap-buffer-overflow"),
            ("CRASH".to_string(), "AddressSanitizer memory error".to_string())
        );
        assert_eq!(
            classify_outcome(0xC000_0005u32 as i32, ""),
            ("CRASH".to_string(), "Access Violation (0xC0000005)".to_string())
        );
    }

    #[test]
    fn test_iqr_outliers() {
        assert_eq!(count_iqr_outliers(&[10.0, 11.0, 12.0, 12.0, 13.0, 14.0, 100.0]), 1);
    }

    #[test]
    fn test_mutate_deterministic() {
        let (mut a, mut b) = (b"HELLO".to_vec(), b"HELLO".to_vec());
        let (mut r1, mut r2) = (42u64, 42u64);
        mutate(&mut a, &mut r1);
        mutate(&mut b, &mut r2);
        assert_eq!(a, b);
    }

    #[test]
    fn test_run_once_ok_crash_and_timeout() {
        let demo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("debug").join("demo_target.exe");
        let target = demo.to_str().unwrap();
        assert_eq!(run_once(target, b"B123", 1000).unwrap().status, "OK");
        assert_eq!(run_once(target, b"FUZZ", 1000).unwrap().status, "CRASH");
        assert_eq!(run_once(target, b"HANG", 100).unwrap().status, "TIMEOUT");
    }
}
