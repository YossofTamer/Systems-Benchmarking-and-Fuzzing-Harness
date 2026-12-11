# Systems Benchmarking & Fuzzing Harness

A reusable Windows-native systems testing framework written in **Rust** (`windows-sys` for Win32 APIs, zero external CLI/JSON crates) that measures performance, detects crashes and hangs, classifies sanitizer diagnostics, and generates JSON/Markdown reports.

---

## Architecture

| Module | Responsibility |
|---|---|
| `src/runner.rs` | Spawns target processes, attaches **Win32 Job Objects** (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) to kill hung process trees, drains `stdout`/`stderr` pipes on background threads, collects `GetProcessTimes` + `K32GetProcessMemoryInfo` (`PeakWorkingSetSize`), and decodes Windows NTSTATUS crash codes (`0xC0000005`, `0xC0000094`, `0xC00000FD`, `0xC0000409`). |
| `src/stats.rs` | Computes min, max, mean, std dev, median, p95, p99, throughput, **Tukey IQR outlier detection**, and **Welch's unequal-variance t-test** (with Welch–Satterthwaite `df` and Simpson's-rule Student-t p-value). |
| `src/bench.rs` | Runs warmup + N measured iterations, prints summary tables, saves/loads benchmark JSON. |
| `src/fuzz.rs` | Corpus-driven mutating fuzzer (`XorShift64` deterministic RNG, 7 mutators) with **UCB1 Multi-Armed Bandit** adaptive mutation scheduling, crash deduplication, and `crashes/` + `hangs/` artifact saving. |
| `src/minimize.rs` | **Delta Debugging (`ddmin`, Zeller & Hildebrandt 2002)** to shrink crashing inputs to 1-minimal reproducers. |
| `src/sanitizer.rs` | Parses AddressSanitizer (`ASan`), UndefinedBehaviorSanitizer (`UBSan`), Rust panics, and Win32 NTSTATUS exceptions. |
| `src/report.rs` | Generates Markdown (`.md`) and JSON (`.json`) reports. |
| `src/bin/demo_target.rs` | Built-in demo target (`B...` benchmark path, `HANG` infinite loop, `FUZZ` panic, `DIV0` divide-by-zero). |
| `targets/asan_demo.c` | Optional C target for testing live MSVC AddressSanitizer (`/fsanitize=address`). |

---

## Build & Test

```powershell
# Build both harness.exe and demo_target.exe
cargo build --bins

# Run all unit + integration tests
cargo test
```

---

## Usage Examples

```powershell
# 1. Benchmark demo_target and export JSON + Markdown
cargo run --bin harness -- bench target\debug\demo_target.exe --iters 20 --warmup 3 --out bench_a.json --report-md bench_a.md

# 2. Compare two benchmark runs using Welch's t-test
cargo run --bin harness -- compare bench_a.json bench_b.json

# 3. Fuzz with UCB1 adaptive scheduling and ddmin crash minimization
cargo run --bin harness -- fuzz target\debug\demo_target.exe --iters 150 --timeout 250 --seed 42 --report-md fuzz.md --report-json fuzz.json

# 4. Run sanitizer / crash analysis on a specific input
cargo run --bin harness -- san target\debug\demo_target.exe --input FUZZ --report-md san.md
```

---

## 1-Page Project Summary (Draft for Submission)

- **Problem:** Systems programs require both performance regression testing and automated robustness testing (crash/hang/memory-bug detection).
- **Solution:** A modular Rust CLI harness (`harness`) built directly on Win32 process isolation (`CreateJobObjectW`, `GetProcessTimes`, `K32GetProcessMemoryInfo`, NTSTATUS exception decoding).
- **Algorithms Implemented:**
  1. **UCB1 Multi-Armed Bandit Mutation Scheduling:** Dynamically weights 7 byte-level/structural mutators based on unique behaviors and crashes discovered.
  2. **Delta Debugging (`ddmin`):** Automatically minimizes crashing inputs to 1-minimal reproducers.
  3. **Tukey IQR Outlier Detection & Welch's t-test:** Separates OS jitter from statistically significant performance regressions (`p < 0.05`).
- **Verification:** Verified with 15 automated unit and end-to-end integration tests (`cargo test`) covering NTSTATUS classification, Job Object timeout termination, statistical calculations, UCB1 convergence, `ddmin` minimization, sanitizer log parsing, and CLI report generation.
