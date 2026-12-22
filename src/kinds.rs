//! Loader and validator for the adopted model-work kind vocabulary (`data/kinds.toml`).

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const ALLOWED_SHAPES: &[&str] = &["generate", "understand", "embed", "predict", "act"];
pub const ALLOWED_ORIGINS: &[&str] = &["huggingface", "ours"];
pub const ALLOWED_MODALITIES: &[&str] = &[
    "text",
    "image",
    "audio",
    "video",
    "3d",
    "tabular",
    "vector",
    "number",
    "structured",
    "action",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindEntry {
    pub id: String,
    pub label: String,
    pub shape: String,
    pub modalities_in: Vec<String>,
    pub modalities_out: Vec<String>,
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

#[derive(Debug, Deserialize)]
struct KindsFile {
    #[serde(default)]
    kind: Vec<KindEntry>,
}

/// Load and validate `p/kinds.toml`.
pub fn load_kinds_vocab(path: &Path) -> Result<Vec<KindEntry>> {
    kinds_vocab(path, false)
}

pub(crate) fn kinds_vocab(path: &Path, strict: bool) -> Result<Vec<KindEntry>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let parsed: KindsFile = crate::read::parse(&text)
        .with_context(|| format!("parse {}", path.display()))?
        .accept(path, strict)
        .map_err(anyhow::Error::msg)?;
    validate_kinds_vocab(&parsed.kind)?;
    Ok(parsed.kind)
}

/// Validate parsed kind entries: required fields, unique ids, valid shapes/origins/modalities,
/// and `why` required iff `origin == "ours"`.
pub fn validate_kinds_vocab(entries: &[KindEntry]) -> Result<()> {
    if entries.is_empty() {
        bail!("kinds vocabulary must contain at least one entry");
    }
    let mut seen_ids = HashSet::new();
    for (idx, k) in entries.iter().enumerate() {
        if k.id.trim().is_empty() {
            bail!("kind #{idx}: empty id");
        }
        if k.label.trim().is_empty() {
            bail!("kind {}: empty label", k.id);
        }
        if !seen_ids.insert(k.id.as_str()) {
            bail!("duplicate kind id {:?}", k.id);
        }
        if !ALLOWED_SHAPES.contains(&k.shape.as_str()) {
            bail!(
                "kind {}: invalid shape {:?} (expected one of {})",
                k.id,
                k.shape,
                ALLOWED_SHAPES.join(", ")
            );
        }
        if !ALLOWED_ORIGINS.contains(&k.origin.as_str()) {
            bail!(
                "kind {}: invalid origin {:?} (expected huggingface|ours)",
                k.id,
                k.origin
            );
        }
        if k.modalities_out.is_empty() {
            bail!("kind {}: empty modalities_out", k.id);
        }
        for m in k.modalities_in.iter().chain(k.modalities_out.iter()) {
            if !ALLOWED_MODALITIES.contains(&m.as_str()) {
                bail!("kind {}: unknown modality {m:?}", k.id);
            }
        }
        match k.origin.as_str() {
            "ours" => {
                if k.why.as_deref().is_none_or(|w| w.trim().is_empty()) {
                    bail!("kind {}: origin = \"ours\" requires non-empty why", k.id);
                }
            }
            "huggingface" => {
                if k.why.is_some() {
                    bail!(
                        "kind {}: origin = \"huggingface\" must not declare why",
                        k.id
                    );
                }
            }
            _ => unreachable!(),
        }
    }
    Ok(())
}

/// Filter kind entries by an optional shape name (rejecting unknown shape names).
pub fn filter_kinds_by_shape<'a>(
    entries: &'a [KindEntry],
    shape: Option<&str>,
) -> Result<Vec<&'a KindEntry>> {
    match shape {
        None => Ok(entries.iter().collect()),
        Some(s) => {
            if !ALLOWED_SHAPES.contains(&s) {
                bail!(
                    "unknown shape {s:?} (expected one of {})",
                    ALLOWED_SHAPES.join(", ")
                );
            }
            Ok(entries.iter().filter(|k| k.shape == s).collect())
        }
    }
}
