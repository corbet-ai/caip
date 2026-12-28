use std::collections::BTreeMap;
use std::path::PathBuf;

use caip::{
    KindProfile, ProfileCandidate, ProfileOrder, Profiles, ProvenRef, Summary, TierProfile,
    TierSettings, is_proven, proven_candidates, render_table, summarise,
};
use serde_json::json;

/// The journals of one test, written with their owners' own appends.
struct Journals {
    dir: tempfile::TempDir,
}

impl Journals {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp dir"),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn run(
        &self,
        piece: &str,
        attempt: u8,
        (kind, tier, model): (&str, &str, &str),
        account: &str,
        pass: bool,
        cost: Option<f64>,
    ) {
        let record = serde_json::from_value(json!({
            "ts": 100 + u64::from(attempt), "kind": kind, "tier": tier, "bucket": kind,
            "account": account, "source": account, "model": model, "attempt": attempt,
            "order_id": format!("o-{piece}"), "slice_id": format!("sl-{piece}"),
            "request_id": format!("req-{piece}-{attempt}"), "pass": pass, "winner": pass,
            "seconds": 1.0, "cost": cost,
        }))
        .expect("run record");
        caiu::append(&self.path("runs.jsonl"), &record).expect("append run");
    }

    fn land(&self, piece: &str, attempt: u8) {
        let outcome: caie::OutcomeEvent = serde_json::from_value(json!({
            "version": 1, "event": "outcome", "order_id": format!("o-{piece}"),
            "slice_id": format!("sl-{piece}"), "request_id": format!("req-{piece}-{attempt}"),
            "landed_commit": "3".repeat(40), "ts": 200,
        }))
        .expect("outcome");
        caie::record_outcome(&self.path("events.jsonl"), &outcome, 200).expect("record outcome");
    }

    fn verdict_land(&self, piece: &str, attempt: u8) {
        let mut verdict =
            caie::VerdictEvent::new("LAND", "reviewer@git.example.org", 150).expect("verdict");
        verdict.order_id = Some(format!("o-{piece}"));
        verdict.slice_id = Some(format!("sl-{piece}"));
        verdict.request_id = Some(format!("req-{piece}-{attempt}"));
        verdict.base = Some("1".repeat(40));
        verdict.tip = Some("2".repeat(40));
        verdict.maker = Some("maker".into());
        verdict.session_id = Some("session".into());
        caie::append_verdict(&self.path("events.jsonl"), &verdict).expect("append verdict");
    }

    fn summary(&self) -> Summary {
        let summary = summarise(
            &self.path("runs.jsonl"),
            &self.path("results.jsonl"),
            &[&self.path("events.jsonl")],
        )
        .expect("summarise");
        assert_eq!(summary.broken_lines, []);
        summary
    }
}

type TierSpec<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

fn make_profiles(entries: &[TierSpec<'_>]) -> Profiles {
    let mut kinds = BTreeMap::new();
    for (kind, tier, cands) in entries {
        let kp = kinds
            .entry((*kind).to_string())
            .or_insert_with(|| KindProfile {
                kind: (*kind).to_string(),
                description: String::new(),
                default_tier: (*tier).to_string(),
                tiers: Vec::new(),
                as_of: None,
                source: None,
            });
        kp.tiers.push(TierProfile {
            id: (*tier).to_string(),
            label: String::new(),
            status: "declared".to_string(),
            settings: TierSettings {
                tools: None,
                min_context_tokens: None,
                effort: None,
                timeout_secs: None,
                status: "declared".to_string(),
            },
            candidates: cands
                .iter()
                .map(|(account, model)| ProfileCandidate {
                    account: (*account).to_string(),
                    model: (*model).to_string(),
                    access: None,
                    status: "declared".to_string(),
                })
                .collect(),
        });
    }
    Profiles {
        order: ProfileOrder {
            status: "declared".to_string(),
            account_order: vec!["acc-a".to_string(), "acc-b".to_string()],
        },
        kinds,
        kinds_vocab: Vec::new(),
    }
}

#[test]
fn absent_journals_give_no_rows_and_a_header_only_table() {
    let summary = Journals::new().summary();
    assert!(summary.rows.is_empty());
    assert_eq!(render_table(&summary.rows).lines().count(), 1);
}

#[test]
fn a_land_verdict_proves_nothing_until_the_factory_reports_the_landing() {
    let journals = Journals::new();
    journals.run("a", 1, ("act", "fast", "m1"), "acc", true, Some(0.5));
    journals.verdict_land("a", 1);
    assert!(!is_proven(&journals.summary().rows[0]));

    journals.land("a", 1);
    assert!(is_proven(&journals.summary().rows[0]));
}

#[test]
fn a_piece_of_two_attempts_lands_once() {
    let journals = Journals::new();
    journals.run("a", 1, ("act", "fast", "m1"), "acc", false, Some(0.25));
    journals.run("a", 2, ("act", "fast", "m1"), "acc", true, Some(0.5));
    journals.land("a", 2);
    let rows = journals.summary().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].total_runs, rows[0].landed_orders), (2, 1));
    assert_eq!(rows[0].cost_per_landed_when_started_here, Some(0.75));
}

#[test]
fn an_unreported_cost_is_unknown_never_zero() {
    let journals = Journals::new();
    journals.run("a", 1, ("act", "fast", "m1"), "acc", true, None);
    journals.land("a", 1);
    let rows = journals.summary().rows;
    assert!(is_proven(&rows[0]));
    assert_eq!(rows[0].cost_per_landed_when_started_here, None);
    assert_eq!(rows[0].closed_pieces_cost_unknown_started_here, 1);
    let table = render_table(&rows);
    let cells: Vec<&str> = table.lines().nth(1).unwrap().split_whitespace().collect();
    assert_eq!(cells, ["act", "fast", "acc/m1", "1", "1", "-", "1"]);
}

#[test]
fn proven_candidates_are_the_declared_ones_with_a_landing_sorted_and_once() {
    let journals = Journals::new();
    for (piece, account) in [
        ("a", "zed"),
        ("b", "acc"),
        ("c", "acc"),
        ("d", "undeclared"),
    ] {
        journals.run(piece, 1, ("act", "fast", "m1"), account, true, Some(0.1));
        journals.land(piece, 1);
    }
    journals.run("e", 1, ("act", "fast", "m1"), "unlanded", true, Some(0.1));
    journals.run("f", 1, ("planning", "fast", "m1"), "acc", true, Some(0.1));
    let profiles = make_profiles(&[
        (
            "act",
            "fast",
            &[
                ("zed", "m1"),
                ("acc", "m1"),
                ("acc", "m1"),
                ("acc", "m2"),
                ("unlanded", "m1"),
            ],
        ),
        ("act", "slow", &[("acc", "m1")]),
        ("planning", "fast", &[("acc", "m1")]),
    ]);
    let found = proven_candidates(&profiles, &journals.summary().rows);
    let want = |account: &str| ProvenRef {
        kind: "act".into(),
        tier: "fast".into(),
        account: account.into(),
        model: "m1".into(),
    };
    assert_eq!(found, [want("acc"), want("zed")]);
}
