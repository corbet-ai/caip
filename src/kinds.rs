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

/// Of the modalities these cannot be said in words: they come and go as files.
const MEDIA: [&str; 4] = ["image", "audio", "video", "3d"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindEntry {
    pub id: String,
    pub label: String,
    pub shape: String,
    /// What it cannot do without comes first ([`KindEntry::works_on`]).
    pub modalities_in: Vec<String>,
    pub modalities_out: Vec<String>,
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl KindEntry {
    /// The medium that an order of this kind has to bring along besides its words: the first of
    /// `modalities_in`. A kind that can do with words alone names `text` first.
    pub fn works_on(&self) -> Option<&str> {
        let first = self.modalities_in.first()?.as_str();
        MEDIA.contains(&first).then_some(first)
    }

    /// Whether all it makes comes as files, so that nothing said in words can be the work.
    pub fn makes_only_media(&self) -> bool {
        let mut made = self.modalities_out.iter();
        !self.modalities_out.is_empty() && made.all(|m| MEDIA.contains(&m.as_str()))
    }
}

#[derive(Debug, Deserialize)]
struct KindsFile {
    #[serde(default)]
    kind: Vec<KindEntry>,
}

/// The kinds of work of this repository (`data/kinds.toml`), compiled in.
pub fn built_in_kinds() -> Result<Vec<KindEntry>> {
    let file = Path::new("the built-in kinds.toml");
    read_kinds(file, include_str!("../data/kinds.toml"), false)
}

/// Load and validate a `kinds.toml`.
pub fn load_kinds_vocab(path: &Path) -> Result<Vec<KindEntry>> {
    kinds_vocab(path, false)
}

/// The kinds of work a folder of profiles goes by: the built-in ones, and those its `kinds.toml`
/// adds. What it says of a built-in kind goes before the built-in words.
pub fn load_kinds(profiles: &Path) -> Result<Vec<KindEntry>> {
    kinds_of(profiles, false)
}

pub(crate) fn kinds_of(profiles: &Path, strict: bool) -> Result<Vec<KindEntry>> {
    // The built-in ones always stay: the vendors' and the prompt sheets speak of them.
    let mut kinds = built_in_kinds()?;
    let path = profiles.join("kinds.toml");
    // A link that leads nowhere is a mistake; it does not count as having no file.
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(kinds),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        Ok(_) => {}
    }
    for own in kinds_vocab(&path, strict)? {
        match kinds.iter_mut().find(|kind| kind.id == own.id) {
            Some(kind) => *kind = own,
            None => kinds.push(own),
        }
    }
    Ok(kinds)
}

fn kinds_vocab(path: &Path, strict: bool) -> Result<Vec<KindEntry>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    read_kinds(path, &text, strict)
}

/// `file` is what a complaint calls it.
fn read_kinds(file: &Path, text: &str, strict: bool) -> Result<Vec<KindEntry>> {
    let parsed: KindsFile = crate::read::parse(text)
        .with_context(|| format!("parse {}", file.display()))?
        .accept(file, strict)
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
