mod bench;
mod runner;
mod stats;

use std::env;
use std::process;

fn print_usage() {
    eprintln!(
        "Systems Benchmarking & Fuzzing Harness (harness)\n\
         \n\
         USAGE:\n\
             harness <SUBCOMMAND> [OPTIONS]\n\
         \n\
         SUBCOMMANDS:\n\
             bench <target> [--iters N] [--warmup N] [--timeout MS] [--input STR] [--out FILE]\n\
             fuzz <target>      Fuzz target with UCB1 adaptive mutation scheduling\n\
             san <target>       Run target and classify sanitizer / crash diagnostics\n\
             compare <a> <b>    Compare two benchmark JSON reports using Welch's t-test\n\
             help               Show this help message\n"
    );
}

fn parse_bench_args(args: &[String]) -> Result<bench::BenchConfig, String> {
    if args.is_empty() {
        return Err("Missing <target> for bench".to_string());
    }
    let mut cfg = bench::BenchConfig {
        target: args[0].clone(),
        target_args: Vec::new(),
        stdin_data: b"B1234567890".to_vec(),
        warmup: 3,
        iterations: 20,
        timeout_ms: 2000,
        out_json: None,
    };

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--iters" => {
                i += 1;
                cfg.iterations = args
                    .get(i)
                    .ok_or("Missing value for --iters")?
                    .parse()
                    .map_err(|_| "Invalid --iters")?;
            }
            "--warmup" => {
                i += 1;
                cfg.warmup = args
                    .get(i)
                    .ok_or("Missing value for --warmup")?
                    .parse()
                    .map_err(|_| "Invalid --warmup")?;
            }
            "--timeout" => {
                i += 1;
                cfg.timeout_ms = args
                    .get(i)
                    .ok_or("Missing value for --timeout")?
                    .parse()
                    .map_err(|_| "Invalid --timeout")?;
            }
            "--input" => {
                i += 1;
                cfg.stdin_data = args
                    .get(i)
                    .ok_or("Missing value for --input")?
                    .as_bytes()
                    .to_vec();
            }
            "--out" => {
                i += 1;
                cfg.out_json = Some(args.get(i).ok_or("Missing value for --out")?.clone());
            }
            other => return Err(format!("Unknown bench flag: {}", other)),
        }
        i += 1;
    }
    Ok(cfg)
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    match args[1].as_str() {
        "bench" => match parse_bench_args(&args[2..]) {
            Ok(cfg) => match bench::run_benchmark(&cfg) {
                Ok(report) => {
                    bench::print_bench_report(&report);
                    if let Some(ref out_path) = cfg.out_json {
                        if let Err(e) = bench::save_bench_json(&report, out_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved JSON report to {}", out_path);
                    }
                }
                Err(e) => {
                    eprintln!("Benchmark error: {}", e);
                    process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("Argument error: {}", e);
                process::exit(1);
            }
        },
        "fuzz" => {
            println!("[fuzz] Not implemented yet (args: {:?})", &args[2..]);
        }
        "san" => {
            println!("[san] Not implemented yet (args: {:?})", &args[2..]);
        }
        "compare" => {
            if args.len() < 4 {
                eprintln!("Usage: harness compare <baseline.json> <current.json>");
                process::exit(1);
            }
            if let Err(e) = bench::run_compare(&args[2], &args[3]) {
                eprintln!("Compare error: {}", e);
                process::exit(1);
            }
        }
        "help" | "--help" | "-h" => {
            print_usage();
        }
        unknown => {
            eprintln!("Unknown subcommand: '{}'\n", unknown);
            print_usage();
            process::exit(1);
        }
    }
}
