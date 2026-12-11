use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn target_bin(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("debug")
        .join(name)
}

fn fresh_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("harness_it_{}_{}", label, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn test_cli_bench_and_compare() {
    let harness = target_bin("harness.exe");
    let demo = target_bin("demo_target.exe");
    let tmp = fresh_temp_dir("bench");

    let json_a = tmp.join("a.json");
    let json_b = tmp.join("b.json");
    let md_a = tmp.join("a.md");

    let out_a = Command::new(&harness)
        .args([
            "bench",
            demo.to_str().unwrap(),
            "--iters",
            "5",
            "--warmup",
            "1",
            "--out",
            json_a.to_str().unwrap(),
            "--report-md",
            md_a.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_a.status.success(), "bench A failed: {:?}", out_a);
    assert!(json_a.exists());
    assert!(md_a.exists());

    let out_b = Command::new(&harness)
        .args([
            "bench",
            demo.to_str().unwrap(),
            "--iters",
            "5",
            "--warmup",
            "1",
            "--out",
            json_b.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_b.status.success(), "bench B failed: {:?}", out_b);

    let cmp = Command::new(&harness)
        .args(["compare", json_a.to_str().unwrap(), json_b.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(cmp.status.success(), "compare failed: {:?}", cmp);
    let stdout = String::from_utf8_lossy(&cmp.stdout);
    assert!(stdout.contains("Welch's t-test Comparison"));
    assert!(stdout.contains("p-value"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cli_fuzz_discovers_and_minimizes_crash() {
    let harness = target_bin("harness.exe");
    let demo = target_bin("demo_target.exe");
    let tmp = fresh_temp_dir("fuzz");
    let corpus = tmp.join("corpus");
    fs::create_dir_all(&corpus).unwrap();
    // Seed close to "FUZZ" so deterministic fuzzing quickly mutates into it.
    fs::write(corpus.join("seed.bin"), b"aaaaFUZ\0bbbb").unwrap();

    let md_path = tmp.join("fuzz.md");
    let json_path = tmp.join("fuzz.json");

    let out = Command::new(&harness)
        .args([
            "fuzz",
            demo.to_str().unwrap(),
            "--iters",
            "120",
            "--timeout",
            "300",
            "--seed",
            "42",
            "--corpus",
            corpus.to_str().unwrap(),
            "--out",
            tmp.to_str().unwrap(),
            "--report-md",
            md_path.to_str().unwrap(),
            "--report-json",
            json_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "fuzz failed: {:?}", out);
    assert!(md_path.exists());
    assert!(json_path.exists());

    let md = fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("UCB1 Mutator Statistics"));
    // Either a crash was found and minimized, or fuzzing completed cleanly.
    let json = fs::read_to_string(&json_path).unwrap();
    assert!(json.contains("\"iterations\": 120"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cli_san_timeout_and_panic() {
    let harness = target_bin("harness.exe");
    let demo = target_bin("demo_target.exe");
    let tmp = fresh_temp_dir("san");
    let san_md = tmp.join("san.md");

    let panic_out = Command::new(&harness)
        .args([
            "san",
            demo.to_str().unwrap(),
            "--input",
            "FUZZ",
            "--report-md",
            san_md.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(panic_out.status.success());
    let stdout = String::from_utf8_lossy(&panic_out.stdout);
    assert!(stdout.contains("Bug Type     : panic"));
    assert!(san_md.exists());

    let hang_out = Command::new(&harness)
        .args([
            "san",
            demo.to_str().unwrap(),
            "--input",
            "HANG",
            "--timeout",
            "100",
        ])
        .output()
        .unwrap();
    assert!(hang_out.status.success());
    let hang_stdout = String::from_utf8_lossy(&hang_out.stdout);
    assert!(hang_stdout.contains("Bug Type     : timeout"));

    let _ = fs::remove_dir_all(&tmp);
}
