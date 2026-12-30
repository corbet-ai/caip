use std::path::Path;

use caip::kinds::load_kinds_vocab;
use caip::prompt::{SecondsLimit, load_sheets, load_sheets_strict};
use sha2::{Digest, Sha256};

fn vocab() -> Vec<caip::KindEntry> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    load_kinds_vocab(&root.join("data/kinds.toml")).expect("load kinds.toml")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn minimal_sheet(reader: &str, kinds: &str, answers: &str, rules: &str) -> String {
    format!(
        r#"schema = 1
reader = "{reader}"
read = "2026-12-29"
kinds = [{kinds}]
answers = [{answers}]
{rules}
"#
    )
}

#[test]
fn loads_example_sheet_and_computes_sha256_revision() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("tests/fixtures/prompt");
    let sheets = load_sheets_strict(&dir, &vocab()).expect("example sheet must validate");
    assert_eq!(sheets.len(), 1);

    let sheet = sheets.get("example-image-1").expect("sheet present");
    let raw = std::fs::read(dir.join("example-image-1.toml")).expect("read raw");
    assert_eq!(sheet.revision, sha256_hex(&raw));
    assert_eq!(sheet.reader, "example-image-1");
    assert_eq!(sheet.read, "2026-12-29");
    assert_eq!(sheet.kinds, ["text-to-image", "image-text-to-image"]);
    assert_eq!(sheet.answers.len(), 1);
    assert_eq!(sheet.answers[0].model, "example-driver-1");
    assert_eq!(sheet.answers[0].access, "example-cli");
    assert_eq!(sheet.rules.len(), 2);
    assert_eq!(sheet.limits.prompt_chars, Some(2000));
    assert_eq!(sheet.limits.inputs, Some(3));
    assert_eq!(
        sheet.limits.aspects.as_deref(),
        Some(&["1:1".to_owned(), "16:9".to_owned(), "9:16".to_owned()][..])
    );
    assert_eq!(
        sheet.limits.media_types.as_deref(),
        Some(&["image/png".to_owned(), "image/webp".to_owned()][..])
    );
    assert!(sheet.limits.seconds.is_none());
    assert_eq!(sheet.cannot, ["seed", "transparent"]);
}

#[test]
fn the_built_in_sheets_are_those_of_the_repository() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/prompt");
    let files = load_sheets_strict(&dir, &vocab()).unwrap();
    assert_eq!(caip::built_in_sheets().unwrap(), files);
}

#[test]
fn missing_directory_means_no_sheets() {
    let dir = tempfile::tempdir().expect("tempdir");
    let missing = dir.path().join("prompt");
    assert!(load_sheets(&missing, &vocab()).expect("lenient").is_empty());
    assert!(
        load_sheets_strict(&missing, &vocab())
            .expect("strict")
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn broken_prompt_symlink_is_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let link = dir.path().join("prompt");
    std::os::unix::fs::symlink(dir.path().join("absent"), &link).expect("symlink");
    assert!(load_sheets(&link, &vocab()).is_err());
    assert!(load_sheets_strict(&link, &vocab()).is_err());
}

#[test]
fn refuses_rule_without_valid_https_source() {
    for rules in [
        "[[rules]]\nid = \"r1\"\ntext = \"Short rule.\"\n",
        "[[rules]]\nid = \"r1\"\ntext = \"Short rule.\"\nsource = \"\"\n",
        "[[rules]]\nid = \"r1\"\ntext = \"Short rule.\"\nsource = \"http://example.invalid/doc\"\n",
        "[[rules]]\nid = \"r1\"\ntext = \"Short rule.\"\nsource = \"https://\"\n",
        "[[rules]]\nid = \"r1\"\ntext = \"Short rule.\"\nsource = \"https://example.invalid/a b\"\n",
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("example-r.toml"),
            minimal_sheet("example-r", "\"text-to-image\"", "", rules),
        )
        .expect("write");
        assert!(load_sheets_strict(dir.path(), &vocab()).is_err(), "{rules}");
    }
}

#[test]
fn refuses_duplicate_rule_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    let rules = r#"
[[rules]]
id = "dup"
text = "First sentence."
source = "https://example.invalid/1"

[[rules]]
id = "dup"
text = "Second sentence."
source = "https://example.invalid/2"
"#;
    std::fs::write(
        dir.path().join("example-r.toml"),
        minimal_sheet("example-r", "\"text-to-image\"", "", rules),
    )
    .expect("write");
    let err = load_sheets_strict(dir.path(), &vocab()).unwrap_err();
    assert!(err.to_string().contains("duplicate rule id"), "{err}");
}

#[test]
fn refuses_empty_or_overlong_rule_text_and_allows_300_unicode_chars() {
    for (text, ok) in [
        ("", false),
        ("   \t ", false),
        (&"é".repeat(300), true),
        (&"a".repeat(301), false),
        (&"é".repeat(301), false),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let rules = format!(
            "[[rules]]\nid = \"r1\"\ntext = \"{text}\"\nsource = \"https://example.invalid/doc\"\n"
        );
        std::fs::write(
            dir.path().join("example-r.toml"),
            minimal_sheet("example-r", "\"text-to-image\"", "", &rules),
        )
        .expect("write");
        assert_eq!(
            load_sheets_strict(dir.path(), &vocab()).is_ok(),
            ok,
            "len={} ok={ok}",
            text.chars().count()
        );
    }
}

#[test]
fn refuses_unknown_kind_and_empty_kinds() {
    for kinds in ["", "\"no-such-kind\""] {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("example-r.toml"),
            minimal_sheet("example-r", kinds, "", ""),
        )
        .expect("write");
        assert!(load_sheets_strict(dir.path(), &vocab()).is_err(), "{kinds}");
    }
}

#[test]
fn refuses_overlapping_kind_model_access_across_sheets_and_allows_disjoint_kinds() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("example-a.toml"),
        minimal_sheet(
            "example-a",
            "\"text-to-image\"",
            "{ model = \"m1\", access = \"acc1\" }",
            "",
        ),
    )
    .expect("write");
    std::fs::write(
        dir.path().join("example-b.toml"),
        minimal_sheet(
            "example-b",
            "\"image-text-to-image\"",
            "{ model = \"m1\", access = \"acc1\" }",
            "",
        ),
    )
    .expect("write");
    assert!(
        load_sheets_strict(dir.path(), &vocab()).is_ok(),
        "same (model, access) on different kinds is allowed"
    );

    std::fs::write(
        dir.path().join("example-b.toml"),
        minimal_sheet(
            "example-b",
            "\"text-to-image\"",
            "{ model = \"m1\", access = \"acc1\" }",
            "",
        ),
    )
    .expect("write");
    let err = load_sheets_strict(dir.path(), &vocab()).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("example-a") && msg.contains("example-b") && msg.contains("text-to-image"),
        "{msg}"
    );
}

#[test]
fn refuses_mismatched_stem_bad_date_and_non_utf8() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("wrong-name.toml"),
        minimal_sheet("example-r", "\"text-to-image\"", "", ""),
    )
    .expect("write");
    let err = load_sheets_strict(dir.path(), &vocab()).unwrap_err();
    assert!(err.to_string().contains("wrong-name.toml"), "{err}");

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("example-r.toml"),
        minimal_sheet("example-r", "\"text-to-image\"", "", "").replace("2026-12-29", "29.12.2026"),
    )
    .expect("write");
    assert!(load_sheets_strict(dir.path(), &vocab()).is_err());

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("broken.toml"), [0xff, 0xfe]).expect("write");
    let err = format!(
        "{:#}",
        load_sheets_strict(dir.path(), &vocab()).unwrap_err()
    );
    assert!(err.contains("broken.toml"), "{err}");
}

#[test]
fn schema_and_unknown_field_rules_follow_caiv_read() {
    let v = vocab();
    for bad_schema in [0, 2] {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("example-r.toml"),
            minimal_sheet("example-r", "\"text-to-image\"", "", "")
                .replace("schema = 1", &format!("schema = {bad_schema}")),
        )
        .expect("write");
        assert!(load_sheets(dir.path(), &v).is_err(), "schema {bad_schema}");
        assert!(
            load_sheets_strict(dir.path(), &v).is_err(),
            "schema {bad_schema} strict"
        );
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let base = minimal_sheet("example-r", "\"text-to-image\"", "", "");
    std::fs::write(
        dir.path().join("example-r.toml"),
        format!("note = 1\n{base}"),
    )
    .expect("write");
    assert!(load_sheets(dir.path(), &v).is_ok());
    assert!(load_sheets_strict(dir.path(), &v).is_err());

    for binding in ["price = 1", "zone = \"public\"", "off = true"] {
        std::fs::write(
            dir.path().join("example-r.toml"),
            format!("{binding}\n{base}"),
        )
        .expect("write");
        assert!(load_sheets(dir.path(), &v).is_err(), "lenient {binding}");
        assert!(
            load_sheets_strict(dir.path(), &v).is_err(),
            "strict {binding}"
        );
    }
}

#[test]
fn accepts_empty_answers_and_both_seconds_forms_refusing_zero_or_empty() {
    let v = vocab();
    for (limits, expected) in [
        ("[limits]\nseconds = 30\n", Some(SecondsLimit::Max(30))),
        (
            "[limits]\nseconds = [4, 6, 8]\n",
            Some(SecondsLimit::Allowed(vec![4, 6, 8])),
        ),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("example-m.toml"),
            format!(
                "{}\n{limits}",
                minimal_sheet("example-m", "\"text-to-music\"", "", "")
            ),
        )
        .expect("write");
        let sheets = load_sheets_strict(dir.path(), &v).expect("valid");
        let sheet = sheets.get("example-m").expect("sheet");
        assert!(sheet.answers.is_empty());
        assert_eq!(sheet.limits.seconds, expected);
    }

    for bad_limits in [
        "[limits]\nseconds = 0\n",
        "[limits]\nseconds = []\n",
        "[limits]\nseconds = [4, 0]\n",
        "[limits]\nprompt_chars = 0\n",
        // A size without its shape, of a shape the reader does not make, of another shape than it
        // stands for, and three that are no size at all.
        "[limits]\nsizes = { \"3:4\" = \"864x1152\" }\n",
        "[limits]\naspects = [\"1:1\"]\nsizes = { \"3:4\" = \"864x1152\" }\n",
        "[limits]\naspects = [\"4:5\"]\nsizes = { \"4:5\" = \"864x1152\" }\n",
        "[limits]\naspects = [\"3:4\"]\nsizes = { \"3:4\" = \"864\" }\n",
        "[limits]\naspects = [\"3:4\"]\nsizes = { \"3:4\" = \"0x0\" }\n",
        "[limits]\naspects = [\"3:4\"]\nsizes = { \"3:4\" = \"\" }\n",
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("example-m.toml"),
            format!(
                "{}\n{bad_limits}",
                minimal_sheet("example-m", "\"text-to-music\"", "", "")
            ),
        )
        .expect("write");
        assert!(load_sheets_strict(dir.path(), &v).is_err(), "{bad_limits}");
    }
}

#[test]
fn a_size_is_known_only_for_the_shapes_that_name_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("example-r.toml"),
        format!(
            "{}\n[limits]\naspects = [\"1:1\", \"3:4\", \"16:9\"]\nsizes = {{ \"3:4\" = \"864x1152\", \"16:9\" = \"1344x756\" }}\n",
            minimal_sheet("example-r", "\"text-to-image\"", "", "")
        ),
    )
    .expect("write");
    let sheets = load_sheets_strict(dir.path(), &vocab()).expect("valid");
    let limits = &sheets.get("example-r").expect("sheet").limits;
    assert_eq!(limits.size_of("3:4"), Some((864, 1152)));
    assert_eq!(limits.size_of("16:9"), Some((1344, 756)));
    assert_eq!(limits.size_of("1:1"), None);
    assert_eq!(limits.size_of("4:5"), None);
    let json = serde_json::to_value(limits).expect("json");
    assert_eq!(json["sizes"]["3:4"], "864x1152");
}

#[test]
fn omitted_cannot_and_limits_fields_never_serialize_as_null() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("example-r.toml"),
        minimal_sheet("example-r", "\"text-to-image\"", "", ""),
    )
    .expect("write");
    let sheets = load_sheets_strict(dir.path(), &vocab()).expect("valid");
    let json = serde_json::to_value(sheets.get("example-r").expect("sheet")).expect("json");
    let obj = json.as_object().expect("object");
    assert!(!obj.contains_key("limits"));
    assert!(!obj.contains_key("cannot"));
    assert!(!json.to_string().contains("null"));

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("example-r.toml"),
        format!(
            "{}\n[limits]\nprompt_chars = 500\n",
            minimal_sheet("example-r", "\"text-to-image\"", "", "")
        ),
    )
    .expect("write");
    let sheets = load_sheets_strict(dir.path(), &vocab()).expect("valid");
    let json = serde_json::to_value(sheets.get("example-r").expect("sheet")).expect("json");
    let limits = json["limits"].as_object().expect("limits object");
    assert_eq!(limits.get("prompt_chars"), Some(&serde_json::json!(500)));
    for absent in ["inputs", "aspects", "sizes", "media_types", "seconds"] {
        assert!(!limits.contains_key(absent), "unexpected {absent}");
    }
    assert!(!json.to_string().contains("null"));
}
