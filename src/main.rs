//! `caip`: read the profiles of a directory. Nothing is written.
//!
//! Exit status `0`, `1` when the data is invalid, `2` on a usage or file error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use caip::{filter_kinds_by_shape, load_kinds_vocab, load_order};
use clap::{Args, Parser, Subcommand};

/// The model-work kinds, their tier ladders and the declared account order.
#[derive(Parser)]
#[command(name = "caip", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Dir {
    /// Directory with order.toml, kinds.toml and kinds/<kind>.toml
    #[arg(long, value_name = "DIR")]
    profiles: PathBuf,
}

#[derive(Subcommand)]
enum Command {
    /// Validate order.toml, kinds.toml and every kind profile
    Check {
        #[command(flatten)]
        dir: Dir,
    },
    /// List the kind vocabulary
    Kinds {
        #[command(flatten)]
        dir: Dir,
        /// Only kinds of this shape
        #[arg(long)]
        shape: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show the declared account order
    Order {
        #[command(flatten)]
        dir: Dir,
        #[arg(long)]
        json: bool,
    },
}

fn check(dir: &Path) -> Result<String> {
    // `load_profiles` allows a directory without a vocabulary; a check does not.
    let profiles = caip::profile::load_profiles_strict_with_vocab(dir)?;
    // A missing prompting directory means no sheets and is valid.
    let sheets =
        caip::prompting::load_sheets_strict(&dir.join("prompting"), &profiles.kinds_vocab)?;
    Ok(format!(
        "ok: {} kinds, {} kind profiles, {} accounts, {} prompting sheets",
        profiles.kinds_vocab.len(),
        profiles.kinds.len(),
        profiles.order.account_order.len(),
        sheets.len()
    ))
}

/// Left-aligned columns under their names.
fn table(head: &[&str; 4], rows: &[Vec<String>]) -> String {
    let head: Vec<String> = head.iter().map(|&h| h.to_owned()).collect();
    let lines = || std::iter::once(&head).chain(rows);
    let mut widths = [0; 4];
    for line in lines() {
        for (width, cell) in widths.iter_mut().zip(line) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let out: Vec<String> = lines()
        .map(|line| {
            let cells: Vec<String> = line
                .iter()
                .zip(widths)
                .map(|(cell, width)| format!("{cell:<width$}"))
                .collect();
            cells.join("  ").trim_end().to_owned()
        })
        .collect();
    out.join("\n")
}

fn run(command: Command) -> Result<String> {
    Ok(match command {
        Command::Check { dir } => check(&dir.profiles)?,
        Command::Kinds { dir, shape, json } => {
            let all = load_kinds_vocab(&dir.profiles.join("kinds.toml"))?;
            let kinds = filter_kinds_by_shape(&all, shape.as_deref())?;
            if json {
                serde_json::to_string(&kinds).context("encode kinds")?
            } else {
                let rows: Vec<Vec<String>> = kinds
                    .iter()
                    .map(|k| {
                        vec![
                            k.id.clone(),
                            k.shape.clone(),
                            k.origin.clone(),
                            k.label.clone(),
                        ]
                    })
                    .collect();
                table(&["id", "shape", "origin", "label"], &rows)
            }
        }
        Command::Order { dir, json } => {
            let order = load_order(&dir.profiles.join("order.toml"))?;
            if json {
                serde_json::to_string(&order).context("encode order")?
            } else {
                order.account_order.join("\n")
            }
        }
    })
}

fn main() -> ExitCode {
    // clap prints usage errors itself and exits 2.
    match run(Cli::parse().command) {
        Ok(out) => {
            use std::io::Write;
            match writeln!(std::io::stdout(), "{out}") {
                Ok(()) => ExitCode::SUCCESS,
                // A reader that stopped early, as `head` does, is no failure.
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("caip: cannot write: {e}");
                    ExitCode::from(2)
                }
            }
        }
        Err(e) => {
            eprintln!("caip: {e:#}");
            let file = e.chain().any(|c| c.is::<std::io::Error>());
            ExitCode::from(if file { 2 } else { 1 })
        }
    }
}
