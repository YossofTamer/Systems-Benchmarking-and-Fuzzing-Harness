/// Delta Debugging (`ddmin`, Zeller & Hildebrandt 2002) input minimizer.
/// Shrinks `data` to a 1-minimal input that still satisfies `is_interesting(candidate) == true`.
pub fn ddmin<F>(data: &[u8], mut is_interesting: F) -> Vec<u8>
where
    F: FnMut(&[u8]) -> bool,
{
    if data.len() <= 1 || !is_interesting(data) {
        return data.to_vec();
    }

    let mut current = data.to_vec();
    let mut n: usize = 2;

    while current.len() >= 2 {
        let len = current.len();
        let chunk_size = len.div_ceil(n);
        let mut reduced = false;

        // 1. Try each individual chunk (coarse-grained reduction).
        let mut start = 0;
        while start < len {
            let end = (start + chunk_size).min(len);
            let chunk = &current[start..end];
            if !chunk.is_empty() && chunk.len() < len && is_interesting(chunk) {
                current = chunk.to_vec();
                n = 2;
                reduced = true;
                break;
            }
            start = end;
        }
        if reduced {
            continue;
        }

        // 2. Try each complement (removing one chunk at a time).
        let mut start = 0;
        while start < len {
            let end = (start + chunk_size).min(len);
            let mut complement = Vec::with_capacity(len - (end - start));
            complement.extend_from_slice(&current[..start]);
            complement.extend_from_slice(&current[end..]);

            if !complement.is_empty() && is_interesting(&complement) {
                current = complement;
                n = (n - 1).max(2);
                reduced = true;
                break;
            }
            start = end;
        }
        if reduced {
            continue;
        }

        // 3. Increase granularity, or stop if we already tested single bytes.
        if n >= len {
            break;
        }
        n = (n * 2).min(len);
    }

    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ddmin_shrinks_to_minimal_trigger() {
        let noisy = b"aaaaaabbbbFUZZccccccdddddd";
        let minimized = ddmin(noisy, |candidate| {
            candidate.windows(4).any(|w| w == b"FUZZ")
        });
        assert_eq!(minimized, b"FUZZ");
    }

    #[test]
    fn test_ddmin_handles_split_dependency() {
        // Requires both 'A' and 'Z' in order, with arbitrary bytes around them.
        let noisy = b"12345A67890Z12345";
        let minimized = ddmin(noisy, |c| {
            if let Some(pos_a) = c.iter().position(|&b| b == b'A') {
                c[pos_a + 1..].contains(&b'Z')
            } else {
                false
            }
        });
        assert_eq!(minimized, b"AZ");
    }
}
