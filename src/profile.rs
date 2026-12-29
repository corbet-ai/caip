//! Per-kind tier ladders, proven settings, and the declared account order.
//!
//! This module validates only what is self-contained (kind vocabulary
//! membership, non-empty tiers, unique tier ids, and `default_tier`
//! membership). Cross-checks against vendors and accounts belong to the
//! consumer in `cai-m`.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::kinds::{KindEntry, kinds_vocab};

fn default_unmeasured() -> String {
    "unmeasured".into()
}

fn default_declared_unmeasured() -> String {
    "declared, unmeasured".into()
}

/// Global declared account order (`p/order.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileOrder {
    #[serde(default = "default_declared_unmeasured")]
    pub status: String,
    pub account_order: Vec<String>,
}

/// Proven/declared settings for one `(kind, tier)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierSettings {
    #[serde(default)]
    pub tools: Option<bool>,
    #[serde(default)]
    pub min_context_tokens: Option<u64>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default = "default_unmeasured")]
    pub status: String,
}

/// One candidate entry within a tier's declared order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileCandidate {
    pub account: String,
    pub model: String,
    #[serde(default)]
    pub access: Option<String>,
    #[serde(default = "default_unmeasured")]
    pub status: String,
}

/// One tier on a kind's ladder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierProfile {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default = "default_unmeasured")]
    pub status: String,
    pub settings: TierSettings,
    #[serde(default)]
    pub candidates: Vec<ProfileCandidate>,
}

/// Kind profile (`p/kinds/<kind>.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindProfile {
    pub kind: String,
    #[serde(default)]
    pub description: String,
    pub default_tier: String,
    #[serde(default)]
    pub tiers: Vec<TierProfile>,
    /// Day the model list here was read, `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    /// Where it was read: an address or a command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Loaded profiles: declared account order, per-kind tier ladders, and the
/// kind vocabulary (empty when `kinds.toml` is absent).
#[derive(Debug)]
pub struct Profiles {
    pub order: ProfileOrder,
    pub kinds: BTreeMap<String, KindProfile>,
    pub kinds_vocab: Vec<KindEntry>,
}

/// Load `p/order.toml` from `path`.
pub fn load_order(path: &Path) -> Result<ProfileOrder> {
    order_file(path, false)
}

fn order_file(path: &Path, strict: bool) -> Result<ProfileOrder> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let order: ProfileOrder = crate::read::parse(&text)
        .with_context(|| format!("parse {}", path.display()))?
        .accept(path, strict)
        .map_err(anyhow::Error::msg)?;
    validate_order(&order)?;
    Ok(order)
}

fn validate_order(order: &ProfileOrder) -> Result<()> {
    if order.account_order.is_empty() {
        bail!("p/order.toml: account_order is empty");
    }
    let mut seen = HashSet::new();
    for account in &order.account_order {
        if account.trim().is_empty() {
            bail!("p/order.toml: account_order holds an empty name");
        }
        if !seen.insert(account.as_str()) {
            bail!("p/order.toml: duplicate account {account:?} in account_order");
        }
    }
    Ok(())
}

/// Load every `.toml` kind profile from `dir`, keyed by `kind`. Each file is
/// `<kind>.toml`, so that no profile stands in for another unnoticed.
pub fn load_kind_profiles(dir: &Path) -> Result<BTreeMap<String, KindProfile>> {
    kind_files(dir, false)
}

fn kind_files(dir: &Path, strict: bool) -> Result<BTreeMap<String, KindProfile>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let kp: KindProfile = crate::read::parse(&text)
            .with_context(|| format!("parse {}", path.display()))?
            .accept(&path, strict)
            .map_err(anyhow::Error::msg)?;
        if path.file_stem().and_then(|s| s.to_str()) != Some(kp.kind.as_str()) {
            bail!(
                "{}: declares kind {:?}, so its name must be {}.toml",
                path.display(),
                kp.kind,
                kp.kind
            );
        }
        out.insert(kp.kind.clone(), kp);
    }
    Ok(out)
}

/// Load `order.toml`, `kinds/`, and `kinds.toml` from `dir` (the vocabulary
/// is optional: absent `kinds.toml` means an empty `kinds_vocab`), then run
/// the self-contained profile validation.
pub fn load_profiles(dir: &Path) -> Result<Profiles> {
    profiles_in(dir, false, false)
}

/// As [`load_profiles`], refusing every unknown field: the check of the files'
/// owner.
pub fn load_profiles_strict(dir: &Path) -> Result<Profiles> {
    profiles_in(dir, true, false)
}

/// As [`load_profiles_strict`], requiring `kinds.toml` to be present and reading it once.
#[doc(hidden)]
pub fn load_profiles_strict_with_vocab(dir: &Path) -> Result<Profiles> {
    profiles_in(dir, true, true)
}

fn profiles_in(dir: &Path, strict: bool, require_vocab: bool) -> Result<Profiles> {
    let kinds_vocab_path = dir.join("kinds.toml");
    let kinds_vocab = if require_vocab {
        kinds_vocab(&kinds_vocab_path, strict)?
    } else {
        match std::fs::symlink_metadata(&kinds_vocab_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Ok(_) => kinds_vocab(&kinds_vocab_path, strict)?,
            Err(e) => {
                return Err(anyhow::Error::new(e)
                    .context(format!("cannot read {}", kinds_vocab_path.display())));
            }
        }
    };
    let order = order_file(&dir.join("order.toml"), strict)?;
    let kinds = kind_files(&dir.join("kinds"), strict)?;
    let profiles = Profiles {
        order,
        kinds,
        kinds_vocab,
    };
    validate_profiles(&profiles)?;
    Ok(profiles)
}

/// Whether `text` is a calendar day written `YYYY-MM-DD`.
pub(crate) fn is_day(text: &str) -> bool {
    text.len() == 10
        && text
            .parse::<toml::value::Datetime>()
            .is_ok_and(|d| d.date.is_some() && d.time.is_none())
}

/// Validate only the self-contained profile rules: the account order names
/// accounts, every profile `kind` is
/// declared in the vocabulary (when non-empty), no kind has empty `tiers`,
/// tier ids are unique within a kind, and `default_tier` names a tier.
pub fn validate_profiles(p: &Profiles) -> Result<()> {
    validate_order(&p.order)?;
    let vocab_ids: HashSet<&str> = p.kinds_vocab.iter().map(|k| k.id.as_str()).collect();
    for kp in p.kinds.values() {
        if kp.as_of.as_deref().is_some_and(|day| !is_day(day)) {
            bail!("p/kinds/{}.toml: as_of is not a day, YYYY-MM-DD", kp.kind);
        }
        if !vocab_ids.is_empty() && !vocab_ids.contains(kp.kind.as_str()) {
            bail!(
                "p/kinds/{}.toml: kind {:?} is not declared in p/kinds.toml",
                kp.kind,
                kp.kind
            );
        }
        if kp.tiers.is_empty() {
            bail!("p/kinds/{}.toml: no tiers declared", kp.kind);
        }
        let mut tier_ids = HashSet::new();
        for tier in &kp.tiers {
            if !tier_ids.insert(tier.id.as_str()) {
                bail!("p/kinds/{}.toml: duplicate tier {:?}", kp.kind, tier.id);
            }
        }
        if !tier_ids.contains(kp.default_tier.as_str()) {
            bail!(
                "p/kinds/{}.toml: default_tier {:?} not found in tiers",
                kp.kind,
                kp.default_tier
            );
        }
    }
    Ok(())
}

/// Position of `account` in the declared `account_order`, if present.
pub fn account_rank(order: &ProfileOrder, account: &str) -> Option<usize> {
    order.account_order.iter().position(|acc| acc == account)
}
