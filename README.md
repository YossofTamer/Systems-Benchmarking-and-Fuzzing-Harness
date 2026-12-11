# Systems Benchmarking & Fuzzing Harness

A simple, clean **Rust** core (`src/main.rs`) paired with a modern **Tkinter GUI** (`gui.py`).

## Files
- `src/main.rs` — Single-file Rust core (benchmarking, Tukey IQR outliers, mutation fuzzing, greedy crash minimization, sanitizer/crash classification, JSON reporting, and unit tests).
- `src/bin/demo_target.rs` — Built-in test target (`B...` benchmark, `HANG` timeout, `FUZZ` crash, `DIV0` divide-by-zero).
- `gui.py` — Dark-themed desktop GUI wrapping `harness.exe`.

## Build, Test & Run GUI
```bat
cargo build --bins
cargo test
python gui.py
```
