# caip

`caip` is letter `p` of the `cai` family: **Profiles** for `cai` — the
model-work kind vocabulary, per-kind tier ladders with proven settings, and the
declared account order.

## Data layout

The same for everybody, and built in (`built_in_kinds`, `built_in_sheets`):

```
data/kinds.toml              the kinds of work (one [[kind]] table for each)
data/prompt/<reader>.toml    how a model wants to be asked
```

Who does what is said by whoever has the accounts, in a folder of profiles (`load_profiles`;
examples stand in [`cai`](https://git.corbet.ch/corbet-ai/cai), below `examples/profiles`):

```
order.toml                   declared account order
kinds/<kind>.toml            per-kind tier ladder and candidate settings
kinds.toml                   the kinds of work, where the built-in ones are not enough
prompt/<reader>.toml         prompt sheets, instead of the built-in ones
```

`caip check` owns these files and refuses every field it does not know. The
library passes over an added field with a notice naming the file; a field about
zones, prices or rights (`off` and `serves` among them), at any depth, it refuses
too. `schema = 1` (or nothing) at the top of a file; a higher number says a field
changed its meaning and is refused.

A kind profile may date its model list with `as_of = "YYYY-MM-DD"` and `source`
(an address or a command). Nothing is dated that was not read there.

Settings stay declared data: no private values, no deployment details. The
crate validates only what is self-contained (vocabulary shape, origin,
modality whitelists and unique ids); cross-checks against vendors and accounts
belong to the consumer.

The data was moved from the `cai` root repository.

## Proven-settings reporting

`caip::report`, behind the `report` feature (off by default), is a lookup over
[`caiu`](https://git.corbet.ch/corbet-ai/caiu)'s summary of the run journal and
the events [`caie`](https://git.corbet.ch/corbet-ai/caie) records. The join and
the cost rules are `caiu`'s: a `LAND` verdict is a reviewer's word and only a
reported landing proves one, a piece counts once however many attempts it took,
and a cost nobody reported is unknown, never zero.

- `summarise` reads the journals and returns `caiu`'s rows per
  `(kind, tier, offer)`, with what no row could take.
- `is_proven` marks a row proven when a piece the factory reported landed was
  landed by one of its attempts.
- `proven_candidates` looks up declared profile candidates that have a proven
  row, returning sorted, deduplicated entries. `caip` does not rank, score, or
  pick models or accounts.
- `render_table` formats a text table; machine output uses the derived
  `serde::Serialize` implementations.

## Command

Read-only. `DIR` is a folder of profiles.

```sh
caip check --profiles DIR
caip kinds --profiles DIR [--shape act] [--json]
caip order --profiles DIR [--json]
```

Exit status `0`; `1` when the data or a value given is invalid (an unknown shape
included); `2` when the command line cannot be read or a file cannot be.

## Gate

From the crate root:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception.
