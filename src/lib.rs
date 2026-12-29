//! `caip`: profiles for `cai` — the model-work kind vocabulary, per-kind tier
//! ladders with proven settings, and the declared account order.
//!
//! Data lives under `data/` (`order.toml`, `kinds.toml`, `kinds/<kind>.toml`,
//! `prompting/<reader>.toml`).
//! This crate validates only what is self-contained; cross-checks against
//! vendors and accounts belong to the consumer.

pub mod kinds;
pub mod profile;
pub mod prompting;
pub use caiv::read;
#[cfg(feature = "report")]
pub mod report;

pub use kinds::{
    ALLOWED_MODALITIES, ALLOWED_ORIGINS, ALLOWED_SHAPES, KindEntry, filter_kinds_by_shape,
    load_kinds_vocab, validate_kinds_vocab,
};
pub use profile::{
    KindProfile, ProfileCandidate, ProfileOrder, Profiles, TierProfile, TierSettings, account_rank,
    load_kind_profiles, load_order, load_profiles, load_profiles_strict, validate_profiles,
};
pub use prompting::{
    PromptingAnswer, PromptingLimits, PromptingRule, PromptingSheet, SecondsLimit, load_sheets,
    load_sheets_strict, validate as validate_prompting,
};
#[cfg(feature = "report")]
pub use report::{
    ProvenRef, Summary, SummaryRow, is_proven, proven_candidates, render_table, summarise,
};
