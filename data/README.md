# Data that is the same for everybody

`kinds.toml` names the kinds of work a model can be asked for, one `[[kind]]` table each: `id`,
`label`, `shape`, `modalities_in`, `modalities_out`, `origin`.

- `origin = "huggingface"`: taken word for word from `https://huggingface.co/api/tasks`; no other
  name is made up for a task that has one there.
- `origin = "ours"`: work of agents that is missing there, each with a `why` of one line.
- Shapes: `generate` (prompt to content), `understand` (content to structured answer), `embed`
  (content to vectors), `predict` (numbers to numbers), `act` (task to work with tools).
- Modalities: `text`, `image`, `audio`, `video`, `3d`, `tabular`, `vector`, `number`,
  `structured`, `action`. The first of `modalities_in` is what the kind cannot do without: with
  `["image", "text"]` an order has to bring a picture, with `["text", "image"]` words are enough.

`prompt/<reader>.toml` says how one model wants to be asked, each rule with the address it was
read at. A sheet is compiled in once it is named in `BUILT_IN` (`src/prompt.rs`); a test says so
when one is missing there.
