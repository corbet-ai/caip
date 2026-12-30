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
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/profiles"
    ))
}

#[test]
fn a_folder_of_profiles_checks_and_lists_by_the_built_in_kinds() {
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

/// A copy of the profiles with a `kinds.toml` of its own, which `check` accepts.
fn copy_of_data() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::create_dir(dir.path().join("kinds")).expect("mkdir");
    for name in ["order.toml", "kinds/act.toml"] {
        std::fs::copy(data().join(name), dir.path().join(name)).expect("copy");
    }
    let kinds = concat!(env!("CARGO_MANIFEST_DIR"), "/data/kinds.toml");
    std::fs::copy(kinds, dir.path().join("kinds.toml")).expect("copy");
    assert!(caip(&["check"], dir.path()).status.success());
    dir
}

/// Two files of one kind: one would replace the other, whichever is listed later.
#[test]
fn a_profile_not_named_after_its_kind_is_refused_by_name() {
    let dir = copy_of_data();
    let kinds = dir.path().join("kinds");
    std::fs::copy(kinds.join("act.toml"), kinds.join("act2.toml")).expect("copy");
    let out = caip(&["check"], dir.path());
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("act2.toml"));
}

#[test]
fn an_account_order_without_names_is_refused() {
    let dir = copy_of_data();
    for order in ["account_order = []\n", "account_order = [\"a\", \"\"]\n"] {
        std::fs::write(dir.path().join("order.toml"), order).expect("write");
        assert_eq!(
            caip(&["check"], dir.path()).status.code(),
            Some(1),
            "{order}"
        );
    }
}

#[test]
fn a_model_list_may_say_when_and_where_it_was_read() {
    let dir = copy_of_data();
    let act = dir.path().join("kinds/act.toml");
    let body = std::fs::read_to_string(&act).expect("read");
    for (day, ok) in [("2026-12-22", true), ("22.12.2026", false)] {
        let head = format!("as_of = \"{day}\"\nsource = \"https://example.invalid/models\"\n");
        std::fs::write(&act, head + &body).expect("write");
        assert_eq!(caip(&["check"], dir.path()).status.success(), ok, "{day}");
    }
}

#[test]
fn check_refuses_unknown_field_in_kinds_vocab_without_passed_over_notice() {
    let dir = copy_of_data();
    let kinds = dir.path().join("kinds.toml");
    let body = std::fs::read_to_string(&kinds).expect("read");
    std::fs::write(&kinds, format!("added = 1\n{body}")).expect("write");
    let out = caip(&["check"], dir.path());
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("passed over"), "{err}");
}

#[test]
fn order_and_check_refuse_blank_and_duplicate_accounts() {
    for order in [
        "account_order = []\n",
        "account_order = [\"a\", \"\"]\n",
        "account_order = [\"   \"]\n",
        "account_order = [\"a\", \"a\"]\n",
    ] {
        let dir = copy_of_data();
        let order_path = dir.path().join("order.toml");
        std::fs::write(&order_path, order).expect("write");
        assert!(
            caip::load_order(&order_path).is_err(),
            "load_order: {order}"
        );
        assert_eq!(
            caip(&["order"], dir.path()).status.code(),
            Some(1),
            "order: {order}"
        );
        assert_eq!(
            caip(&["check"], dir.path()).status.code(),
            Some(1),
            "check: {order}"
        );
    }
}

#[test]
fn order_notes_passed_over_unknown_field_on_stderr_without_echoing_key() {
    let dir = copy_of_data();
    std::fs::write(
        dir.path().join("order.toml"),
        "\"sk-ant.ABCDEF\" = 1\naccount_order = [\"a\"]\n",
    )
    .expect("write");
    let out = caip(&["order"], dir.path());
    assert!(out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("notice:") && err.contains("passed over"),
        "{err}"
    );
    assert!(!err.contains("sk-ant") && !err.contains("ABCDEF"), "{err}");
}

#[test]
fn check_handles_absent_valid_and_invalid_prompt_sheets() {
    let dir = copy_of_data();
    let out = caip(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    let msg = String::from_utf8_lossy(&out.stdout);
    assert!(msg.contains("0 prompt sheets"), "{msg}");

    let prompt_dir = dir.path().join("prompt");
    std::fs::create_dir(&prompt_dir).expect("mkdir");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/prompt/example-image-1.toml");
    let sheet_path = prompt_dir.join("example-image-1.toml");
    std::fs::copy(&fixture, &sheet_path).expect("copy fixture");
    let out = caip(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    let msg = String::from_utf8_lossy(&out.stdout);
    assert!(msg.contains("1 prompt sheets"), "{msg}");

    // Unknown field is refused in strict `caip check`.
    let body = std::fs::read_to_string(&sheet_path).expect("read");
    std::fs::write(&sheet_path, format!("added = 1\n{body}")).expect("write");
    let out = caip(&["check"], dir.path());
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("passed over"), "{err}");

    // Invalid prompt sheet (unknown kind) is refused with exit 1.
    std::fs::write(
        &sheet_path,
        body.replace("text-to-image", "not-a-real-kind"),
    )
    .expect("write");
    let out = caip(&["check"], dir.path());
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}
