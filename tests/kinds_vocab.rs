use std::collections::HashSet;
use std::path::Path;

use caip::kinds::{filter_kinds_by_shape, load_kinds_vocab};

#[test]
fn repo_kinds_vocab_validates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let vocab = load_kinds_vocab(&root.join("data/kinds.toml"))
        .expect("data/kinds.toml must parse and validate");

    // 58 entries: 47 origin = "huggingface", 11 origin = "ours" (includes text-to-music).
    assert_eq!(vocab.len(), 58);
    assert_eq!(
        vocab.iter().filter(|k| k.origin == "huggingface").count(),
        47
    );
    assert_eq!(vocab.iter().filter(|k| k.origin == "ours").count(), 11);

    let music = vocab
        .iter()
        .find(|k| k.id == "text-to-music")
        .expect("text-to-music kind must be present");
    assert_eq!(music.shape, "generate");
    assert_eq!(music.modalities_in, ["text"]);
    assert_eq!(music.modalities_out, ["audio"]);
    assert_eq!(music.origin, "ours");
    assert!(music.why.as_deref().is_some_and(|w| !w.trim().is_empty()));

    let vocab_ids: HashSet<&str> = vocab.iter().map(|k| k.id.as_str()).collect();
    assert_eq!(vocab_ids.len(), vocab.len(), "kind ids must be unique");
}

#[test]
fn the_built_in_kinds_are_those_of_the_repository() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/kinds.toml");
    let built_in = caip::built_in_kinds().unwrap();
    assert_eq!(built_in, load_kinds_vocab(&file).unwrap());
    let undeclared = caip::Profiles::undeclared().unwrap();
    assert_eq!(undeclared.kinds_vocab, built_in);
    assert!(undeclared.kinds.is_empty() && undeclared.order.account_order.is_empty());
}

#[test]
fn a_kind_says_what_it_works_on_and_whether_words_can_be_its_answer() {
    let kinds = caip::built_in_kinds().unwrap();
    for (id, works_on, only_media) in [
        ("text-generation", None, false),
        ("text-to-image", None, true),
        ("unconditional-image-generation", None, true),
        ("image-text-to-image", Some("image"), true),
        ("image-text-to-text", Some("image"), false),
        ("automatic-speech-recognition", Some("audio"), false),
        // A table can be written into the brief.
        ("table-question-answering", None, false),
        // These take a picture and can do without.
        ("structured-extraction", None, false),
        ("any-to-any", None, false),
        // It looks at the screen by itself.
        ("computer-use", None, false),
    ] {
        let kind = kinds.iter().find(|k| k.id == id).expect(id);
        assert_eq!(kind.works_on(), works_on, "{id}");
        assert_eq!(kind.makes_only_media(), only_media, "{id}");
    }
}

#[test]
fn filter_kinds_by_shape_selects_and_rejects() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let vocab = load_kinds_vocab(&root.join("data/kinds.toml")).unwrap();

    let act = filter_kinds_by_shape(&vocab, Some("act")).unwrap();
    assert!(!act.is_empty());
    assert!(act.iter().all(|k| k.shape == "act"));
    assert_eq!(act.len(), vocab.iter().filter(|k| k.shape == "act").count());

    assert_eq!(
        filter_kinds_by_shape(&vocab, None).unwrap().len(),
        vocab.len()
    );
    assert!(filter_kinds_by_shape(&vocab, Some("bogus")).is_err());
}
