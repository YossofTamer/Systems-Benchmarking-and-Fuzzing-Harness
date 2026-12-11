use std::io::{self, Read};
use std::thread;
use std::time::Duration;

/// A simple systems target program used to test benchmarking, fuzzing,
/// timeout enforcement, crash detection, and input minimization.
fn process_packet(data: &[u8]) -> i32 {
    if data.is_empty() {
        return 0;
    }

    // Mode 1: Fast deterministic checksum (good for benchmarking)
    if data[0] == b'B' {
        let mut acc: u64 = 0;
        for (i, &b) in data.iter().enumerate() {
            acc = acc.wrapping_add((b as u64).wrapping_mul((i as u64) + 1));
        }
        return (acc % 1000) as i32;
    }

    // Mode 2: Intentional hang / infinite loop (tests Job Object timeout)
    if data.starts_with(b"HANG") {
        loop {
            thread::sleep(Duration::from_millis(50));
        }
    }

    // Mode 3: Intentional panic / crash on magic sequence (tests fuzzing + ddmin)
    if data.len() >= 4 && data[0] == b'F' && data[1] == b'U' && data[2] == b'Z' && data[3] == b'Z' {
        panic!("Triggered intentional FUZZ crash!");
    }

    // Mode 4: Intentional integer divide-by-zero if "DIV0" appears anywhere
    if data.windows(4).any(|w| w == b"DIV0") {
        let zero = std::hint::black_box(0i32);
        return 42 / zero;
    }

    // Default: sum bytes
    data.iter().map(|&b| b as i32).sum()
}

fn main() {
    let mut input = Vec::new();
    io::stdin()
        .read_to_end(&mut input)
        .expect("failed to read stdin");

    let result = process_packet(&input);
    println!("OK: {}", result);
}
