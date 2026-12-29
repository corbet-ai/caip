//! Loader and validator for prompting sheets (`data/prompting/<reader>.toml`).
//!
//! Each sheet describes how one model (or the model behind a driver) wants to be
//! asked: rules backed by opened HTTPS sources, known limits, and order-form
//! capabilities it lacks. Sheets are read through [`crate::read`], strict in
//! `caip check` and lenient for other readers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::kinds::KindEntry;

/// Maximum length of a single rule sentence, in Unicode scalar values.
pub const MAX_RULE_TEXT_CHARS: usize = 300;

/// One offer `(model, access)` through which a sheet's reader is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptingAnswer {
    pub model: String,
    pub access: String,
}

/// One prompting rule with an opened HTTPS source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptingRule {
    pub id: String,
    pub text: String,
    pub source: String,
}

/// Known duration limit: either a single maximum length or a fixed set of allowed lengths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SecondsLimit {
    Max(u64),
    Allowed(Vec<u64>),
}

/// Optional known limits for a reader; omitted fields stay absent in JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptingLimits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_chars: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspects: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_types: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<SecondsLimit>,
}

impl PromptingLimits {
    /// True when no limit field is known.
    pub fn is_empty(&self) -> bool {
        self.prompt_chars.is_none()
            && self.inputs.is_none()
            && self.aspects.is_none()
            && self.media_types.is_none()
            && self.seconds.is_none()
    }
}

/// A loaded prompting sheet together with the SHA-256 revision of its file bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptingSheet {
    pub reader: String,
    pub read: String,
    pub revision: String,
    pub kinds: Vec<String>,
    pub answers: Vec<PromptingAnswer>,
    pub rules: Vec<PromptingRule>,
    #[serde(default, skip_serializing_if = "PromptingLimits::is_empty")]
    pub limits: PromptingLimits,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cannot: Vec<String>,
}

/// On-disk representation; `schema` is checked by [`crate::read::parse`] and
/// `revision` is computed from raw file bytes rather than declared in TOML.
#[derive(Debug, Deserialize)]
struct SheetFile {
    reader: String,
    read: String,
    kinds: Vec<String>,
    #[serde(default)]
    answers: Vec<PromptingAnswer>,
    #[serde(default)]
    rules: Vec<PromptingRule>,
    #[serde(default)]
    limits: PromptingLimits,
    #[serde(default)]
    cannot: Vec<String>,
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

fn is_https_url(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    if rest.is_empty() || s.chars().any(char::is_whitespace) {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty()
}

/// Load and validate all `.toml` prompting sheets in `dir` (lenient on unknown
/// non-binding fields). A missing directory means no sheets and is allowed.
pub fn load_sheets(
    dir: &Path,
    kinds_vocab: &[KindEntry],
) -> Result<BTreeMap<String, PromptingSheet>> {
    load_sheets_in(dir, kinds_vocab, false)
}

/// As [`load_sheets`], refusing every unknown field: the check of the files' owner.
pub fn load_sheets_strict(
    dir: &Path,
    kinds_vocab: &[KindEntry],
) -> Result<BTreeMap<String, PromptingSheet>> {
    load_sheets_in(dir, kinds_vocab, true)
}

fn load_sheets_in(
    dir: &Path,
    kinds_vocab: &[KindEntry],
    strict: bool,
) -> Result<BTreeMap<String, PromptingSheet>> {
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => {
            return Err(anyhow::Error::new(e).context(format!("cannot read {}", dir.display())));
        }
        Ok(_) => {}
    }
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let bytes =
            std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let revision = sha256_hex(&bytes);
        let text = String::from_utf8(bytes)
            .with_context(|| format!("cannot decode {} as UTF-8", path.display()))?;
        let file: SheetFile = crate::read::parse(&text)
            .with_context(|| format!("parse {}", path.display()))?
            .accept(&path, strict)
            .map_err(anyhow::Error::msg)?;
        if path.file_stem().and_then(|s| s.to_str()) != Some(file.reader.as_str()) {
            bail!(
                "{}: declares reader {:?}, so its name must be {}.toml",
                path.display(),
                file.reader,
                file.reader
            );
        }
        let sheet = PromptingSheet {
            reader: file.reader,
            read: file.read,
            revision,
            kinds: file.kinds,
            answers: file.answers,
            rules: file.rules,
            limits: file.limits,
            cannot: file.cannot,
        };
        out.insert(sheet.reader.clone(), sheet);
    }
    validate(&out, kinds_vocab)?;
    Ok(out)
}

/// Validate a set of prompting sheets against the kind vocabulary.
pub fn validate(
    sheets: &BTreeMap<String, PromptingSheet>,
    kinds_vocab: &[KindEntry],
) -> Result<()> {
    let vocab_ids: HashSet<&str> = kinds_vocab.iter().map(|k| k.id.as_str()).collect();
    let mut seen_answers: HashMap<(&str, &str, &str), &str> = HashMap::new();

    for (key, sheet) in sheets {
        let reader = sheet.reader.as_str();
        if reader.trim().is_empty() {
            bail!("prompting sheet {key:?}: empty reader");
        }
        if key != reader {
            bail!("prompting sheet {key:?}: key does not match reader {reader:?}");
        }
        if !crate::profile::is_day(&sheet.read) {
            bail!("prompting/{reader}.toml: read is not a day, YYYY-MM-DD");
        }
        if sheet.kinds.is_empty() {
            bail!("prompting/{reader}.toml: kinds must not be empty");
        }
        let mut seen_kinds = HashSet::new();
        for kind in &sheet.kinds {
            if kind.trim().is_empty() {
                bail!("prompting/{reader}.toml: empty kind entry");
            }
            if !seen_kinds.insert(kind.as_str()) {
                bail!("prompting/{reader}.toml: duplicate kind {kind:?}");
            }
            if !vocab_ids.contains(kind.as_str()) {
                bail!("prompting/{reader}.toml: unknown kind {kind:?} (not in kinds.toml)");
            }
        }
        let mut local_answers = HashSet::new();
        for ans in &sheet.answers {
            if ans.model.trim().is_empty() {
                bail!("prompting/{reader}.toml: answer has empty model");
            }
            if ans.access.trim().is_empty() {
                bail!("prompting/{reader}.toml: answer has empty access");
            }
            if !local_answers.insert((ans.model.as_str(), ans.access.as_str())) {
                bail!(
                    "prompting/{reader}.toml: duplicate answer ({:?}, {:?})",
                    ans.model,
                    ans.access
                );
            }
            for kind in &sheet.kinds {
                let triple = (kind.as_str(), ans.model.as_str(), ans.access.as_str());
                if let Some(other) = seen_answers.insert(triple, reader) {
                    bail!(
                        "prompting/{reader}.toml and prompting/{other}.toml both answer for (kind={kind:?}, model={:?}, access={:?})",
                        ans.model,
                        ans.access
                    );
                }
            }
        }
        let mut seen_rules = HashSet::new();
        for (idx, rule) in sheet.rules.iter().enumerate() {
            if rule.id.trim().is_empty() {
                bail!("prompting/{reader}.toml: rule #{idx} has empty id");
            }
            if !seen_rules.insert(rule.id.as_str()) {
                bail!("prompting/{reader}.toml: duplicate rule id {:?}", rule.id);
            }
            if rule.text.trim().is_empty() {
                bail!("prompting/{reader}.toml: rule {:?} has empty text", rule.id);
            }
            let chars = rule.text.chars().count();
            if chars > MAX_RULE_TEXT_CHARS {
                bail!(
                    "prompting/{reader}.toml: rule {:?} text has {chars} characters (max {MAX_RULE_TEXT_CHARS})",
                    rule.id
                );
            }
            if !is_https_url(&rule.source) {
                bail!(
                    "prompting/{reader}.toml: rule {:?} source must be an https address",
                    rule.id
                );
            }
        }
        if sheet.limits.prompt_chars == Some(0) {
            bail!("prompting/{reader}.toml: limits.prompt_chars must be > 0");
        }
        if let Some(aspects) = &sheet.limits.aspects {
            for aspect in aspects {
                if aspect.trim().is_empty() {
                    bail!("prompting/{reader}.toml: limits.aspects holds an empty entry");
                }
            }
        }
        if let Some(media_types) = &sheet.limits.media_types {
            for mt in media_types {
                if mt.trim().is_empty() {
                    bail!("prompting/{reader}.toml: limits.media_types holds an empty entry");
                }
            }
        }
        match &sheet.limits.seconds {
            Some(SecondsLimit::Max(0)) => {
                bail!("prompting/{reader}.toml: limits.seconds must be > 0");
            }
            Some(SecondsLimit::Allowed(vals)) if vals.is_empty() || vals.contains(&0) => {
                bail!("prompting/{reader}.toml: limits.seconds list must be non-empty and > 0");
            }
            _ => {}
        }
        let mut seen_cannot = HashSet::new();
        for item in &sheet.cannot {
            if item.trim().is_empty() {
                bail!("prompting/{reader}.toml: cannot holds an empty entry");
            }
            if !seen_cannot.insert(item.as_str()) {
                bail!("prompting/{reader}.toml: duplicate cannot entry {item:?}");
            }
        }
    }
    Ok(())
}
