//! shibori (絞り) — narrowing a candidate list down to what was meant.
//!
//! # Why this crate exists
//!
//! Two published fleet crates exported the same signature —
//! `fuzzy_score(needle: &str, haystack: &str) -> Option<i32>` — with
//! **contradictory contracts**, and both test suites were green:
//!
//! | | `egaku::picker` | `praca::index` |
//! |---|---|---|
//! | case | always insensitive | smart-case (an uppercase char ⇒ precise) |
//! | terms | whole needle | whitespace-split, every term must match |
//! | alignment | greedy single pass | optimal (dynamic programming) |
//!
//! egaku's own doc comment named the relationship — *"the same ranking mado's
//! praca uses, copied here"* — so this was a declared copy that fell behind,
//! not two functions that merely resembled each other. Five repos are
//! downstream: banken and escriba routed through the greedy half, mado through
//! the optimal one, so `mado pr` matched in one picker and hard-missed in
//! another.
//!
//! Neither crate could adopt the other. egaku is a leaf widget crate and praca
//! carries a session model; `grep -rn egaku tear --include=Cargo.toml` returns
//! zero, and there was no crate beneath both. This is that crate.
//!
//! # The algorithm is praca's, unchanged
//!
//! [`align_score`] is lifted verbatim from `praca::index`. It is the better of
//! the two by construction: greedy scanning cannot see that a later alignment
//! scores higher, so it fails praca's own regression
//! (`score("ab", "ax_ab") > score("ab", "axxxb")`) by returning a tie.
//!
//! # What is *enhanced*: the policy is typed, not assumed
//!
//! The two contracts were not a bug and a fix — they are two defensible
//! answers that were never written down as choices. Here they are a value:
//!
//! ```
//! use shibori::{fuzzy_score, Policy};
//!
//! // praca's contract: an uppercase char makes the term precise.
//! assert!(fuzzy_score("API", "api", Policy::smart()).is_none());
//!
//! // egaku's contract: case never matters.
//! assert!(fuzzy_score("API", "api", Policy::insensitive()).is_some());
//! ```
//!
//! # Everyone standardises on praca's contract, and that is a change
//!
//! [`Policy::smart`] is the default and what every fleet consumer adopts. For
//! banken and escriba — previously on the greedy, always-insensitive half —
//! this is a deliberate **behaviour change, in three ways, all improvements**:
//!
//! - `mado pr` now finds `pr#7 fix mado`. Multi-term queries were a hard miss
//!   by construction before, because the whole needle including its space had
//!   to appear as one subsequence.
//! - An uppercase character now makes a term precise, so `API` stops matching
//!   `api`. The opt-in is the user typing a capital.
//! - Ranking improves: greedy scanning cannot see that a later alignment
//!   scores higher, so it returned a tie where the optimal walk prefers the
//!   contiguous match.
//!
//! Nothing that matched stops matching *for the same policy* — both alignments
//! require subsequence containment, and greedy leftmost scanning finds a
//! subsequence exactly when one exists, so the optimal walk's `Some`/`None`
//! verdict is identical. `optimal_and_greedy_agree_on_match_or_miss` pins
//! that across a corpus rather than asserting it in prose. What changes is the
//! *policy*, chosen deliberately, not the algorithm's verdict.

#![forbid(unsafe_code)]

/// How a term treats letter case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaseMode {
    /// An uppercase character anywhere in a term makes that term
    /// case-SENSITIVE; an all-lowercase term stays insensitive. The opt-in is
    /// the user typing a capital, so there is no surprise. praca's contract,
    /// and the fleet default.
    #[default]
    Smart,
    /// Case never matters. egaku's historical contract — preserved so a
    /// consumer can adopt this crate without changing what its users see.
    Insensitive,
}

/// How a needle is split into terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Terms {
    /// Split on whitespace; **every** term must match, and the score is their
    /// sum. Lets `mado pr` find `pr#7 fix mado` — the words need not be
    /// adjacent or ordered relative to each other.
    #[default]
    Whitespace,
    /// The needle is one term, whitespace included. egaku's historical
    /// contract: a space in the query is a literal space to match.
    Whole,
}

/// The scoring contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Policy {
    /// Case handling.
    pub case: CaseMode,
    /// Term splitting.
    pub terms: Terms,
}

impl Policy {
    /// praca's contract: smart-case, whitespace-split. The fleet default and
    /// the better answer — adopt it deliberately, not by accident.
    #[must_use]
    pub const fn smart() -> Self {
        Self { case: CaseMode::Smart, terms: Terms::Whitespace }
    }

    /// Always case-insensitive, whole needle — egaku's historical contract.
    ///
    /// **Not** what fleet consumers use; they are all on [`Self::smart`]. Kept
    /// as a named value for a surface that genuinely wants case-blind,
    /// space-literal matching, and so the contract egaku used to have is
    /// expressible rather than merely lost. If nothing reaches for it after a
    /// release or two, delete it.
    #[must_use]
    pub const fn insensitive() -> Self {
        Self { case: CaseMode::Insensitive, terms: Terms::Whole }
    }

    /// Case-insensitive, but still whitespace-split.
    #[must_use]
    pub const fn insensitive_terms() -> Self {
        Self { case: CaseMode::Insensitive, terms: Terms::Whitespace }
    }
}

/// Score `needle` against `haystack` under `policy`.
///
/// `Some(score)` when every term is a subsequence of the haystack; higher is
/// better. `None` on a miss. An empty or whitespace-only needle scores `0`
/// against anything — callers route the empty-query case to frecency or
/// insertion order before reaching here.
#[must_use]
pub fn fuzzy_score(needle: &str, haystack: &str, policy: Policy) -> Option<i32> {
    let needle = needle.trim();
    if needle.is_empty() {
        return Some(0);
    }
    // Keep BOTH cases of the haystack: an insensitive term aligns against the
    // lowercased copy, a sensitive one against the original.
    let hay_orig: Vec<char> = haystack.chars().collect();
    let hay_lc: Vec<char> = haystack.to_lowercase().chars().collect();

    let terms: Vec<&str> = match policy.terms {
        Terms::Whitespace => needle.split_whitespace().collect(),
        Terms::Whole => vec![needle],
    };

    let mut total = 0i32;
    let mut saw_term = false;
    for term in terms {
        if term.is_empty() {
            continue;
        }
        saw_term = true;
        let sensitive = match policy.case {
            CaseMode::Smart => term.chars().any(char::is_uppercase),
            CaseMode::Insensitive => false,
        };
        let (n, hay): (Vec<char>, &[char]) = if sensitive {
            (term.chars().collect(), &hay_orig)
        } else {
            (term.to_lowercase().chars().collect(), &hay_lc)
        };
        total += align_score(&n, hay)?; // any term missing → whole miss
    }
    if !saw_term {
        return Some(0);
    }
    // Light length penalty, applied once: a tighter haystack wins ties.
    let m = i32::try_from(hay_orig.len()).unwrap_or(i32::MAX);
    Some(total - m / 16)
}

/// Maximum-scoring subsequence alignment of one term `n` against a haystack
/// `hay` — both already case-folded the same way by the caller (smart-case:
/// both lowercased, or both original). Returns the **raw** score (no length
/// penalty — the caller applies that once across all terms), or `None` if `n`
/// is not a subsequence of `hay`.
fn align_score(n: &[char], hay: &[char]) -> Option<i32> {
    let m = hay.len();
    if m < n.len() || n.is_empty() {
        return if n.is_empty() { Some(0) } else { None };
    }

    const MATCH: i32 = 1;
    const CONSEC: i32 = 4;
    const BOUNDARY: i32 = 6;
    const FIRST: i32 = 8;
    // Sentinel for "no alignment reaches this cell" — small enough that adding
    // a bonus to it can never overtake a real score, large enough not to wrap.
    const MISS: i32 = i32::MIN / 4;

    let is_sep = |c: char| matches!(c, '/' | '-' | '_' | '.' | ' ');
    let boundary_bonus = |j: usize| -> i32 {
        if j == 0 {
            FIRST
        } else if is_sep(hay[j - 1]) {
            BOUNDARY
        } else {
            0
        }
    };

    // `prev[j]` = best score aligning the term prefix processed so far with
    // its last char placed at `hay[j]`. Row 0 = the first term char.
    let mut prev = vec![MISS; m];
    let mut curr = vec![MISS; m];
    for (j, &hc) in hay.iter().enumerate() {
        if hc == n[0] {
            prev[j] = MATCH + boundary_bonus(j);
        }
    }
    for i in 1..n.len() {
        curr.iter_mut().for_each(|c| *c = MISS);
        // Best `prev[k]` for k ≤ j-2 (a non-contiguous predecessor), grown as
        // j sweeps up. A contiguous predecessor is `prev[j-1] + CONSEC`.
        let mut best_non_contig = MISS;
        for j in i..m {
            if j >= 2 {
                best_non_contig = best_non_contig.max(prev[j - 2]);
            }
            if hay[j] == n[i] {
                let mut pred = best_non_contig;
                if prev[j - 1] > MISS / 2 {
                    pred = pred.max(prev[j - 1] + CONSEC);
                }
                if pred > MISS / 2 {
                    curr[j] = pred + MATCH + boundary_bonus(j);
                }
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    let best = prev.iter().copied().max().unwrap_or(MISS);
    if best <= MISS / 2 {
        None
    } else {
        Some(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// egaku's greedy scan, verbatim, as the ORACLE for the match/miss
    /// property below. Kept here rather than referenced so the property is
    /// checked against what actually shipped, not a paraphrase of it.
    fn greedy_is_match(needle: &str, haystack: &str) -> bool {
        let needle = needle.to_lowercase();
        let n: Vec<char> = needle.chars().collect();
        if n.is_empty() {
            return true;
        }
        let hay: Vec<char> = haystack.to_lowercase().chars().collect();
        let mut ni = 0usize;
        for &hc in &hay {
            if ni < n.len() && hc == n[ni] {
                ni += 1;
            }
        }
        ni == n.len()
    }

    /// **THE PROPERTY THAT MAKES THE SWITCH SAFE.** Optimal alignment and the
    /// greedy scan disagree about *scores* — that is the improvement — but
    /// they must never disagree about whether there is a match at all. Both
    /// require subsequence containment, and greedy leftmost scanning finds a
    /// subsequence exactly when one exists.
    ///
    /// Checked under the insensitive/whole policy, which is the one that
    /// isolates the ALGORITHM from the policy change.
    #[test]
    fn optimal_and_greedy_agree_on_match_or_miss() {
        let needles = [
            "", "a", "ab", "abc", "xyz", "mado", "api", "ff", "z", "aa", ".rs",
            "cfg", "test", "qqq", "a-b", "s r c",
        ];
        let haystacks = [
            "", "a", "ab", "abc", "axxxb", "ax_ab", "mado/src/main.rs",
            "api.rs", "APEX", "config/default.toml", "Cargo.toml",
            "src/lib.rs", "a-b-c", "ZZZ", "ffi", "The Quick Brown Fox",
        ];
        for n in needles {
            for h in haystacks {
                let optimal = fuzzy_score(n, h, Policy::insensitive()).is_some();
                let greedy = greedy_is_match(n, h);
                assert_eq!(
                    optimal, greedy,
                    "verdict differs for needle={n:?} haystack={h:?}: \
                     optimal={optimal} greedy={greedy} — the algorithms may \
                     disagree on ranking, never on whether it matched",
                );
            }
        }
    }

    /// **Improvement 1: multi-term queries.** This was a hard miss by
    /// construction in the greedy/whole half — banken and escriba users typing
    /// two words got zero rows while mado matched.
    #[test]
    fn a_two_term_query_now_matches_out_of_order() {
        assert!(fuzzy_score("mado pr", "pr#7 fix mado", Policy::smart()).is_some());
        // ...and the old contract genuinely could not: the space is literal.
        assert!(fuzzy_score("mado pr", "pr#7 fix mado", Policy::insensitive()).is_none());
    }

    /// **Improvement 2: smart-case.** An uppercase character makes the term
    /// precise; the opt-in is the user typing a capital.
    #[test]
    fn an_uppercase_term_becomes_precise() {
        assert!(fuzzy_score("API", "api", Policy::smart()).is_none());
        assert!(fuzzy_score("API", "API_KEY", Policy::smart()).is_some());
        // An all-lowercase term stays forgiving.
        assert!(fuzzy_score("api", "API_KEY", Policy::smart()).is_some());
    }

    /// **Improvement 3: ranking.** Greedy scanning cannot see that a later
    /// alignment scores higher, so it returns a tie where contiguity should
    /// win. This is praca's own regression test.
    #[test]
    fn a_contiguous_match_outranks_a_scattered_one() {
        let contiguous = fuzzy_score("ab", "ax_ab", Policy::smart()).expect("matches");
        let scattered = fuzzy_score("ab", "axxxb", Policy::smart()).expect("matches");
        assert!(
            contiguous > scattered,
            "contiguous={contiguous} scattered={scattered} — the optimal walk \
             must prefer the contiguous alignment; greedy returned a tie",
        );
    }

    /// The policy is a VALUE, which is the enhancement. Two contracts that
    /// were previously an accident of which copy you linked are now a choice
    /// the call site makes visibly.
    #[test]
    fn the_two_contracts_are_expressible_and_differ() {
        assert_eq!(Policy::default(), Policy::smart());
        assert_ne!(Policy::smart(), Policy::insensitive());
        // Same inputs, different contracts, different answers — on purpose.
        assert!(fuzzy_score("API", "api", Policy::insensitive()).is_some());
        assert!(fuzzy_score("API", "api", Policy::smart()).is_none());
    }

    /// An empty or whitespace-only needle matches everything with score 0, in
    /// every policy — callers route that case to frecency before arriving.
    #[test]
    fn an_empty_needle_matches_everything() {
        for p in [Policy::smart(), Policy::insensitive(), Policy::insensitive_terms()] {
            assert_eq!(fuzzy_score("", "anything", p), Some(0));
            assert_eq!(fuzzy_score("   ", "anything", p), Some(0));
        }
    }

    /// A term that is missing sinks the whole query — `all` semantics, not
    /// `any`. Otherwise adding a word could widen the result set.
    #[test]
    fn every_term_must_match() {
        assert!(fuzzy_score("src lib", "src/lib.rs", Policy::smart()).is_some());
        assert!(fuzzy_score("src nope", "src/lib.rs", Policy::smart()).is_none());
    }

    /// A tighter haystack wins ties — the length penalty, applied once across
    /// all terms rather than per term.
    #[test]
    fn a_tighter_haystack_wins() {
        let tight = fuzzy_score("lib", "lib.rs", Policy::smart()).expect("m");
        let buried = fuzzy_score("lib", "a/very/long/path/to/lib.rs", Policy::smart()).expect("m");
        assert!(tight > buried, "tight={tight} buried={buried}");
    }

    /// Non-ASCII must not panic or mis-index — the algorithm walks chars, and
    /// a multi-byte haystack is the case a byte-indexed version gets wrong.
    #[test]
    fn multibyte_input_is_walked_by_char() {
        assert!(fuzzy_score("絞", "絞り値", Policy::smart()).is_some());
        assert!(fuzzy_score("ri", "絞り", Policy::smart()).is_none());
        assert!(fuzzy_score("café", "le café noir", Policy::smart()).is_some());
    }
}
