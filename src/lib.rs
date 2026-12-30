//! `caip`: profiles for `cai` — the model-work kind vocabulary, per-kind tier
//! ladders with proven settings, and the declared account order.
//!
//! What is the same for everybody is built in: the kinds of work (`data/kinds.toml`) and the
//! prompt sheets (`data/prompt/<reader>.toml`). Who does what is said in a folder of its own
//! (`order.toml`, `kinds/<kind>.toml`).
//! This crate validates only what is self-contained; cross-checks against
//! vendors and accounts belong to the consumer.

pub mod kinds;
pub mod profile;
pub mod prompt;
pub use caiv::read;
#[cfg(feature = "report")]
pub mod report;

pub use kinds::{
    ALLOWED_MODALITIES, ALLOWED_ORIGINS, ALLOWED_SHAPES, KindEntry, built_in_kinds,
    filter_kinds_by_shape, load_kinds, load_kinds_vocab, validate_kinds_vocab,
};
pub use profile::{
    KindProfile, ProfileCandidate, ProfileOrder, Profiles, TierProfile, TierSettings, account_rank,
    load_kind_profiles, load_order, load_profiles, load_profiles_strict, validate_profiles,
};
pub use prompt::{
    PromptAnswer, PromptLimits, PromptRule, PromptSheet, SecondsLimit, built_in_sheets,
    load_sheets, load_sheets_strict, validate as validate_prompt_sheets,
};
#[cfg(feature = "report")]
pub use report::{
    ProvenRef, Summary, SummaryRow, is_proven, proven_candidates, render_table, summarise,
};
