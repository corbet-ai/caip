//! Pure reporting of proven settings and cost per landed result.
//!
//! Joins [`RunRecord`] rows (mirrored from `cai-u`) with [`VerdictRecord`]
//! verdicts (mirrored from `cai-e`) by `order_id`, aggregating attempts,
//! `LAND`/`FIX` outcomes, and known vs. unknown costs per
//! `(kind, tier, account, model)`.
//!
//! This module is pure (no filesystem, env, clock, or network access) and does
//! not rank, score, or select models or accounts.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::profile::Profiles;

/// One run record mirrored from the `cai-u` run journal (`runs.jsonl`).
///
/// Unlike the raw journal, which stores `kind`, `tier`, and `account` as
/// `Option<String>` for legacy rows, this pure summariser requires them as
/// `String` because a run without `(kind, tier, account)` cannot be grouped.
/// `cost`, `tokens_in`, and `tokens_out` remain `Option` so unknown values are
/// preserved and never invented.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub order_id: String,
    pub kind: String,
    pub tier: String,
    pub account: String,
    pub model: String,
    pub pass: bool,
    #[serde(default)]
    pub cost: Option<f64>,
    #[serde(default)]
    pub tokens_in: Option<u64>,
    #[serde(default)]
    pub tokens_out: Option<u64>,
}

/// Reviewer verdict on an order, matching `cai-e` wire strings (`"LAND"` / `"FIX"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    #[serde(rename = "LAND")]
    Land,
    #[serde(rename = "FIX")]
    Fix,
}

/// Verdict record joined by `order_id` against [`RunRecord`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictRecord {
    pub order_id: String,
    pub verdict: Verdict,
}

/// Aggregated outcome and cost summary for one `(kind, tier, account, model)` group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProvenRow {
    pub kind: String,
    pub tier: String,
    pub account: String,
    pub model: String,
    pub attempts: usize,
    pub landed: usize,
    pub fixed: usize,
    pub cost_known: f64,
    pub cost_unknown_count: usize,
    pub cost_per_landed: Option<f64>,
}

/// Reference to a declared `(kind, tier, account, model)` candidate with a proven row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProvenRef {
    pub kind: String,
    pub tier: String,
    pub account: String,
    pub model: String,
}

#[derive(Default)]
struct GroupAccum {
    attempts: usize,
    landed: usize,
    fixed: usize,
    cost_known: f64,
    cost_unknown_count: usize,
}

/// Join `runs` with `verdicts` by `order_id` and summarise outcomes per
/// `(kind, tier, account, model)`, sorted deterministically by that tuple.
///
/// - Duplicate verdicts for the same `order_id`: the last one in `verdicts` wins.
/// - Orders with no verdict count in `attempts` only.
/// - `cost_known` sums `cost` over all runs in the group where `cost` is `Some`;
///   `cost_unknown_count` counts `None`s without inventing a value.
/// - `cost_per_landed` is the group's total `cost_known` divided by `landed`
///   when `landed > 0` (so failed/fixed/unverdicted runs in the group remain in
///   the numerator), or `None` when `landed == 0`.
pub fn summarise(runs: &[RunRecord], verdicts: &[VerdictRecord]) -> Vec<ProvenRow> {
    let mut verdict_by_order: HashMap<&str, Verdict> = HashMap::new();
    for v in verdicts {
        verdict_by_order.insert(v.order_id.as_str(), v.verdict);
    }

    let mut groups: BTreeMap<(String, String, String, String), GroupAccum> = BTreeMap::new();
    for run in runs {
        let key = (
            run.kind.clone(),
            run.tier.clone(),
            run.account.clone(),
            run.model.clone(),
        );
        let acc = groups.entry(key).or_default();
        acc.attempts += 1;
        match verdict_by_order.get(run.order_id.as_str()) {
            Some(Verdict::Land) => acc.landed += 1,
            Some(Verdict::Fix) => acc.fixed += 1,
            None => {}
        }
        match run.cost {
            Some(c) => acc.cost_known += c,
            None => acc.cost_unknown_count += 1,
        }
    }

    groups
        .into_iter()
        .map(|((kind, tier, account, model), acc)| ProvenRow {
            kind,
            tier,
            account,
            model,
            attempts: acc.attempts,
            landed: acc.landed,
            fixed: acc.fixed,
            cost_known: acc.cost_known,
            cost_unknown_count: acc.cost_unknown_count,
            cost_per_landed: (acc.landed > 0).then(|| acc.cost_known / acc.landed as f64),
        })
        .collect()
}

/// Returns `true` iff `row.landed >= 1`.
///
/// This is `caip`'s definition of "proven" in this crate: at least one landed
/// run in the group (no arbitrary run-count threshold).
pub fn is_proven(row: &ProvenRow) -> bool {
    row.landed >= 1
}

/// Return every `(kind, tier, account, model)` candidate declared in
/// `profiles.kinds` that has a proven row in `rows`, sorted and deduplicated.
///
/// This is a lookup only — no score, no ranking, and no ordering by cost.
pub fn proven_candidates(profiles: &Profiles, rows: &[ProvenRow]) -> Vec<ProvenRef> {
    let proven_keys: HashSet<(&str, &str, &str, &str)> = rows
        .iter()
        .filter(|r| is_proven(r))
        .map(|r| {
            (
                r.kind.as_str(),
                r.tier.as_str(),
                r.account.as_str(),
                r.model.as_str(),
            )
        })
        .collect();

    let mut out = BTreeSet::new();
    for kp in profiles.kinds.values() {
        for tier in &kp.tiers {
            for cand in &tier.candidates {
                let key = (
                    kp.kind.as_str(),
                    tier.id.as_str(),
                    cand.account.as_str(),
                    cand.model.as_str(),
                );
                if proven_keys.contains(&key) {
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

/// Render a human-readable, deterministic table with a header row and one line
/// per [`ProvenRow`].
///
/// Columns: `kind`, `tier`, `account`, `model`, `attempts`, `landed`, `fixed`,
/// `cost_known` (2 decimals), `cost_per_landed` (4 decimals, or `-` when `None`).
pub fn render_table(rows: &[ProvenRow]) -> String {
    const HEADERS: [&str; 9] = [
        "kind",
        "tier",
        "account",
        "model",
        "attempts",
        "landed",
        "fixed",
        "cost_known",
        "cost_per_landed",
    ];
    const RIGHT_ALIGN: [bool; 9] = [false, false, false, false, true, true, true, true, true];

    let mut table_rows: Vec<[String; 9]> = Vec::with_capacity(1 + rows.len());
    table_rows.push(HEADERS.map(str::to_string));

    for row in rows {
        let cost_per_landed = match row.cost_per_landed {
            Some(v) => format!("{v:.4}"),
            None => "-".to_string(),
        };
        table_rows.push([
            row.kind.clone(),
            row.tier.clone(),
            row.account.clone(),
            row.model.clone(),
            row.attempts.to_string(),
            row.landed.to_string(),
            row.fixed.to_string(),
            format!("{:.2}", row.cost_known),
            cost_per_landed,
        ]);
    }

    let mut widths = [0usize; 9];
    for cells in &table_rows {
        for (i, cell) in cells.iter().enumerate() {
            widths[i] = widths[i].max(cell.len());
        }
    }

    let mut lines = Vec::with_capacity(table_rows.len());
    for cells in &table_rows {
        let mut line = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i > 0 {
                line.push_str("  ");
            }
            let w = widths[i];
            if RIGHT_ALIGN[i] {
                line.push_str(&format!("{cell:>w$}"));
            } else if i + 1 < cells.len() {
                line.push_str(&format!("{cell:<w$}"));
            } else {
                line.push_str(cell);
            }
        }
        lines.push(line);
    }
    lines.join("\n")
}
