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

## Gate

From the crate root:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Licence

LGPL-3.0-only WITH LGPL-3.0-linking-exception.
