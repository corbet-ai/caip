use std::collections::BTreeMap;

use caip::{
    KindProfile, ProfileCandidate, ProfileOrder, Profiles, ProvenRef, RunRecord, TierProfile,
    TierSettings, Verdict, VerdictRecord, is_proven, proven_candidates, render_table, summarise,
};

fn run(
    order_id: &str,
    kind: &str,
    tier: &str,
    account: &str,
    model: &str,
    pass: bool,
    cost: Option<f64>,
) -> RunRecord {
    RunRecord {
        order_id: order_id.to_string(),
        kind: kind.to_string(),
        tier: tier.to_string(),
        account: account.to_string(),
        model: model.to_string(),
        pass,
        cost,
        tokens_in: Some(100),
        tokens_out: Some(50),
    }
}

fn verdict(order_id: &str, v: Verdict) -> VerdictRecord {
    VerdictRecord {
        order_id: order_id.to_string(),
        verdict: v,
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
fn empty_inputs_produce_empty_rows_and_header_only_table() {
    let rows = summarise(&[], &[]);
    assert!(rows.is_empty());

    let table = render_table(&rows);
    assert_eq!(
        table,
        "kind  tier  account  model  attempts  landed  fixed  cost_known  cost_per_landed"
    );
    assert_eq!(table.lines().count(), 1);
}

#[test]
fn landed_and_fixed_cost_per_landed() {
    let runs = vec![
        run("o-1", "kind-x", "fast", "acc-a", "mdl-1", true, Some(1.25)),
        run("o-2", "kind-x", "fast", "acc-b", "mdl-2", true, Some(0.50)),
    ];
    let verdicts = vec![verdict("o-1", Verdict::Land), verdict("o-2", Verdict::Fix)];

    let rows = summarise(&runs, &verdicts);
    assert_eq!(rows.len(), 2);

    assert_eq!(rows[0].account, "acc-a");
    assert_eq!(rows[0].attempts, 1);
    assert_eq!(rows[0].landed, 1);
    assert_eq!(rows[0].fixed, 0);
    assert!((rows[0].cost_known - 1.25).abs() < 1e-12);
    assert!((rows[0].cost_per_landed.unwrap() - 1.25).abs() < 1e-12);
    assert!(is_proven(&rows[0]));

    assert_eq!(rows[1].account, "acc-b");
    assert_eq!(rows[1].attempts, 1);
    assert_eq!(rows[1].landed, 0);
    assert_eq!(rows[1].fixed, 1);
    assert!((rows[1].cost_known - 0.50).abs() < 1e-12);
    assert_eq!(rows[1].cost_per_landed, None);
    assert!(!is_proven(&rows[1]));
}

#[test]
fn unknown_cost_counted_and_excluded_never_invented() {
    let runs = vec![
        run("o-1", "kind-x", "fast", "acc-a", "mdl-1", true, None),
        run("o-2", "kind-x", "fast", "acc-a", "mdl-1", true, Some(2.0)),
        run("o-3", "kind-x", "fast", "acc-a", "mdl-1", false, None),
    ];
    let verdicts = vec![
        verdict("o-1", Verdict::Land),
        verdict("o-2", Verdict::Land),
        verdict("o-3", Verdict::Fix),
    ];

    let rows = summarise(&runs, &verdicts);
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!(r.attempts, 3);
    assert_eq!(r.landed, 2);
    assert_eq!(r.fixed, 1);
    assert_eq!(r.cost_unknown_count, 2);
    assert!((r.cost_known - 2.0).abs() < 1e-12);
    assert!((r.cost_per_landed.unwrap() - 1.0).abs() < 1e-12);
}

#[test]
fn order_without_verdict_counts_in_attempts_only() {
    let runs = vec![
        run("o-1", "kind-x", "fast", "acc-a", "mdl-1", true, Some(1.0)),
        run("o-2", "kind-x", "fast", "acc-a", "mdl-1", false, Some(0.5)),
    ];
    let verdicts = vec![verdict("o-1", Verdict::Land)];

    let rows = summarise(&runs, &verdicts);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attempts, 2);
    assert_eq!(rows[0].landed, 1);
    assert_eq!(rows[0].fixed, 0);
    assert!((rows[0].cost_known - 1.5).abs() < 1e-12);
    assert!((rows[0].cost_per_landed.unwrap() - 1.5).abs() < 1e-12);
}

#[test]
fn duplicate_verdicts_last_wins() {
    let runs = vec![
        run("o-1", "kind-x", "fast", "acc-a", "mdl-1", true, Some(1.0)),
        run("o-2", "kind-x", "fast", "acc-a", "mdl-1", true, Some(2.0)),
    ];
    let verdicts = vec![
        verdict("o-1", Verdict::Fix),
        verdict("o-1", Verdict::Land),
        verdict("o-2", Verdict::Land),
        verdict("o-2", Verdict::Fix),
    ];

    let rows = summarise(&runs, &verdicts);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attempts, 2);
    assert_eq!(rows[0].landed, 1);
    assert_eq!(rows[0].fixed, 1);
    assert!((rows[0].cost_per_landed.unwrap() - 3.0).abs() < 1e-12);
}

#[test]
fn proven_candidates_filters_to_declared_and_sorts_deduped() {
    let profiles = make_profiles(&[
        ("kind-y", "deep", &[("acc-b", "mdl-2"), ("acc-a", "mdl-1")]),
        ("kind-x", "fast", &[("acc-b", "mdl-1"), ("acc-a", "mdl-2")]),
    ]);

    let runs = vec![
        // Declared and landed (appears twice in profiles or runs; should dedup).
        run("o-1", "kind-y", "deep", "acc-b", "mdl-2", true, Some(1.0)),
        run("o-2", "kind-x", "fast", "acc-b", "mdl-1", true, Some(1.0)),
        run("o-3", "kind-y", "deep", "acc-a", "mdl-1", true, Some(1.0)),
        // Declared but only FIX -> not proven.
        run("o-4", "kind-x", "fast", "acc-a", "mdl-2", false, Some(0.5)),
        // Undeclared kind/model with LAND -> kept in summarise, ignored in proven_candidates.
        run("o-5", "kind-z", "fast", "acc-a", "mdl-9", true, Some(0.2)),
        run(
            "o-6",
            "kind-x",
            "fast",
            "acc-a",
            "mdl-unlisted",
            true,
            Some(0.2),
        ),
    ];
    let verdicts = vec![
        verdict("o-1", Verdict::Land),
        verdict("o-2", Verdict::Land),
        verdict("o-3", Verdict::Land),
        verdict("o-4", Verdict::Fix),
        verdict("o-5", Verdict::Land),
        verdict("o-6", Verdict::Land),
    ];

    let rows = summarise(&runs, &verdicts);
    assert!(rows.iter().any(|r| r.kind == "kind-z" && r.landed == 1));
    assert!(
        rows.iter()
            .any(|r| r.model == "mdl-unlisted" && r.landed == 1)
    );

    let proven = proven_candidates(&profiles, &rows);
    assert_eq!(
        proven,
        vec![
            ProvenRef {
                kind: "kind-x".to_string(),
                tier: "fast".to_string(),
                account: "acc-b".to_string(),
                model: "mdl-1".to_string(),
            },
            ProvenRef {
                kind: "kind-y".to_string(),
                tier: "deep".to_string(),
                account: "acc-a".to_string(),
                model: "mdl-1".to_string(),
            },
            ProvenRef {
                kind: "kind-y".to_string(),
                tier: "deep".to_string(),
                account: "acc-b".to_string(),
                model: "mdl-2".to_string(),
            },
        ]
    );
}

#[test]
fn summarise_multi_row_sort_order_and_table_rendering() {
    let runs = vec![
        run("o-4", "kind-b", "fast", "acc-a", "mdl-1", true, Some(2.0)),
        run("o-3", "kind-a", "slow", "acc-a", "mdl-1", false, Some(0.25)),
        run("o-2", "kind-a", "fast", "acc-b", "mdl-2", true, Some(1.5)),
        run("o-1", "kind-a", "fast", "acc-a", "mdl-2", true, Some(0.75)),
        run("o-0", "kind-a", "fast", "acc-a", "mdl-1", true, Some(3.0)),
    ];
    let verdicts = vec![
        verdict("o-0", Verdict::Land),
        verdict("o-1", Verdict::Land),
        verdict("o-2", Verdict::Land),
        verdict("o-3", Verdict::Fix),
        verdict("o-4", Verdict::Land),
    ];

    let rows = summarise(&runs, &verdicts);
    let keys: Vec<(&str, &str, &str, &str)> = rows
        .iter()
        .map(|r| {
            (
                r.kind.as_str(),
                r.tier.as_str(),
                r.account.as_str(),
                r.model.as_str(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        vec![
            ("kind-a", "fast", "acc-a", "mdl-1"),
            ("kind-a", "fast", "acc-a", "mdl-2"),
            ("kind-a", "fast", "acc-b", "mdl-2"),
            ("kind-a", "slow", "acc-a", "mdl-1"),
            ("kind-b", "fast", "acc-a", "mdl-1"),
        ]
    );

    // Exact table rendering for a 2-row fixture (one LAND, one FIX -> '-').
    let two_rows = summarise(
        &[
            run("o-a", "kind-x", "fast", "acc-a", "mdl-1", true, Some(1.5)),
            run("o-b", "kind-x", "fast", "acc-b", "mdl-2", false, Some(0.25)),
        ],
        &[verdict("o-a", Verdict::Land), verdict("o-b", Verdict::Fix)],
    );
    let table = render_table(&two_rows);
    let expected = concat!(
        "kind    tier  account  model  attempts  landed  fixed  cost_known  cost_per_landed\n",
        "kind-x  fast  acc-a    mdl-1         1       1      0        1.50           1.5000\n",
        "kind-x  fast  acc-b    mdl-2         1       0      1        0.25                -",
    );
    assert_eq!(table, expected);

    // ProvenRow also serialises directly via serde_json.
    let json = serde_json::to_string(&two_rows).unwrap();
    assert!(json.contains("\"cost_per_landed\":1.5"));
    assert!(json.contains("\"cost_per_landed\":null"));
}

#[test]
fn wire_names_round_trip_with_serde_json() {
    let rec = run("o-9", "kind-x", "fast", "acc-a", "mdl-1", true, Some(0.42));
    let rec_json = serde_json::to_string(&rec).unwrap();
    assert!(rec_json.contains("\"order_id\":\"o-9\""), "{rec_json}");
    assert!(rec_json.contains("\"pass\":true"), "{rec_json}");
    assert!(rec_json.contains("\"cost\":0.42"), "{rec_json}");
    assert!(rec_json.contains("\"tokens_in\":100"), "{rec_json}");
    assert!(rec_json.contains("\"tokens_out\":50"), "{rec_json}");

    let rec_back: RunRecord = serde_json::from_str(&rec_json).unwrap();
    assert_eq!(rec_back, rec);

    // Also accepts raw journal lines carrying extra cai-u fields and omitted optionals.
    let raw_journal = r#"{"ts":1,"kind":"kind-x","tier":"fast","account":"acc-a","model":"mdl-1","order_id":"o-9","pass":false,"seconds":1.2}"#;
    let parsed_raw: RunRecord = serde_json::from_str(raw_journal).unwrap();
    assert_eq!(parsed_raw.cost, None);
    assert_eq!(parsed_raw.tokens_in, None);
    assert_eq!(parsed_raw.tokens_out, None);
    assert!(!parsed_raw.pass);

    let v_land = verdict("o-9", Verdict::Land);
    let land_json = serde_json::to_string(&v_land).unwrap();
    assert!(land_json.contains("\"LAND\""), "{land_json}");
    assert_eq!(
        serde_json::from_str::<VerdictRecord>(&land_json).unwrap(),
        v_land
    );

    let v_fix = verdict("o-9", Verdict::Fix);
    let fix_json = serde_json::to_string(&v_fix).unwrap();
    assert!(fix_json.contains("\"FIX\""), "{fix_json}");
    assert_eq!(
        serde_json::from_str::<VerdictRecord>(&fix_json).unwrap(),
        v_fix
    );

    // Also accepts raw cai-e verdict event lines carrying `by` and `ts`.
    let raw_event = r#"{"order_id":"o-9","verdict":"LAND","by":"rev-a","ts":100}"#;
    let parsed_event: VerdictRecord = serde_json::from_str(raw_event).unwrap();
    assert_eq!(parsed_event, v_land);
}
