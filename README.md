# shibori (絞り)

**Narrowing a candidate list down to what was meant.**

```rust
use shibori::{fuzzy_score, Policy};

fuzzy_score("mado pr", "pr#7 fix mado", Policy::smart())  // Some(_) — terms need not be adjacent
fuzzy_score("API", "api", Policy::smart())                // None — an uppercase char is precise
fuzzy_score("API", "api", Policy::insensitive())          // Some(_) — case-blind contract
```

## Why

Two published fleet crates exported the same signature with **contradictory
contracts**, and both test suites were green:

| | `egaku::picker` | `praca::index` |
|---|---|---|
| case | always insensitive | smart-case |
| terms | whole needle | whitespace-split |
| alignment | greedy single pass | optimal (DP) |

egaku's own doc comment named it — *"the same ranking mado's praca uses, copied
here"* — so this was a declared copy that fell behind. `mado pr` matched in
mado's picker and hard-missed in banken's.

Neither could adopt the other: egaku is a leaf widget crate, praca carries a
session model, and there was no crate beneath both. This is that crate. The
algorithm is praca's, lifted unchanged.

## The enhancement: the contract is a value

The two behaviours were never wrong — they were two defensible answers nobody
wrote down as a choice. `Policy` makes the call site say which it wants.
`Policy::smart()` is the default and what every fleet consumer uses.

## What changes when you adopt it

For a caller coming off the greedy/insensitive half, three deliberate
improvements: multi-term queries match, an uppercase character makes a term
precise, and contiguous alignments outrank scattered ones.

What does *not* change is the verdict for a given policy — both alignments
require subsequence containment, and greedy leftmost scanning finds a
subsequence exactly when one exists. `optimal_and_greedy_agree_on_match_or_miss`
checks that across a corpus.

## License

MIT
