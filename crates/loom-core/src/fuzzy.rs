//! Fast fzy-style fuzzy matcher with word-boundary and consecutive-run scoring.

/// Match result containing total ranking score and matched character indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Higher scores indicate stronger matches.
    pub score: i32,
    /// Byte offsets or character positions in the candidate string for highlight rendering.
    pub char_indices: Vec<usize>,
}

/// Matches `query` as a subsequence of `candidate` (ASCII case-insensitive).
///
/// Empty queries match all candidates with score `0`.
#[must_use]
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<FuzzyMatch> {
    let q_chars: Vec<char> = query.trim().chars().collect();
    if q_chars.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            char_indices: Vec::new(),
        });
    }

    let c_chars: Vec<char> = candidate.chars().collect();
    if q_chars.len() > c_chars.len() {
        return None;
    }

    let mut matched_indices = Vec::with_capacity(q_chars.len());
    let mut qi = 0_usize;
    let mut prev_match: Option<usize> = None;
    let mut score = 0_i32;

    for (ci, &ch) in c_chars.iter().enumerate() {
        if qi >= q_chars.len() {
            break;
        }
        let qc = q_chars[qi];
        if eq_ignore_case(ch, qc) {
            matched_indices.push(ci);
            let mut bonus = 10_i32;

            // Exact case match bonus.
            if ch == qc {
                bonus += 2;
            }

            // Start-of-string or word-boundary bonus.
            if ci == 0 {
                bonus += 24;
            } else {
                let prev = c_chars[ci - 1];
                if matches!(prev, ' ' | '-' | '_' | '/' | '.') {
                    bonus += 18;
                } else if prev.is_lowercase() && ch.is_uppercase() {
                    // camelCase boundary.
                    bonus += 14;
                }
            }

            // Consecutive match or gap penalty.
            if let Some(prev_idx) = prev_match {
                if ci == prev_idx + 1 {
                    bonus += 16;
                } else {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                    let gap = (ci - prev_idx - 1) as i32;
                    bonus -= gap.min(12);
                }
            }

            score += bonus;
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi < q_chars.len() {
        return None;
    }

    // Prefer shorter, tighter matches on ties.
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let length_penalty = (c_chars.len().saturating_sub(q_chars.len()) as i32).min(30);
    score -= length_penalty;

    Some(FuzzyMatch {
        score,
        char_indices: matched_indices,
    })
}

#[inline]
fn eq_ignore_case(a: char, b: char) -> bool {
    a.eq_ignore_ascii_case(&b)
}

#[cfg(test)]
mod tests {
    use super::fuzzy_match;

    #[test]
    fn ranks_prefix_and_boundary_matches_higher() {
        let exact_prefix = fuzzy_match("ghost", "Ghostty Terminal").expect("should match");
        let scattered = fuzzy_match("ghost", "General Host Tools").expect("should match");
        assert!(exact_prefix.score > scattered.score);
        assert_eq!(exact_prefix.char_indices, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn returns_none_when_subsequence_missing() {
        assert!(fuzzy_match("xyz", "nautilus").is_none());
    }
}
