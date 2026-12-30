use std::path::Path;

use caip::{account_rank, load_kinds_vocab, load_profiles};

#[test]
fn an_account_ranks_where_the_order_names_it() {
    let (_dir, root) = fixture_dir();
    std::fs::write(root.join("order.toml"), "account_order = [\"a\", \"b\"]\n").unwrap();
    let order = load_profiles(&root).unwrap().order;
    let ranks = ["a", "b", "c"].map(|account| account_rank(&order, account));
    assert_eq!(ranks, [Some(0), Some(1), None]);
}

const VOCAB_ONE: &str = r#"
[[kind]]
id = "kind-x"
label = "Kind X"
shape = "act"
modalities_in = ["text"]
modalities_out = ["text"]
origin = "ours"
why = "Invented fixture vocabulary entry."
"#;

fn write_profile(dir: &Path, name: &str, body: &str) {
    std::fs::write(dir.join("kinds").join(name), body).unwrap();
}

fn fixture_dir() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(root.join("kinds")).unwrap();
    std::fs::write(root.join("order.toml"), "account_order = [\"acc\"]\n").unwrap();
    std::fs::write(root.join("kinds.toml"), VOCAB_ONE).unwrap();
    (dir, root)
}

fn kind_toml(kind: &str, default_tier: &str, tiers: &str) -> String {
    format!("kind = \"{kind}\"\ndefault_tier = \"{default_tier}\"\n{tiers}")
}

const TIER_FAST: &str = r#"
[[tiers]]
id = "fast"
[tiers.settings]
[[tiers.candidates]]
account = "acc"
model = "m1"
"#;

#[test]
fn rejects_profile_kind_missing_from_vocab() {
    let (_dir, root) = fixture_dir();
    write_profile(&root, "rote.toml", &kind_toml("rote", "fast", TIER_FAST));

    let err = load_profiles(&root).unwrap_err();
    assert!(
        err.to_string().contains("not among the kinds of work"),
        "{err}"
    );
}

#[test]
fn rejects_duplicate_tier_id() {
    let (_dir, root) = fixture_dir();
    let tiers = format!("{TIER_FAST}\n{TIER_FAST}");
    write_profile(&root, "kind-x.toml", &kind_toml("kind-x", "fast", &tiers));

    let err = load_profiles(&root).unwrap_err();
    assert!(err.to_string().contains("duplicate tier"), "{err}");
}

#[test]
fn rejects_missing_default_tier() {
    let (_dir, root) = fixture_dir();
    write_profile(
        &root,
        "kind-x.toml",
        &kind_toml("kind-x", "absent-tier", TIER_FAST),
    );

    let err = load_profiles(&root).unwrap_err();
    assert!(err.to_string().contains("default_tier"), "{err}");
    assert!(err.to_string().contains("not found in tiers"), "{err}");
}

#[test]
fn an_added_field_is_passed_over_by_readers_and_refused_by_the_owner() {
    let dir = tempfile::tempdir().expect("temp dir");
    let order = dir.path().join("order.toml");
    std::fs::create_dir(dir.path().join("kinds")).expect("kinds");
    let load = |head: &str| {
        std::fs::write(&order, format!("{head}account_order = [\"a\"]\n")).expect("write");
        (
            caip::load_order(&order),
            caip::load_profiles_strict(dir.path()),
        )
    };
    let (read, owned) = load("added = 1\n");
    assert!(read.is_ok());
    assert!(format!("{:#}", owned.expect_err("owner")).contains("unknown field"));
    assert!(load("schema = 1\n").1.is_ok());
    assert!(load("schema = 2\n").0.is_err());
    assert!(load("allow_any = true\n").0.is_err());
    for binding in [
        "off = true",
        "serves = []",
        "\"zone.max\" = 1",
        "extra = { deny = [1] }",
        "limits.price = 1",
        "rules = [{ a = 1 }, { b = { zone = 1 } }]",
    ] {
        assert!(load(&format!("{binding}\n")).0.is_err(), "{binding}");
    }
    assert!(load("offset = 1\n").0.is_ok());
    for benign in [
        "extra = { note = \"ok\" }",
        "rules = [{ a = 1 }, { b = { note = 1 } }]",
    ] {
        assert!(load(&format!("{benign}\n")).0.is_ok(), "{benign}");
    }
    // No part of a quoted name with a dot is printed.
    let (read, owned) = load("\"sk-ant.ABCDEF\" = 1\n");
    assert!(read.is_ok());
    let why = format!("{:#}", owned.expect_err("owner"));
    assert!(!why.contains("sk-ant") && !why.contains("ABCDEF"), "{why}");
}

#[test]
fn a_kind_profile_that_is_not_utf8_is_named() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("broken.toml"), [0xff, 0xfe]).unwrap();
    let error = format!("{:#}", caip::load_kind_profiles(dir.path()).unwrap_err());
    assert!(error.contains("broken.toml"), "{error}");
}

#[test]
fn a_folder_adds_its_own_kinds_to_the_built_in_ones() {
    let (_dir, root) = fixture_dir();
    let built_in = caip::built_in_kinds().unwrap();
    let own = root.join("kinds.toml");
    write_profile(&root, "act.toml", &kind_toml("act", "fast", TIER_FAST));
    let kinds = load_profiles(&root).unwrap().kinds_vocab;
    assert_eq!(kinds[..built_in.len()], built_in);
    assert_eq!(kinds[built_in.len()..], load_kinds_vocab(&own).unwrap());

    // What the folder says of a built-in kind goes before the built-in words.
    std::fs::write(&own, VOCAB_ONE.replace("kind-x", "act")).unwrap();
    let kinds = load_profiles(&root).unwrap().kinds_vocab;
    assert_eq!(kinds.len(), built_in.len());
    let act = kinds.iter().find(|kind| kind.id == "act").unwrap();
    assert_eq!(act.label, "Kind X");

    std::fs::remove_file(&own).unwrap();
    assert_eq!(load_profiles(&root).unwrap().kinds_vocab, built_in);
}

#[cfg(unix)]
#[test]
fn broken_or_looping_kinds_vocab_symlink_is_an_error() {
    let (_dir, root) = fixture_dir();
    write_profile(&root, "bogus.toml", &kind_toml("bogus", "fast", TIER_FAST));
    let vocab = root.join("kinds.toml");

    std::fs::remove_file(&vocab).unwrap();
    std::os::unix::fs::symlink(root.join("nonexistent.toml"), &vocab).unwrap();
    assert!(load_profiles(&root).is_err(), "dangling symlink");
    assert!(
        caip::load_profiles_strict(&root).is_err(),
        "dangling symlink (strict)"
    );

    std::fs::remove_file(&vocab).unwrap();
    std::os::unix::fs::symlink(&vocab, &vocab).unwrap();
    assert!(load_profiles(&root).is_err(), "symlink loop");
}

#[test]
fn schema_zero_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("kinds")).unwrap();
    let order = dir.path().join("order.toml");
    std::fs::write(&order, "schema = 0\naccount_order = [\"a\"]\n").unwrap();
    assert!(caip::load_order(&order).is_err());
    assert!(caip::load_profiles_strict(dir.path()).is_err());
}
