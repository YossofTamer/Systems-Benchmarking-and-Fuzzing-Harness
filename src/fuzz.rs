use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::minimize::ddmin;
use crate::runner::{run_target, RunStatus};

/// Simple, deterministic 64-bit PRNG (xorshift64) so fuzzing runs are reproducible.
#[derive(Debug, Clone)]
pub struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    pub fn gen_range(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }
}

/// FNV-1a 64-bit hash used to fingerprint unique outputs and crash signatures.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutatorKind {
    BitFlip = 0,
    ByteFlip = 1,
    ArithDelta = 2,
    InterestingInt = 3,
    BlockInsert = 4,
    BlockDelete = 5,
    Splice = 6,
}

pub const ALL_MUTATORS: [MutatorKind; 7] = [
    MutatorKind::BitFlip,
    MutatorKind::ByteFlip,
    MutatorKind::ArithDelta,
    MutatorKind::InterestingInt,
    MutatorKind::BlockInsert,
    MutatorKind::BlockDelete,
    MutatorKind::Splice,
];

impl MutatorKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::BitFlip => "bit_flip",
            Self::ByteFlip => "byte_flip",
            Self::ArithDelta => "arith_delta",
            Self::InterestingInt => "interesting_int",
            Self::BlockInsert => "block_insert",
            Self::BlockDelete => "block_delete",
            Self::Splice => "splice",
        }
    }
}

/// Apply one mutation operator to `buf` (in-place) using `rng` and optional `corpus` for splicing.
pub fn apply_mutation(
    kind: MutatorKind,
    buf: &mut Vec<u8>,
    corpus: &[Vec<u8>],
    rng: &mut XorShift64,
) {
    if buf.is_empty() {
        buf.push((rng.next_u64() & 0xFF) as u8);
    }

    match kind {
        MutatorKind::BitFlip => {
            let idx = rng.gen_range(buf.len());
            let bit = 1u8 << rng.gen_range(8);
            buf[idx] ^= bit;
        }
        MutatorKind::ByteFlip => {
            let idx = rng.gen_range(buf.len());
            buf[idx] ^= 0xFF;
        }
        MutatorKind::ArithDelta => {
            let idx = rng.gen_range(buf.len());
            let delta = (rng.gen_range(35) + 1) as u8;
            if rng.gen_range(2) == 0 {
                buf[idx] = buf[idx].wrapping_add(delta);
            } else {
                buf[idx] = buf[idx].wrapping_sub(delta);
            }
        }
        MutatorKind::InterestingInt => {
            const INTERESTING: [&[u8]; 6] = [
                &[0x00],
                &[0xFF],
                &[0x7F],
                &[0x80],
                &[0xFF, 0xFF],
                &[0x00, 0x00, 0x00, 0x80],
            ];
            let pat = INTERESTING[rng.gen_range(INTERESTING.len())];
            let idx = rng.gen_range(buf.len());
            for (offset, &b) in pat.iter().enumerate() {
                if idx + offset < buf.len() {
                    buf[idx + offset] = b;
                }
            }
        }
        MutatorKind::BlockInsert => {
            if buf.len() < 4096 {
                let pos = rng.gen_range(buf.len() + 1);
                let count = rng.gen_range(8) + 1;
                let byte = (rng.next_u64() & 0xFF) as u8;
                for _ in 0..count {
                    buf.insert(pos, byte);
                }
            }
        }
        MutatorKind::BlockDelete => {
            if buf.len() > 1 {
                let pos = rng.gen_range(buf.len());
                let max_del = (buf.len() - pos).min(8);
                let del = (rng.gen_range(max_del) + 1).min(buf.len() - 1);
                buf.drain(pos..pos + del);
            }
        }
        MutatorKind::Splice => {
            if !corpus.is_empty() {
                let other = &corpus[rng.gen_range(corpus.len())];
                if !other.is_empty() {
                    let split_a = rng.gen_range(buf.len() + 1);
                    let split_b = rng.gen_range(other.len());
                    buf.truncate(split_a);
                    buf.extend_from_slice(&other[split_b..]);
                }
            }
        }
    }
}

/// Multi-Armed Bandit (UCB1) adaptive mutation scheduler.
/// Balances exploiting mutators with high reward and exploring under-tried mutators.
#[derive(Debug, Clone)]
pub struct Ucb1Scheduler {
    pub pulls: [u64; 7],
    pub rewards: [f64; 7],
    pub total_pulls: u64,
    pub exploration_c: f64,
}

impl Ucb1Scheduler {
    pub fn new(exploration_c: f64) -> Self {
        Self {
            pulls: [0; 7],
            rewards: [0.0; 7],
            total_pulls: 0,
            exploration_c,
        }
    }

    pub fn select(&self) -> MutatorKind {
        // Ensure every arm is pulled at least once before computing UCB1 scores.
        for (i, &p) in self.pulls.iter().enumerate() {
            if p == 0 {
                return ALL_MUTATORS[i];
            }
        }

        let ln_total = (self.total_pulls as f64).ln();
        let mut best_idx = 0;
        let mut best_score = f64::NEG_INFINITY;

        for i in 0..7 {
            let n_i = self.pulls[i] as f64;
            let mean_reward = self.rewards[i] / n_i;
            let bonus = self.exploration_c * (ln_total / n_i).sqrt();
            let score = mean_reward + bonus;
            if score > best_score {
                best_score = score;
                best_idx = i;
            }
        }

        ALL_MUTATORS[best_idx]
    }

    pub fn record(&mut self, kind: MutatorKind, reward: f64) {
        let idx = kind as usize;
        self.pulls[idx] += 1;
        self.rewards[idx] += reward;
        self.total_pulls += 1;
    }
}

pub struct FuzzConfig {
    pub target: String,
    pub target_args: Vec<String>,
    pub corpus_dir: Option<String>,
    pub iterations: usize,
    pub timeout_ms: u64,
    pub seed: u64,
    pub minimize_crashes: bool,
    pub out_dir: String,
}

#[derive(Debug, Clone)]
pub struct CrashFinding {
    pub signature: String,
    pub raw_len: usize,
    pub minimized_len: usize,
    pub file_path: String,
}

pub struct FuzzReport {
    pub target: String,
    pub iterations: usize,
    pub unique_behaviors: usize,
    pub crashes: Vec<CrashFinding>,
    pub hangs: usize,
    pub scheduler: Ucb1Scheduler,
}

fn load_corpus(dir: Option<&str>) -> Vec<Vec<u8>> {
    let mut seeds = Vec::new();
    if let Some(d) = dir {
        if let Ok(entries) = fs::read_dir(d) {
            for entry in entries.flatten() {
                if entry.path().is_file() {
                    if let Ok(bytes) = fs::read(entry.path()) {
                        if !bytes.is_empty() {
                            seeds.push(bytes);
                        }
                    }
                }
            }
        }
    }
    if seeds.is_empty() {
        // Default fallback seeds if no corpus directory is provided.
        seeds.push(b"A".to_vec());
        seeds.push(b"B1234".to_vec());
        seeds.push(b"TEST_INPUT_00".to_vec());
    }
    seeds
}

pub fn run_fuzz(cfg: &FuzzConfig) -> Result<FuzzReport, String> {
    let mut corpus = load_corpus(cfg.corpus_dir.as_deref());
    let mut rng = XorShift64::new(cfg.seed);
    let mut scheduler = Ucb1Scheduler::new(1.414);
    let timeout = Duration::from_millis(cfg.timeout_ms);

    let crashes_dir = Path::new(&cfg.out_dir).join("crashes");
    let hangs_dir = Path::new(&cfg.out_dir).join("hangs");
    fs::create_dir_all(&crashes_dir).map_err(|e| format!("mkdir crashes failed: {}", e))?;
    fs::create_dir_all(&hangs_dir).map_err(|e| format!("mkdir hangs failed: {}", e))?;

    let mut seen_outputs: HashSet<u64> = HashSet::new();
    let mut seen_crashes: HashSet<String> = HashSet::new();
    let mut crashes: Vec<CrashFinding> = Vec::new();
    let mut hangs: usize = 0;

    for iter in 0..cfg.iterations {
        let base_idx = rng.gen_range(corpus.len());
        let mut candidate = corpus[base_idx].clone();

        // Apply 1..=3 stacked mutations; attribute reward to the primary UCB1-selected mutator.
        let primary = scheduler.select();
        apply_mutation(primary, &mut candidate, &corpus, &mut rng);
        let extra = rng.gen_range(3);
        for _ in 0..extra {
            let m = ALL_MUTATORS[rng.gen_range(ALL_MUTATORS.len())];
            apply_mutation(m, &mut candidate, &corpus, &mut rng);
        }

        let res = run_target(&cfg.target, &cfg.target_args, &candidate, timeout)?;
        let mut reward = 0.0;

        match res.status {
            RunStatus::Success | RunStatus::NonZeroExit(_) => {
                let behavior_hash = fnv1a_64(&res.stdout) ^ fnv1a_64(&res.stderr).rotate_left(13);
                if seen_outputs.insert(behavior_hash) {
                    reward = 1.0;
                    if corpus.len() < 128 && candidate.len() <= 2048 {
                        corpus.push(candidate);
                    }
                }
            }
            RunStatus::Timeout => {
                hangs += 1;
                let hang_path = hangs_dir.join(format!("hang_{:04}.bin", iter));
                let _ = fs::write(&hang_path, &candidate);
                reward = 0.5;
            }
            RunStatus::Crash(ref sig) => {
                if seen_crashes.insert(sig.clone()) {
                    reward = 2.0;
                    let raw_len = candidate.len();
                    let final_input = if cfg.minimize_crashes {
                        ddmin(&candidate, |probe| {
                            run_target(&cfg.target, &cfg.target_args, probe, timeout)
                                .map(|r| matches!(r.status, RunStatus::Crash(_)))
                                .unwrap_or(false)
                        })
                    } else {
                        candidate
                    };
                    let crash_path = crashes_dir.join(format!("crash_{:04}.bin", crashes.len()));
                    let _ = fs::write(&crash_path, &final_input);
                    crashes.push(CrashFinding {
                        signature: sig.clone(),
                        raw_len,
                        minimized_len: final_input.len(),
                        file_path: crash_path.to_string_lossy().to_string(),
                    });
                }
            }
        }

        scheduler.record(primary, reward);
    }

    Ok(FuzzReport {
        target: cfg.target.clone(),
        iterations: cfg.iterations,
        unique_behaviors: seen_outputs.len(),
        crashes,
        hangs,
        scheduler,
    })
}

pub fn print_fuzz_report(r: &FuzzReport) {
    println!("=== Fuzzing Report: {} ===", r.target);
    println!("Iterations       : {}", r.iterations);
    println!("Unique behaviors : {}", r.unique_behaviors);
    println!("Unique crashes   : {}", r.crashes.len());
    println!("Timeouts (hangs) : {}", r.hangs);
    for (i, c) in r.crashes.iter().enumerate() {
        println!(
            "  Crash #{}: {} (len {} -> {} bytes) saved to {}",
            i + 1,
            c.signature,
            c.raw_len,
            c.minimized_len,
            c.file_path
        );
    }
    println!("UCB1 Mutator Stats:");
    for (i, m) in ALL_MUTATORS.iter().enumerate() {
        let pulls = r.scheduler.pulls[i];
        let avg = if pulls > 0 {
            r.scheduler.rewards[i] / pulls as f64
        } else {
            0.0
        };
        println!(
            "  {:16} pulls={:4} total_reward={:5.1} avg={:.3}",
            m.name(),
            pulls,
            r.scheduler.rewards[i],
            avg
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ucb1_scheduler_prefers_rewarding_arm() {
        let mut sched = Ucb1Scheduler::new(1.414);
        // Pull each arm once first.
        for _ in 0..7 {
            let m = sched.select();
            let r = if m == MutatorKind::Splice { 2.0 } else { 0.0 };
            sched.record(m, r);
        }
        // Run 50 more rounds where Splice always yields reward 2.0 and others yield 0.0.
        for _ in 0..50 {
            let m = sched.select();
            let r = if m == MutatorKind::Splice { 2.0 } else { 0.0 };
            sched.record(m, r);
        }
        let splice_pulls = sched.pulls[MutatorKind::Splice as usize];
        assert!(splice_pulls > 20, "expected UCB1 to exploit Splice, got {}", splice_pulls);
    }

    #[test]
    fn test_mutations_are_deterministic_for_seed() {
        let mut a = b"HELLO_WORLD".to_vec();
        let mut b = b"HELLO_WORLD".to_vec();
        let mut rng1 = XorShift64::new(42);
        let mut rng2 = XorShift64::new(42);
        let corpus = vec![b"SEED1".to_vec()];

        for &m in &ALL_MUTATORS {
            apply_mutation(m, &mut a, &corpus, &mut rng1);
            apply_mutation(m, &mut b, &corpus, &mut rng2);
        }
        assert_eq!(a, b);
    }
}
