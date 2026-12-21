# caip

`caip` is letter `p` of the `cai` family: **Profiles** for `cai` — the
model-work kind vocabulary, per-kind tier ladders with proven settings, and the
declared account order.

## Data layout

```
data/order.toml        declared account order
data/kinds.toml        the kind vocabulary (one [[kind]] table per kind)
data/kinds/<kind>.toml  per-kind tier ladder and candidate settings
```

Settings stay declared data: no private values, no deployment details. The
crate validates only what is self-contained (vocabulary shape, origin,
modality whitelists and unique ids); cross-checks against vendors and accounts
belong to the consumer.

The data was moved from the `cai` root repository.

## Proven-settings reporting

`caip::report` provides pure, deterministic reporting over run records
(`RunRecord`, mirrored from `cai-u`) joined by `order_id` with verdict records
(`VerdictRecord`, mirrored from `cai-e`, using `LAND` / `FIX` verdicts; when an
order has multiple verdicts, the last one wins, and orders with no verdict
count in `attempts` only).

- `summarise` groups runs by `(kind, tier, account, model)` and computes
  `cost_known` and `cost_per_landed`. Unknown costs (`None`) are counted in
  `cost_unknown_count` and are never invented or silently replaced.
- `is_proven` marks a row proven when `landed >= 1`.
- `proven_candidates` looks up declared profile candidates that have a proven
  row, returning sorted, deduplicated entries. `caip` does not rank, score, or
  pick models or accounts.
- `render_table` formats a deterministic text table; machine output uses the
  derived `serde::Serialize` implementations.

## Gate

From the crate root:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception.
