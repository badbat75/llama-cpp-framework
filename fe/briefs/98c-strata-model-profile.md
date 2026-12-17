# Brief 98c: the Strata model profile page (S7w, slice c; user 2026-12-16)

Criteria **98c.n**. Reads `98-strata-web-ui.md` first (decisions 0.4, 0.5, 98.5 the create, 98.10 the unavailable
state). No em-dashes. Edit no code here.

Source of the keys: `crates/core/src/strata_cfg.rs` `MODEL_KEYS` (21), `check_model_value`, S5 decisions 2, 3, 6, 7;
the texts: `build/linux/strata-params.md` section 3 (a local inventory of 0.1.60.1: its "guess" cells are not used in
a hint) and the strata-framework `docs/findings.md`.

## 0. What exists and what differs on purpose

- The llama.cpp model profile page is `#/profiles/model/<id>` (`ModelProfilePage.tsx`, the cards of
  `ModelProfileCards.tsx`, the Assets card with the model file, GGUF facts, Duplicate, Shadows list, Tags card, Delete
  in the Save bar). A Strata profile uses the same route and shell: heading, name pencil (`display-name` is the name,
  never a field), the summary line naming the engine (existing), Tags, the **Shadows** list ("configurations") and
  Delete, disabled while any configuration exists (existing rule). The form is Strata's own, below.
- Not drawn for Strata: the Assets card's model file, the GGUF facts and `model-info`, the file pickers, the
  Hugging Face parts, the llama.cpp cards. No `projectUrl`. Strata's files are named by path, as text, by the
  administrator who prepared them (first milestone; S8d6 adds a scan and a prepare button later).
- The keys that belong to the **configuration** (`gpu`, `max-context`, `kv`, the memory and placement keys) are not
  here: they are Strata's Shadow keys (98d), as llama.cpp's placement keys are the entry's.

## 1. The document and the save

`GET /api/profiles/model/{id}`: the llama.cpp envelope with `engine: "strata"`:
`{"id", "name", "engine", "engineAvailable", "enabled": true, "values": {<key>: <text>}, "projectUrl": null,
"revision", "usedBy", "tags", "shadows": [...]}`. `PUT` takes `{"values": {<key>: <text>|null}, "revision"}` (null clears
the key; the llama.cpp rule), answers `{"revision", "running", "notConverged"}`, 409 `stale-revision`, and a 422 with
`field` the key. The manager checks each value with `check_model_key` and `check_model_value`.

- **98c.B1** The bff serves the document and the save for a profile in Strata's pool; a key outside the 21 is 422
  `model-profile-unknown-key` (`field` the key); `name`, `tags` and the delete go through the existing routes.

## 2. The cards (open: Model files; folded: the others, as the llama.cpp page folds)

A value is a text; a path is a `TextField` (mono, not spell-checked: the field's own rule), a number an optional
`DefaultBoxField` (box `option-default`, ticked = key absent).

**Card `strata-model-files` ("Model files")**, first, the place directly under which S8d6 puts its scan card:

| Key | Label key | Control | Absent | Hint key | Refusals under the field |
| --- | --- | --- | --- | --- | --- |
| `shape` | `strata-model-shape` | `SelectField`: `option-default`, then `q4_lite`, `hy4`, `inkling2` (literal names, data) | default | `strata-model-shape-hint` | `not-one-of`, `strata-shape-engine` |
| `arch` | `strata-model-arch` | `TextField` | unset | `strata-model-arch-hint` | none |
| `pack` | `strata-model-pack` | `TextField`, a folder | unset | `strata-model-pack-hint` | `strata-model-key-missing` |
| `native` | `strata-model-native` | `TextField`, the first file of the GGUF | unset | `strata-model-native-hint` | `strata-model-key-missing` |
| `ple-gguf` | `strata-model-ple` | `TextField` | unset | `strata-model-ple-hint` | none |
| `native-dense-gguf` | `strata-model-dense` | `TextField` | unset | `strata-model-dense-hint` | none |
| `mtp` | `strata-model-mtp` | `TextField` (a path or a number) | unset | `strata-model-mtp-hint` | none |
| `expert-profile` | `strata-model-expert` | `TextField` | unset | `strata-model-expert-hint` | none |
| `expert-profile-save` | `strata-model-expert-save` | `TextField` | unset | `strata-model-expert-save-hint` | `strata-write-path` |
| `tokenizer` | `strata-model-tokenizer` | `TextField` | unset (the pack's) | `strata-model-tokenizer-hint` | none |
| `mmproj` | `strata-model-mmproj` | `TextField` | unset | `strata-model-mmproj-hint` | none |

**Card `strata-model-speculation` ("Speculation")**: `spec` (`strata-model-spec`, whole number from 1) and `spec-min-p`
(`strata-model-spec-min-p`, 0 to 1), each a `DefaultBoxField`; refusals `not-whole-number-in-range`, `not-a-number`,
`share-out-of-range`.

**Card `strata-model-sampling` ("Sampling and reasoning")**: `temperature`, `top-p`, `top-k` (whole 1 to 64),
`min-p`, `presence-penalty`, `repetition-penalty`, each a numeric `DefaultBoxField` (labels `strata-model-temperature`,
`-top-p`, `-top-k`, `-min-p`, `-presence`, `-repetition`), then `reasoning-effort` (`strata-model-effort`, a
`TextField`, placeholder `strata-model-effort-placeholder`). Refusals: `strata-sampling-out-of-range`,
`not-a-number`, `not-whole-number-in-range`, `share-out-of-range`.

## 3. Criteria

- **98c.1** The page for a Strata document draws the shell above and exactly the three cards in this order; none of the
  llama.cpp cards, the Assets card, the GGUF facts, a file picker or a Hugging Face control (a test finds none of the
  llama.cpp card headings or `model-profile-engine`'s Assets row). The summary line names the engine (existing).
- **98c.2** Read, change and save as 98b.2: the rows changed are the body's `values`, `null` for a row put back to its
  default; a key the file holds that the fe has no row for cannot occur (the closed list), so none is shown raw.
- **98c.3** When `pack` or `native` is empty (as read, and live as the user clears it) a Notice (icon, no role)
  `strata-model-incomplete` stands above the first card: an instance cannot start with this profile until both are
  named. It is information, not an error, and clears as soon as both are filled; the first card's two rows carry the
  `required` hint line. Saving an incomplete profile is allowed (the instance's start refuses it by
  `strata-model-key-missing`, which the instance page already shows as a start refusal with `api-strata-model-key-missing`).
- **98c.4** A refusal keyed to a row (`field` the key) shows under it with focus and `aria-invalid`, as 98b.4; a
  `strata-write-path` on `expert-profile-save` names the two folders the manager allows in its text; the draft is kept.
- **98c.5** A path row has a visible label, an About toggle, a placeholder that says what empty means (the keys of section 4, never `option-default`), no browse
  button, no autocomplete, no spelling aids (the TextField rule); a path is sent trimmed of spaces and tabs.
- **98c.6** The numeric rows: a ticked box disables the input, so the box takes the focus (the page's 5.2 rule); an
  unticked row with text that is not a number shows the page's client text under it and sends nothing; ranges are the
  manager's, shown by 98c.4. The float rows follow the page's convention (a decimal comma is accepted and sent as a
  point): `temperature`, `presence-penalty`, `repetition-penalty` show `field-error-decimal`; `top-p`, `min-p`,
  `spec-min-p` show `field-error-share`. The whole rows, `spec` and `top-k`, keep `field-error-number-min` (`spec`) and
  `field-error-number` (`top-k`, 1 to 64). (Reviewer, 2026-12-17: `field-error-number` is worded "whole number", wrong for a decimal.)
- **98c.7** The Shadows list shows the profile's configurations as for llama.cpp (name, enabled, link to its page),
  and Delete is disabled with its existing tip while any exists.
- **98c.8** Keyboard, screen reader, 320 px, 200 %, dark, forced colours: as 98b.7 and 98b.8; the three cards fold
  and open as the others (a `<details>`-free button with `aria-expanded`, the page's own, `Card` and `useCardMemory`).
  The llama.cpp page's `CardControls` (open all, close all) and jump list are NOT drawn: three cards need neither. The UX check gains the page: state `model-profile-strata` (`strata-a`, both files named, Speculation opened), and a second state `model-profile-strata-incomplete` on a Strata fixture with an empty `pack` (the stub's `strata-b`), whose `expect` is the text of `strata-model-incomplete` and whose `pack` row shows its placeholder `not set`.

## 4. Strings

```json
"strata-model-files": "Model files",
"strata-model-speculation": "Speculation",
"strata-model-sampling": "Sampling and reasoning",
"strata-model-incomplete": "This model profile cannot start an instance until its pack and its model file are named.",
"strata-model-shape": "Shape",
"strata-model-shape-hint": "Which engine program runs the model: default is the general engine, the others are special programs built for one model family.\ndefault = the general engine.\nKey: shape",
"strata-model-arch": "Architecture",
"strata-model-arch-hint": "The model family, such as qwen35moe, which selects the model card's sampling defaults. Leave empty unless the model's setup names it.\nKey: arch",
"strata-model-pack": "Pack folder",
"strata-model-pack-hint": "Required to start. The folder of Strata's repacked weights, with the tokenizer inside it.\nKey: pack (flag --pack)",
"strata-model-native": "Model file",
"strata-model-native-hint": "Required to start. The first file of the model's GGUF. A model in several parts names the first part.\nKey: native (flag --native)",
"strata-model-ple": "Per-layer embeddings file",
"strata-model-ple-hint": "The GGUF with a Gemma-style model's per-layer embeddings. Empty for other models.\nKey: ple-gguf (flag --ple-gguf)",
"strata-model-dense": "Dense weights file",
"strata-model-dense-hint": "A GGUF with the model's dense weights, for the models whose setup names one.\nKey: native-dense-gguf (flag --native-dense-gguf)",
"strata-model-mtp": "Multi-token prediction",
"strata-model-mtp-hint": "The multi-token prediction head: for some models the path of its file, for others a number from 1 to 3. Empty turns it off for a model that has none.\nKey: mtp (flag --mtp)",
"strata-model-expert": "Expert profile",
"strata-model-expert-hint": "The file listing a mixture-of-experts model's hot experts, so the engine keeps those on the card. Empty for a dense model.\nKey: expert-profile (flag --expert-profile)",
"strata-model-expert-save": "Expert profile output",
"strata-model-expert-save-hint": "When set, the engine writes the expert profile it learns here. The path must be absolute and under the node's models folder or the instance's state folder.\nKey: expert-profile-save (flag --expert-profile-save)",
"strata-model-tokenizer": "Tokenizer folder",
"strata-model-tokenizer-hint": "The tokenizer's folder.\nEmpty = the tokenizer folder inside the pack.\nKey: tokenizer",
"strata-model-mmproj": "Picture projector file",
"strata-model-mmproj-hint": "The multimodal projector the picture reader needs. Set it to turn vision on in a configuration.\nKey: mmproj",
"strata-model-arch-placeholder": "none",
"strata-model-pack-placeholder": "not set",
"strata-model-native-placeholder": "not set",
"strata-model-ple-placeholder": "none",
"strata-model-dense-placeholder": "none",
"strata-model-mtp-placeholder": "off",
"strata-model-expert-placeholder": "none",
"strata-model-expert-save-placeholder": "not saved",
"strata-model-tokenizer-placeholder": "the pack's tokenizer",
"strata-model-mmproj-placeholder": "no picture reader",
"strata-model-spec": "Draft window",
"strata-model-spec-hint": "How many tokens the speculative draft proposes at once. Larger windows are slower when the drafts miss.\ndefault = the model's own setting.\nKey: spec (flag --spec)",
"strata-model-spec-min-p": "Draft confidence",
"strata-model-spec-min-p-hint": "The least confidence, from 0 to 1, a drafted token needs to be proposed.\nKey: spec-min-p (flag --spec-min-p)",
"strata-model-temperature": "Temperature",
"strata-model-top-p": "Top-p",
"strata-model-top-k": "Top-k",
"strata-model-min-p": "Min-p",
"strata-model-presence": "Presence penalty",
"strata-model-repetition": "Repetition penalty",
"strata-model-sampling-hint": "The defaults for a request that sends none. A client that sends its own value overrides them.\ndefault = the model card's value.\nRanges: temperature and presence penalty 0 or more; top-p above 0 to 1; top-k 1 to 64; min-p 0 to 1; repetition penalty above 0.",
"strata-model-effort": "Reasoning effort",
"strata-model-effort-placeholder": "the engine's default",
"strata-model-effort-hint": "The reasoning level for a request that names none, in the engine's own words, such as low.\nKey: reasoning-effort",
"api-strata-model-key-missing": "This Strata model profile has no {0}, which its settings need.",
"api-strata-shape-engine": "The shape {0} has no single engine program in the installed {1} build.",
"api-strata-write-path": "{0} = `{1}` must be an absolute path with no .., inside the node's models folder or the instance's state folder.",
"api-strata-sampling-out-of-range": "{0} = `{1}` is outside what the engine takes: temperature and presence penalty 0 or more, repetition penalty above 0, top-p above 0 to 1, min-p 0 to 1.",
"api-model-profile-unknown-key": "{0} is not a Strata model profile setting."
```

`strata-model-sampling-hint` is the one hint the six sampling rows share (one About toggle on the card's first row,
`strata-model-temperature`; the rows after it carry none, as the llama.cpp sampling rows do). Wording is the
designer's; the claims to check in the Strata sources before the coder ships them (marked in the inventory as
"guess" or unread): `arch` selecting the sampling defaults (read in S5 decision 3: `model_arch` None = no model-card
defaults, Terminal `server.py` 4642), `shape` meaning "a program built for one model family" (S5 decision 6 and
`ARCHITECTURE.md` (2): `default`, `q4_lite`, `hy4`, `inkling2` are engine programs), `mtp` as a path or a number
(inventory section 3: Flash-Next a path, Qwen3.6 numeric 1..3), and `native-dense-gguf` (named in the live run
config, its meaning not in the inventory: if the coder cannot source it, the hint is cut to "Key and flag" only).

## 5. Out of scope

S8d6's scan and prepare card and the download progress; an Auto fill of the files from a folder; a check that a path
exists (the manager refuses at start); moving a profile between engines.
