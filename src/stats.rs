/// Summary statistics and Tukey IQR outlier count for a benchmark sample set.
#[derive(Debug, Clone)]
pub struct BenchStats {
    pub count: usize,
    pub min_us: f64,
    pub max_us: f64,
    pub mean_us: f64,
    pub std_dev_us: f64,
    pub median_us: f64,
    pub p95_us: f64,
    pub p99_us: f64,
    pub q1_us: f64,
    pub q3_us: f64,
    pub iqr_us: f64,
    pub outliers: usize,
    pub throughput_ops_per_sec: f64,
}

/// Linearly interpolated percentile on an already-sorted slice (`p` in 0.0..=1.0).
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let idx = p * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

pub fn mean_and_variance(samples: &[f64]) -> (f64, f64) {
    let n = samples.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    let mean = samples.iter().sum::<f64>() / n as f64;
    if n < 2 {
        return (mean, 0.0);
    }
    let var = samples
        .iter()
        .map(|&x| {
            let d = x - mean;
            d * d
        })
        .sum::<f64>()
        / (n - 1) as f64;
    (mean, var)
}

pub fn compute_stats(samples_us: &[f64]) -> Option<BenchStats> {
    if samples_us.is_empty() {
        return None;
    }

    let mut sorted = samples_us.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));

    let count = sorted.len();
    let min_us = sorted[0];
    let max_us = sorted[count - 1];
    let (mean_us, var) = mean_and_variance(&sorted);
    let std_dev_us = var.sqrt();

    let q1_us = percentile(&sorted, 0.25);
    let median_us = percentile(&sorted, 0.50);
    let q3_us = percentile(&sorted, 0.75);
    let p95_us = percentile(&sorted, 0.95);
    let p99_us = percentile(&sorted, 0.99);

    // Tukey's fences: values outside [Q1 - 1.5*IQR, Q3 + 1.5*IQR] are outliers.
    let iqr_us = q3_us - q1_us;
    let low_fence = q1_us - 1.5 * iqr_us;
    let high_fence = q3_us + 1.5 * iqr_us;
    let outliers = sorted
        .iter()
        .filter(|&&x| x < low_fence || x > high_fence)
        .count();

    let throughput_ops_per_sec = if mean_us > 0.0 {
        1_000_000.0 / mean_us
    } else {
        0.0
    };

    Some(BenchStats {
        count,
        min_us,
        max_us,
        mean_us,
        std_dev_us,
        median_us,
        p95_us,
        p99_us,
        q1_us,
        q3_us,
        iqr_us,
        outliers,
        throughput_ops_per_sec,
    })
}

/// Result of comparing two benchmark runs with Welch's t-test.
#[derive(Debug, Clone, PartialEq)]
pub enum ComparisonVerdict {
    SignificantRegression,
    SignificantImprovement,
    NoSignificantChange,
}

#[derive(Debug, Clone)]
pub struct WelchResult {
    pub mean_a: f64,
    pub mean_b: f64,
    pub pct_change: f64,
    pub t_stat: f64,
    pub df: f64,
    pub p_value: f64,
    pub verdict: ComparisonVerdict,
}

/// Lanczos approximation for ln(Gamma(z)), used to normalize the Student-t PDF.
fn ln_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.99999999999980993,
        676.5203681218851,
        -1259.1392167224028,
        771.32342877765313,
        -176.61502916214059,
        12.507343278686905,
        -0.13857109526572012,
        9.9843695780195716e-6,
        1.5056327351493116e-7,
    ];
    if z < 0.5 {
        let pi = std::f64::consts::PI;
        (pi / (pi * z).sin()).ln() - ln_gamma(1.0 - z)
    } else {
        let z = z - 1.0;
        let mut x = COEFFS[0];
        for (i, &c) in COEFFS.iter().enumerate().skip(1) {
            x += c / (z + i as f64);
        }
        let t = z + 7.5;
        0.5 * (2.0 * std::f64::consts::PI).ln() + (z + 0.5) * t.ln() - t + x.ln()
    }
}

/// Student-t probability density function at x with `df` degrees of freedom.
fn student_t_pdf(x: f64, df: f64) -> f64 {
    let log_norm =
        ln_gamma((df + 1.0) / 2.0) - ln_gamma(df / 2.0) - 0.5 * (df * std::f64::consts::PI).ln();
    let log_body = -((df + 1.0) / 2.0) * (1.0 + (x * x) / df).ln();
    (log_norm + log_body).exp()
}

/// Two-tailed p-value for |t| with `df` degrees of freedom via composite Simpson's rule.
fn two_tailed_p_value(abs_t: f64, df: f64) -> f64 {
    if abs_t == 0.0 {
        return 1.0;
    }
    // For very large |t|, p-value is effectively 0.
    let bound = abs_t.min(50.0);
    let steps = 1000usize; // must be even
    let h = bound / steps as f64;

    let mut sum = student_t_pdf(0.0, df) + student_t_pdf(bound, df);
    for i in 1..steps {
        let x = i as f64 * h;
        let weight = if i % 2 == 0 { 2.0 } else { 4.0 };
        sum += weight * student_t_pdf(x, df);
    }
    let cdf_half = (h / 3.0) * sum; // integral from 0 to |t|
    let two_tailed = 1.0 - 2.0 * cdf_half;
    two_tailed.clamp(0.0, 1.0)
}

/// Run Welch's unequal-variance t-test comparing baseline `a` against candidate `b`.
pub fn welch_t_test(a: &[f64], b: &[f64], alpha: f64) -> Option<WelchResult> {
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    let (mean_a, var_a) = mean_and_variance(a);
    let (mean_b, var_b) = mean_and_variance(b);
    let na = a.len() as f64;
    let nb = b.len() as f64;

    let se_a = var_a / na;
    let se_b = var_b / nb;
    let se_sum = se_a + se_b;

    let pct_change = if mean_a > 0.0 {
        ((mean_b - mean_a) / mean_a) * 100.0
    } else {
        0.0
    };

    if se_sum == 0.0 {
        let verdict = if (mean_b - mean_a).abs() < f64::EPSILON {
            ComparisonVerdict::NoSignificantChange
        } else if mean_b > mean_a {
            ComparisonVerdict::SignificantRegression
        } else {
            ComparisonVerdict::SignificantImprovement
        };
        return Some(WelchResult {
            mean_a,
            mean_b,
            pct_change,
            t_stat: 0.0,
            df: na + nb - 2.0,
            p_value: if verdict == ComparisonVerdict::NoSignificantChange {
                1.0
            } else {
                0.0
            },
            verdict,
        });
    }

    let t_stat = (mean_b - mean_a) / se_sum.sqrt();
    // Welch–Satterthwaite degrees of freedom
    let df = (se_sum * se_sum) / ((se_a * se_a) / (na - 1.0) + (se_b * se_b) / (nb - 1.0));
    let p_value = two_tailed_p_value(t_stat.abs(), df);

    let verdict = if p_value < alpha {
        if mean_b > mean_a {
            ComparisonVerdict::SignificantRegression
        } else {
            ComparisonVerdict::SignificantImprovement
        }
    } else {
        ComparisonVerdict::NoSignificantChange
    };

    Some(WelchResult {
        mean_a,
        mean_b,
        pct_change,
        t_stat,
        df,
        p_value,
        verdict,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_stats_and_tukey_outliers() {
        // 10..18 are tightly clustered; 100.0 is an obvious outlier.
        let samples = vec![10.0, 11.0, 12.0, 12.0, 13.0, 14.0, 14.0, 15.0, 16.0, 100.0];
        let stats = compute_stats(&samples).unwrap();
        assert_eq!(stats.count, 10);
        assert_eq!(stats.min_us, 10.0);
        assert_eq!(stats.max_us, 100.0);
        assert_eq!(stats.outliers, 1);
        assert!(stats.p95_us >= stats.median_us);
    }

    #[test]
    fn test_welch_t_test_regression_and_no_change() {
        let baseline = vec![100.0, 102.0, 98.0, 101.0, 99.0, 100.5, 99.5, 101.0];
        let regressed = vec![130.0, 132.0, 129.0, 131.0, 128.0, 133.0, 130.0, 131.0];
        let same = vec![100.2, 101.5, 98.5, 100.8, 99.2, 100.0, 99.7, 101.1];

        let res_reg = welch_t_test(&baseline, &regressed, 0.05).unwrap();
        assert_eq!(res_reg.verdict, ComparisonVerdict::SignificantRegression);
        assert!(res_reg.p_value < 0.001);

        let res_same = welch_t_test(&baseline, &same, 0.05).unwrap();
        assert_eq!(res_same.verdict, ComparisonVerdict::NoSignificantChange);
        assert!(res_same.p_value > 0.05);
    }
}
