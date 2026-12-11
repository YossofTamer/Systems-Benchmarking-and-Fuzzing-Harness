mod runner;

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
             bench <target>     Benchmark target execution time, CPU, and memory\n\
             fuzz <target>      Fuzz target with UCB1 adaptive mutation scheduling\n\
             san <target>       Run target and classify sanitizer / crash diagnostics\n\
             compare <a> <b>    Compare two benchmark JSON reports using Welch's t-test\n\
             help               Show this help message\n"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    match args[1].as_str() {
        "bench" => {
            println!("[bench] Not implemented yet (args: {:?})", &args[2..]);
        }
        "fuzz" => {
            println!("[fuzz] Not implemented yet (args: {:?})", &args[2..]);
        }
        "san" => {
            println!("[san] Not implemented yet (args: {:?})", &args[2..]);
        }
        "compare" => {
            println!("[compare] Not implemented yet (args: {:?})", &args[2..]);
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
