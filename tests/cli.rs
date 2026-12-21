use std::path::Path;
use std::process::{Command, Output};

fn caip(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caip"))
        .args(args)
        .arg("--profiles")
        .arg(dir)
        .output()
        .expect("run caip")
}

fn data() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/data"))
}

#[test]
fn the_shipped_data_checks_and_lists() {
    assert!(caip(&["check"], data()).status.success());

    let out = caip(&["kinds", "--shape", "act", "--json"], data());
    assert!(out.status.success());
    let kinds: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).expect("json");
    assert!(!kinds.is_empty());
    assert!(kinds.iter().all(|k| k["shape"] == "act"));

    let out = caip(&["order", "--json"], data());
    let order: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    assert!(
        order["account_order"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    );
}

#[test]
fn a_missing_file_is_2_and_bad_data_or_an_unknown_shape_is_1() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert_eq!(caip(&["check"], dir.path()).status.code(), Some(2));
    std::fs::write(dir.path().join("kinds.toml"), "kind = []\n").expect("write");
    assert_eq!(caip(&["check"], dir.path()).status.code(), Some(1));
    let out = caip(&["kinds", "--shape", "nothing"], data());
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}
