mod bench;
mod fuzz;
mod minimize;
mod report;
mod runner;
mod sanitizer;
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
             bench <target> [--iters N] [--warmup N] [--timeout MS] [--input STR] [--out FILE] [--report-md FILE]\n\
             fuzz <target>  [--iters N] [--timeout MS] [--seed N] [--corpus DIR] [--out DIR] [--no-min] [--report-md FILE] [--report-json FILE]\n\
             san <target>   [--input STR] [--file PATH] [--timeout MS] [--report-md FILE] [--report-json FILE]\n\
             compare <a> <b>    Compare two benchmark JSON reports using Welch's t-test\n\
             help               Show this help message\n"
    );
}

fn parse_bench_args(args: &[String]) -> Result<(bench::BenchConfig, Option<String>), String> {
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
    let mut report_md = None;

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
            "--report-md" => {
                i += 1;
                report_md = Some(args.get(i).ok_or("Missing value for --report-md")?.clone());
            }
            other => return Err(format!("Unknown bench flag: {}", other)),
        }
        i += 1;
    }
    Ok((cfg, report_md))
}

fn parse_fuzz_args(
    args: &[String],
) -> Result<(fuzz::FuzzConfig, Option<String>, Option<String>), String> {
    if args.is_empty() {
        return Err("Missing <target> for fuzz".to_string());
    }
    let mut cfg = fuzz::FuzzConfig {
        target: args[0].clone(),
        target_args: Vec::new(),
        corpus_dir: None,
        iterations: 100,
        timeout_ms: 500,
        seed: 1337,
        minimize_crashes: true,
        out_dir: ".".to_string(),
    };
    let mut report_md = None;
    let mut report_json = None;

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
            "--timeout" => {
                i += 1;
                cfg.timeout_ms = args
                    .get(i)
                    .ok_or("Missing value for --timeout")?
                    .parse()
                    .map_err(|_| "Invalid --timeout")?;
            }
            "--seed" => {
                i += 1;
                cfg.seed = args
                    .get(i)
                    .ok_or("Missing value for --seed")?
                    .parse()
                    .map_err(|_| "Invalid --seed")?;
            }
            "--corpus" => {
                i += 1;
                cfg.corpus_dir = Some(args.get(i).ok_or("Missing value for --corpus")?.clone());
            }
            "--out" => {
                i += 1;
                cfg.out_dir = args.get(i).ok_or("Missing value for --out")?.clone();
            }
            "--no-min" => {
                cfg.minimize_crashes = false;
            }
            "--report-md" => {
                i += 1;
                report_md = Some(args.get(i).ok_or("Missing value for --report-md")?.clone());
            }
            "--report-json" => {
                i += 1;
                report_json = Some(args.get(i).ok_or("Missing value for --report-json")?.clone());
            }
            other => return Err(format!("Unknown fuzz flag: {}", other)),
        }
        i += 1;
    }
    Ok((cfg, report_md, report_json))
}

fn parse_san_args(args: &[String]) -> Result<sanitizer::SanConfig, String> {
    if args.is_empty() {
        return Err("Missing <target> for san".to_string());
    }
    let mut input_str: Option<String> = None;
    let mut file_path: Option<String> = None;
    let mut timeout_ms: u64 = 2000;
    let mut report_md: Option<String> = None;
    let mut report_json: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--input" => {
                i += 1;
                input_str = Some(args.get(i).ok_or("Missing value for --input")?.clone());
            }
            "--file" => {
                i += 1;
                file_path = Some(args.get(i).ok_or("Missing value for --file")?.clone());
            }
            "--timeout" => {
                i += 1;
                timeout_ms = args
                    .get(i)
                    .ok_or("Missing value for --timeout")?
                    .parse()
                    .map_err(|_| "Invalid --timeout")?;
            }
            "--report-md" => {
                i += 1;
                report_md = Some(args.get(i).ok_or("Missing value for --report-md")?.clone());
            }
            "--report-json" => {
                i += 1;
                report_json = Some(args.get(i).ok_or("Missing value for --report-json")?.clone());
            }
            other => return Err(format!("Unknown san flag: {}", other)),
        }
        i += 1;
    }

    let stdin_data = sanitizer::load_input_bytes(input_str.as_deref(), file_path.as_deref())?;
    Ok(sanitizer::SanConfig {
        target: args[0].clone(),
        target_args: Vec::new(),
        stdin_data,
        timeout_ms,
        report_md,
        report_json,
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    match args[1].as_str() {
        "bench" => match parse_bench_args(&args[2..]) {
            Ok((cfg, report_md)) => match bench::run_benchmark(&cfg) {
                Ok(rep) => {
                    bench::print_bench_report(&rep);
                    if let Some(ref out_path) = cfg.out_json {
                        if let Err(e) = bench::save_bench_json(&rep, out_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved JSON report to {}", out_path);
                    }
                    if let Some(ref md_path) = report_md {
                        if let Err(e) = report::write_bench_markdown(&rep, md_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved Markdown report to {}", md_path);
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
        "fuzz" => match parse_fuzz_args(&args[2..]) {
            Ok((cfg, report_md, report_json)) => match fuzz::run_fuzz(&cfg) {
                Ok(rep) => {
                    fuzz::print_fuzz_report(&rep);
                    if let Some(ref md_path) = report_md {
                        if let Err(e) = report::write_fuzz_markdown(&rep, md_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved Markdown report to {}", md_path);
                    }
                    if let Some(ref json_path) = report_json {
                        if let Err(e) = report::write_fuzz_json(&rep, json_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved JSON report to {}", json_path);
                    }
                }
                Err(e) => {
                    eprintln!("Fuzz error: {}", e);
                    process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("Argument error: {}", e);
                process::exit(1);
            }
        },
        "san" => match parse_san_args(&args[2..]) {
            Ok(cfg) => match sanitizer::run_san(&cfg) {
                Ok(finding) => {
                    sanitizer::print_san_finding(&cfg.target, &finding);
                    if let Some(ref md_path) = cfg.report_md {
                        if let Err(e) = report::write_san_markdown(&cfg.target, &finding, md_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved Markdown report to {}", md_path);
                    }
                    if let Some(ref json_path) = cfg.report_json {
                        if let Err(e) = report::write_san_json(&cfg.target, &finding, json_path) {
                            eprintln!("Error: {}", e);
                            process::exit(1);
                        }
                        println!("Saved JSON report to {}", json_path);
                    }
                }
                Err(e) => {
                    eprintln!("Sanitizer error: {}", e);
                    process::exit(1);
                }
            },
            Err(e) => {
                eprintln!("Argument error: {}", e);
                process::exit(1);
            }
        },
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
