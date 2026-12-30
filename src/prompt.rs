//! Loader and validator for prompt sheets (`data/prompt/<reader>.toml`).
//!
//! Each sheet describes how one model (or the model behind a driver) wants to be
//! asked: rules backed by opened HTTPS sources, known limits, and order-form
//! capabilities it lacks. Sheets are read through [`crate::read`], strict in
//! `caip check` and lenient for other readers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::kinds::KindEntry;

/// Maximum length of a single rule sentence, in Unicode scalar values.
pub const MAX_RULE_TEXT_CHARS: usize = 300;

/// One offer `(model, access)` through which a sheet's reader is reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptAnswer {
    pub model: String,
    pub access: String,
}

/// One prompt rule with an opened HTTPS source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRule {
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
pub struct PromptLimits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_chars: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspects: Option<Vec<String>>,
    /// The pixels of a finished picture for each shape, `width x height` such as `1344x756`. Only
    /// shapes whose size has been seen stand here, so a missing one means "not known".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizes: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_types: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<SecondsLimit>,
}

impl PromptLimits {
    /// True when no limit field is known.
    pub fn is_empty(&self) -> bool {
        self.prompt_chars.is_none()
            && self.inputs.is_none()
            && self.aspects.is_none()
            && self.sizes.is_none()
            && self.media_types.is_none()
            && self.seconds.is_none()
    }
}

/// A loaded prompt sheet together with the SHA-256 revision of its file bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptSheet {
    pub reader: String,
    pub read: String,
    pub revision: String,
    pub kinds: Vec<String>,
    pub answers: Vec<PromptAnswer>,
    pub rules: Vec<PromptRule>,
    #[serde(default, skip_serializing_if = "PromptLimits::is_empty")]
    pub limits: PromptLimits,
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
    answers: Vec<PromptAnswer>,
    #[serde(default)]
    rules: Vec<PromptRule>,
    #[serde(default)]
    limits: PromptLimits,
    #[serde(default)]
    cannot: Vec<String>,
}

/// Two whole numbers above zero with `between` in the middle: `16:9`, `1344x756`.
fn pair(text: &str, between: char) -> Option<(u32, u32)> {
    let (a, b) = text.split_once(between)?;
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0 && b > 0).then_some((a, b))
}

impl PromptLimits {
    /// The size known for `aspect`, in pixels: width, height.
    pub fn size_of(&self, aspect: &str) -> Option<(u32, u32)> {
        pair(self.sizes.as_ref()?.get(aspect)?, 'x')
    }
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

/// The sheets of this repository (`data/prompt/*.toml`), compiled in: reader and text.
const BUILT_IN: &[(&str, &str)] = &[
    (
        "claude-haiku-5-5",
        include_str!("../data/prompt/claude-haiku-5-5.toml"),
    ),
    (
        "claude-opus-5-6",
        include_str!("../data/prompt/claude-opus-5-6.toml"),
    ),
    (
        "claude-sonnet-5-6",
        include_str!("../data/prompt/claude-sonnet-5-6.toml"),
    ),
    (
        "gemini-4-hydrogen-medium",
        include_str!("../data/prompt/gemini-4-hydrogen-medium.toml"),
    ),
    (
        "gemini-4-neon-low",
        include_str!("../data/prompt/gemini-4-neon-low.toml"),
    ),
    (
        "gemini-4-neon-medium",
        include_str!("../data/prompt/gemini-4-neon-medium.toml"),
    ),
    (
        "gemini-nano-banana-3",
        include_str!("../data/prompt/gemini-nano-banana-3.toml"),
    ),
];

/// The sheets of this repository, for a program that brings them along. They speak of the
/// built-in kinds of work. A folder with kinds of its own may know fewer of them, and that makes
/// no sheet wrong: nobody asks for the others there.
pub fn built_in_sheets() -> Result<BTreeMap<String, PromptSheet>> {
    let mut out = BTreeMap::new();
    for (reader, text) in BUILT_IN {
        let file = PathBuf::from(format!("the built-in prompt/{reader}.toml"));
        let sheet = read_sheet(&file, text.as_bytes(), false)?;
        out.insert(sheet.reader.clone(), sheet);
    }
    validate(&out, &crate::kinds::built_in_kinds()?)?;
    Ok(out)
}

/// Load and validate all `.toml` prompt sheets in `dir` (lenient on unknown
/// non-binding fields). A missing directory means no sheets and is allowed.
pub fn load_sheets(dir: &Path, kinds_vocab: &[KindEntry]) -> Result<BTreeMap<String, PromptSheet>> {
    load_sheets_in(dir, kinds_vocab, false)
}

/// As [`load_sheets`], refusing every unknown field: the check of the files' owner.
pub fn load_sheets_strict(
    dir: &Path,
    kinds_vocab: &[KindEntry],
) -> Result<BTreeMap<String, PromptSheet>> {
    load_sheets_in(dir, kinds_vocab, true)
}

fn load_sheets_in(
    dir: &Path,
    kinds_vocab: &[KindEntry],
    strict: bool,
) -> Result<BTreeMap<String, PromptSheet>> {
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
        let sheet = read_sheet(&path, &bytes, strict)?;
        out.insert(sheet.reader.clone(), sheet);
    }
    validate(&out, kinds_vocab)?;
    Ok(out)
}

/// One sheet. `path` is what a complaint calls it, and ends in the reader's name.
fn read_sheet(path: &Path, bytes: &[u8], strict: bool) -> Result<PromptSheet> {
    let text = std::str::from_utf8(bytes)
        .with_context(|| format!("cannot decode {} as UTF-8", path.display()))?;
    let file: SheetFile = crate::read::parse(text)
        .with_context(|| format!("parse {}", path.display()))?
        .accept(path, strict)
        .map_err(anyhow::Error::msg)?;
    if path.file_stem().and_then(|s| s.to_str()) != Some(file.reader.as_str()) {
        bail!(
            "{}: declares reader {:?}, so its name must be {}.toml",
            path.display(),
            file.reader,
            file.reader
        );
    }
    Ok(PromptSheet {
        reader: file.reader,
        read: file.read,
        revision: sha256_hex(bytes),
        kinds: file.kinds,
        answers: file.answers,
        rules: file.rules,
        limits: file.limits,
        cannot: file.cannot,
    })
}

/// Validate a set of prompt sheets against the kind vocabulary.
pub fn validate(sheets: &BTreeMap<String, PromptSheet>, kinds_vocab: &[KindEntry]) -> Result<()> {
    let vocab_ids: HashSet<&str> = kinds_vocab.iter().map(|k| k.id.as_str()).collect();
    let mut seen_answers: HashMap<(&str, &str, &str), &str> = HashMap::new();

    for (key, sheet) in sheets {
        let reader = sheet.reader.as_str();
        if reader.trim().is_empty() {
            bail!("prompt sheet {key:?}: empty reader");
        }
        if key != reader {
            bail!("prompt sheet {key:?}: key does not match reader {reader:?}");
        }
        if !crate::profile::is_day(&sheet.read) {
            bail!("prompt/{reader}.toml: read is not a day, YYYY-MM-DD");
        }
        if sheet.kinds.is_empty() {
            bail!("prompt/{reader}.toml: kinds must not be empty");
        }
        let mut seen_kinds = HashSet::new();
        for kind in &sheet.kinds {
            if kind.trim().is_empty() {
                bail!("prompt/{reader}.toml: empty kind entry");
            }
            if !seen_kinds.insert(kind.as_str()) {
                bail!("prompt/{reader}.toml: duplicate kind {kind:?}");
            }
            if !vocab_ids.contains(kind.as_str()) {
                bail!("prompt/{reader}.toml: unknown kind {kind:?} (not in kinds.toml)");
            }
        }
        let mut local_answers = HashSet::new();
        for ans in &sheet.answers {
            if ans.model.trim().is_empty() {
                bail!("prompt/{reader}.toml: answer has empty model");
            }
            if ans.access.trim().is_empty() {
                bail!("prompt/{reader}.toml: answer has empty access");
            }
            if !local_answers.insert((ans.model.as_str(), ans.access.as_str())) {
                bail!(
                    "prompt/{reader}.toml: duplicate answer ({:?}, {:?})",
                    ans.model,
                    ans.access
                );
            }
            for kind in &sheet.kinds {
                let triple = (kind.as_str(), ans.model.as_str(), ans.access.as_str());
                if let Some(other) = seen_answers.insert(triple, reader) {
                    bail!(
                        "prompt/{reader}.toml and prompt/{other}.toml both answer for (kind={kind:?}, model={:?}, access={:?})",
                        ans.model,
                        ans.access
                    );
                }
            }
        }
        let mut seen_rules = HashSet::new();
        for (idx, rule) in sheet.rules.iter().enumerate() {
            if rule.id.trim().is_empty() {
                bail!("prompt/{reader}.toml: rule #{idx} has empty id");
            }
            if !seen_rules.insert(rule.id.as_str()) {
                bail!("prompt/{reader}.toml: duplicate rule id {:?}", rule.id);
            }
            if rule.text.trim().is_empty() {
                bail!("prompt/{reader}.toml: rule {:?} has empty text", rule.id);
            }
            let chars = rule.text.chars().count();
            if chars > MAX_RULE_TEXT_CHARS {
                bail!(
                    "prompt/{reader}.toml: rule {:?} text has {chars} characters (max {MAX_RULE_TEXT_CHARS})",
                    rule.id
                );
            }
            if !is_https_url(&rule.source) {
                bail!(
                    "prompt/{reader}.toml: rule {:?} source must be an https address",
                    rule.id
                );
            }
        }
        if sheet.limits.prompt_chars == Some(0) {
            bail!("prompt/{reader}.toml: limits.prompt_chars must be > 0");
        }
        if let Some(aspects) = &sheet.limits.aspects {
            for aspect in aspects {
                if aspect.trim().is_empty() {
                    bail!("prompt/{reader}.toml: limits.aspects holds an empty entry");
                }
            }
        }
        for (aspect, size) in sheet.limits.sizes.iter().flatten() {
            // An order is weighed against these numbers, so a slip of the pen must not get in:
            // the shape has to be one the reader makes, and the size has to have that shape.
            let listed = |all: &Vec<String>| all.contains(aspect);
            if !sheet.limits.aspects.as_ref().is_some_and(listed) {
                bail!(
                    "prompt/{reader}.toml: limits.sizes names {aspect:?}, limits.aspects does not"
                );
            }
            let fits = pair(aspect, ':')
                .zip(pair(size, 'x'))
                .is_some_and(|((x, y), (w, h))| {
                    let shape = f64::from(x) / f64::from(y);
                    (f64::from(w) / f64::from(h) - shape).abs() <= shape * 0.01
                });
            if !fits {
                bail!(
                    "prompt/{reader}.toml: limits.sizes: {size:?} is not a size of shape {aspect:?}"
                );
            }
        }
        if let Some(media_types) = &sheet.limits.media_types {
            for mt in media_types {
                if mt.trim().is_empty() {
                    bail!("prompt/{reader}.toml: limits.media_types holds an empty entry");
                }
            }
        }
        match &sheet.limits.seconds {
            Some(SecondsLimit::Max(0)) => {
                bail!("prompt/{reader}.toml: limits.seconds must be > 0");
            }
            Some(SecondsLimit::Allowed(vals)) if vals.is_empty() || vals.contains(&0) => {
                bail!("prompt/{reader}.toml: limits.seconds list must be non-empty and > 0");
            }
            _ => {}
        }
        let mut seen_cannot = HashSet::new();
        for item in &sheet.cannot {
            if item.trim().is_empty() {
                bail!("prompt/{reader}.toml: cannot holds an empty entry");
            }
            if !seen_cannot.insert(item.as_str()) {
                bail!("prompt/{reader}.toml: duplicate cannot entry {item:?}");
            }
        }
    }
    Ok(())
}
