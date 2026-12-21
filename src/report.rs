//! Proven settings: a lookup over `caiu`'s summary of the run and event journals.
//!
//! The rules are `caiu`'s, the one place that joins runs with what `caie` recorded: a
//! `LAND` verdict is a reviewer's word and only an outcome the factory reported proves a
//! landing, a piece counts once however many attempts it took, and a cost nobody
//! reported is unknown, never 0. Nothing here ranks, scores or selects.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;
pub use caiu::report::{Summary, SummaryRow};
use serde::{Deserialize, Serialize};

use crate::profile::Profiles;

/// Reference to a declared `(kind, tier, account, model)` candidate with a proven row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProvenRef {
    pub kind: String,
    pub tier: String,
    pub account: String,
    pub model: String,
}

/// One row per `(kind, tier, offer)` from the run journal, the eval results and the event
/// journals; a file that does not exist holds nothing. [`Summary`] also counts what no
/// row could take.
pub fn summarise(runs: &Path, results: &Path, events: &[&Path]) -> Result<Summary> {
    caiu::report::summarize_sources(runs, results, events)
}

/// A row is proven when a piece the factory reported landed was landed by one of its
/// attempts.
pub fn is_proven(row: &SummaryRow) -> bool {
    row.landed_orders >= 1
}

/// Every `(kind, tier, account, model)` candidate declared in `profiles.kinds` that has a
/// proven row, sorted and deduplicated.
pub fn proven_candidates(profiles: &Profiles, rows: &[SummaryRow]) -> Vec<ProvenRef> {
    let mut out = BTreeSet::new();
    for kp in profiles.kinds.values() {
        for tier in &kp.tiers {
            for cand in &tier.candidates {
                let proven = rows.iter().any(|row| {
                    is_proven(row)
                        && row.kind == kp.kind
                        && row.tier == tier.id
                        && row.account == cand.account
                        && row.model == cand.model
                });
                if proven {
                    out.insert(ProvenRef {
                        kind: kp.kind.clone(),
                        tier: tier.id.clone(),
                        account: cand.account.clone(),
                        model: cand.model.clone(),
                    });
                }
            }
        }
    }
    out.into_iter().collect()
}

/// A text table with a header and one line per row. `cost_per_landed` is over the pieces
/// started with the offer (`-` when unknown); `cost_unknown` counts the closed pieces
/// left out of it for want of a cost.
pub fn render_table(rows: &[SummaryRow]) -> String {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            vec![
                row.kind.clone(),
                row.tier.clone(),
                row.offer.clone(),
                row.attempts.to_string(),
                row.landed_orders.to_string(),
                row.cost_per_landed_when_started_here
                    .map_or_else(|| "-".to_string(), |cost| format!("{cost:.4}")),
                row.closed_pieces_cost_unknown_started_here.to_string(),
            ]
        })
        .collect();
    caiu::table::render(
        &[
            "kind",
            "tier",
            "offer",
            "attempts",
            "landed",
            "cost_per_landed",
            "cost_unknown",
        ],
        &cells,
    )
}
