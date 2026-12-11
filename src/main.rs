use std::env;
use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Holds the result of running the target program one time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RunResult {
    status: String,         // "OK", "TIMEOUT", "CRASH", or "ERROR"
    detail: String,         // Short reason (e.g. "Rust Panic", "Access Violation")
    exit_code: Option<i32>, // Exit number from Windows (None if killed)
    time_us: u128,          // How many microseconds it took
}

/// Starts `target` once, sends `input` to it, and kills it if it takes longer than `timeout_ms`.
fn run_once(target: &str, input: &[u8], timeout_ms: u64) -> Result<RunResult, String> {
    let start = Instant::now(); // Start the stopwatch

    // Launch the target .exe with stdin/stdout/stderr pipes connected to us
    let mut child = Command::new(target)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start '{}': {}", target, e))?;

    // Send our input bytes into the target's stdin, then close stdin
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }

    // Keep checking if the target finished; if it exceeds timeout_ms, kill it
    let timeout = Duration::from_millis(timeout_ms);
    let mut timed_out = false;
    let exit_status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st), // Finished normally or crashed
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill(); // Force-stop the hung program
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(1)); // Wait 1ms before checking again
            }
            Err(e) => return Err(format!("Wait error: {}", e)),
        }
    };

    let time_us = start.elapsed().as_micros(); // Stop the stopwatch
    if timed_out {
        return Ok(RunResult {
            status: "TIMEOUT".into(),
            detail: format!("Killed after {} ms", timeout_ms),
            exit_code: None,
            time_us,
        });
    }

    // Read any error messages printed by the target and classify the result
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let code = exit_status.and_then(|s| s.code());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let (status, detail) = classify_outcome(code, &stderr);

    Ok(RunResult {
        status,
        detail,
        exit_code: code,
        time_us,
    })
}

/// Looks at the exit code and stderr text to decide if the run succeeded or crashed.
fn classify_outcome(code: Option<i32>, stderr: &str) -> (String, String) {
    // First check stderr for sanitizer or panic error messages
    if stderr.contains("ERROR: AddressSanitizer") {
        return ("CRASH".into(), "AddressSanitizer memory error".into());
    }
    if stderr.contains("runtime error:") {
        return ("CRASH".into(), "UndefinedBehaviorSanitizer error".into());
    }
    if stderr.contains("panicked at") {
        return ("CRASH".into(), "Rust Panic".into());
    }
    // Otherwise check the Windows exit code (0 = OK, 0xC000... = Windows crash)
    match code {
        Some(0) => ("OK".into(), "Clean exit".into()),
        Some(c) if c as u32 == 0xC000_0005 => ("CRASH".into(), "Access Violation (0xC0000005)".into()),
        Some(c) if c as u32 == 0xC000_0094 => ("CRASH".into(), "Divide by Zero (0xC0000094)".into()),
        Some(c) if c as u32 == 0xC000_00FD => ("CRASH".into(), "Stack Overflow (0xC00000FD)".into()),
        Some(c) => ("ERROR".into(), format!("Non-zero exit ({})", c)),
        None => ("CRASH".into(), "Terminated by signal".into()),
    }
}

/// Count Tukey IQR outliers: values outside [Q1 - 1.5*IQR, Q3 + 1.5*IQR].
fn count_iqr_outliers(sorted: &[f64]) -> usize {
    if sorted.len() < 4 {
        return 0;
    }
    let q1 = sorted[sorted.len() / 4];
    let q3 = sorted[(sorted.len() * 3) / 4];
    let iqr = q3 - q1;
    let low = q1 - 1.5 * iqr;
    let high = q3 + 1.5 * iqr;
    sorted.iter().filter(|&&x| x < low || x > high).count()
}

/// Benchmark mode: warmup + N runs -> min, mean, median, max, outliers, and report.json.
fn cmd_bench(target: &str, iters: usize, input: &[u8]) -> Result<(), String> {
    for _ in 0..2 {
        let _ = run_once(target, input, 2000)?;
    }
    let mut times = Vec::with_capacity(iters);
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
    let mean = times.iter().sum::<f64>() / times.len() as f64;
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

/// Simple deterministic PRNG (xorshift64).
fn next_rand(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// Mutate a byte vector in one of 4 simple ways.
fn mutate(buf: &mut Vec<u8>, rng: &mut u64) {
    if buf.is_empty() {
        buf.push((next_rand(rng) & 0xFF) as u8);
        return;
    }
    match next_rand(rng) % 4 {
        0 => {
            let i = (next_rand(rng) as usize) % buf.len();
            buf[i] ^= 1 << (next_rand(rng) % 8); // Bit flip
        }
        1 => {
            let i = (next_rand(rng) as usize) % buf.len();
            buf[i] = (next_rand(rng) & 0xFF) as u8; // Random byte
        }
        2 => {
            let i = (next_rand(rng) as usize) % (buf.len() + 1);
            buf.insert(i, (next_rand(rng) & 0xFF) as u8); // Insert byte
        }
        _ => {
            if buf.len() > 1 {
                let i = (next_rand(rng) as usize) % buf.len();
                buf.remove(i); // Delete byte
            }
        }
    }
}

/// Greedy input minimizer: removes bytes one by one while the target still crashes.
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

/// Fuzz mode: mutate seeds, detect crashes/hangs, minimize crashes, save to crashes/.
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
            println!(
                "[Iter {}] CRASH ({}) | shrunk {} -> {} bytes -> {}",
                i + 1,
                res.detail,
                candidate.len(),
                mini.len(),
                path
            );
        }
    }

    println!("=== FUZZ REPORT ===");
    println!("Target     : {}", target);
    println!("Iterations : {}", iters);
    println!("Crashes    : {}", crashes);
    println!("Timeouts   : {}", hangs);

    let json = format!(
        "{{\"mode\":\"fuzz\",\"iterations\":{},\"crashes\":{},\"timeouts\":{}}}\n",
        iters, crashes, hangs
    );
    let _ = fs::write("report.json", json);
    Ok(())
}

/// Sanitizer / single-run check mode.
fn cmd_san(target: &str, input: &[u8], timeout_ms: u64) -> Result<(), String> {
    let res = run_once(target, input, timeout_ms)?;
    println!("=== SANITIZER / CRASH REPORT ===");
    println!("Target     : {}", target);
    println!("Status     : {}", res.status);
    println!("Detail     : {}", res.detail);
    println!("Exit Code  : {:?}", res.exit_code);
    println!("Time       : {} us", res.time_us);

    let json = format!(
        "{{\"mode\":\"san\",\"status\":\"{}\",\"detail\":\"{}\",\"time_us\":{}}}\n",
        res.status, res.detail, res.time_us
    );
    let _ = fs::write("report.json", json);
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage:");
        eprintln!("  harness bench <target.exe> [iters] [input]");
        eprintln!("  harness fuzz  <target.exe> [iters] [seed_input] [timeout_ms]");
        eprintln!("  harness san   <target.exe> [input] [timeout_ms]");
        std::process::exit(1);
    }

    let cmd = args[1].as_str();
    let target = &args[2];

    let res = match cmd {
        "bench" => {
            let iters = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(20);
            let input = args.get(4).map(|s| s.as_bytes()).unwrap_or(b"B12345");
            cmd_bench(target, iters, input)
        }
        "fuzz" => {
            let iters = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(250);
            let seed = args.get(4).map(|s| s.as_str()).unwrap_or("FUZ[");
            let timeout = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(200);
            cmd_fuzz(target, iters, seed, timeout)
        }
        "san" => {
            let input = args.get(3).map(|s| s.as_bytes()).unwrap_or(b"FUZZ");
            let timeout = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(500);
            cmd_san(target, input, timeout)
        }
        _ => Err(format!("Unknown command: {}", cmd)),
    };

    if let Err(e) = res {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_crash_and_sanitizer() {
        assert_eq!(classify_outcome(Some(0), ""), ("OK".into(), "Clean exit".into()));
        assert_eq!(
            classify_outcome(Some(1), "ERROR: AddressSanitizer: heap-buffer-overflow"),
            ("CRASH".into(), "AddressSanitizer memory error".into())
        );
        assert_eq!(
            classify_outcome(Some(0xC000_0005u32 as i32), ""),
            ("CRASH".into(), "Access Violation (0xC0000005)".into())
        );
    }

    #[test]
    fn test_iqr_outliers() {
        let data = vec![10.0, 11.0, 12.0, 12.0, 13.0, 14.0, 100.0];
        assert_eq!(count_iqr_outliers(&data), 1);
    }

    #[test]
    fn test_mutate_deterministic() {
        let mut a = b"HELLO".to_vec();
        let mut b = b"HELLO".to_vec();
        let mut r1 = 42u64;
        let mut r2 = 42u64;
        mutate(&mut a, &mut r1);
        mutate(&mut b, &mut r2);
        assert_eq!(a, b);
    }

    #[test]
    fn test_run_once_ok_crash_and_timeout() {
        let demo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("debug")
            .join("demo_target.exe");
        let target = demo.to_str().unwrap();

        assert_eq!(run_once(target, b"B123", 1000).unwrap().status, "OK");
        assert_eq!(run_once(target, b"FUZZ", 1000).unwrap().status, "CRASH");
        assert_eq!(run_once(target, b"HANG", 100).unwrap().status, "TIMEOUT");
    }
}
