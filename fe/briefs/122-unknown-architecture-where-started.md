# Brief 122: the unknown architecture, said where the model is started (PLAN step 35)

Brief 116 (CL116.2 to CL116.4) put a notice on the model profile page when the installed llama.cpp does not know the
model's architecture. A user who starts or picks a model does not pass through that page. This brief adds **one muted
line of text** on two more: the configuration page and the Model profiles list. Test names cite `122 AR122.N`.

Out of scope: any change to the model profile page's notice; the Add configuration picker and the instance profile's
table (preference: the two pages below are enough); refusing a start or a save; filtering or sorting by it. Dropped
before and not reopened: the Found list behind a disclosure (CL116.9).

**Taken (coordinator, 2026-12-23): slice 122a alone.** 122b (the list) needs a manager verb and a cache for one muted line: not built.

## What each response holds today (read in the code, 2026-12-23)

| Response | Architecture | Known to llama.cpp | Read by |
| --- | --- | --- | --- |
| `GET /api/profiles/model/{id}/model-info` (`?engine=` too) | `info.architecture` | `info.architectureKnown` (`true`, `false`, `null`) (LA4) | the model profile page, and the configuration page already (`InstanceProfileModelEntry.tsx`, `readAll`: `readModelInfo(original, entry.doc.engine)`) |
| `GET /api/profiles/instance/{id}/models/{model}` (the configuration) | no | no | the configuration page |
| `GET /api/profiles/model` (the list) | **no** | **no** | the list |

So the configuration page needs **no bff or manager change**. The list needs one field, and the manager must supply it:
the bff runs as its own account and does not open model files. Asking `model-info` once per row is ruled out: each
reads the whole header of every shard (`gguf_shape::read_local_header`, 8 MiB at the first read) and answers the
tensor list.

## Slices

| Slice | Criteria | Touches |
| --- | --- | --- |
| **122a** Configuration page | AR122.1 to AR122.4 | `fe` only |
| **122b** List | AR122.5 to AR122.13 | `pai-core` (reader, client), `pai-manager` (one verb), `pai-bff` (one field), `fe` |

They are independent; 122a can ship alone. In 122b the manager and the bff come before the fe.

## 122a: the configuration page

- **AR122.1 When.** The line shows only when all hold: the configuration's engine is llama.cpp (`doc.engine`), the
  model-info read has facts, `architectureKnown === false`, and `architecture` is a string. For a configuration that
  borrows its model (a Shadow) the facts are the original's, as the page reads them today. The configuration being
  switched off changes nothing: the line is about the file.
- **AR122.2 Where and what.** A `p.muted`, the next element after the summary line (`p#instance-profile-entry-summary`,
  the sentence that names the model profile), before the name field. Its text is the existing key
  `model-profile-arch-unknown`: "The installed llama.cpp does not know this model's architecture, {0}, so it cannot load
  this model.", `{0}` in a `span.mono`. The same words as the model profile page, so the two are recognised as one
  problem. No second sentence: the remedies are on the model profile page, which the paragraph below already links
  (`instance-profile-entry-split`). No icon, no box, no button.
- **AR122.3 Never for Strata.** A Strata configuration never shows it, even if the reply said `architectureKnown:
  false`: the page checks the engine itself.
- **AR122.4 Every other state: no line and no empty element.** `true`; `null` (no architectures list installed, or no
  usable name); a missing key; a read with a `reason` (file missing, not readable, fetched at startup); a failed read.

## 122b: the list

### The field

- **AR122.5 bff.** A row of `GET /api/profiles/model` gains `unknownArchitecture`, a string: the architecture's name,
  **present only** when the profile has a llama.cpp form and the manager says the installed llama.cpp does not know that
  form's architecture. Otherwise the key is absent (known, not told, and not readable are not told apart: the list says
  nothing in all three). Absent rather than `null`, so every existing exact-row test and reader stands.
- **AR122.6 bff, the list never fails for it.** The bff asks the manager's new verb last, once the rows and the names are
  read, on the **same connect** as the signed-in user (the route keeps its one connect), under a bound of its own of
  **2 s**. Late, failed, refused, or a manager without the verb: the rows go out without the key, status 200. A list
  read that failed never asks it, and its errors (401, 403, 502, 503) are as today. A model folder on a disk that hangs
  therefore costs the list at most 2 s more, never its rows.
- **AR122.7 manager.** One additive read verb, `UnknownArchitectures` and its `As` form (guarded as `ModelInfo` is:
  `authorize_quietly`, `Control`), answering rows `(profile, architecture)`: D-Bus `a(ss)`, the pipe
  `[{"profile", "architecture"}]`. Only llama.cpp forms, only those whose architecture the installed list does not
  hold, in the pool's order. PROTOCOL goes to 28. The file of a profile is found as `model_info_in` finds it (own
  `model`, else the `[*]` one; a fetch key means no file); the name is trimmed and judged by the same
  `architecture_name` and `architecture_known` rules, so list and model page cannot disagree about a name both read.
- **AR122.8 manager, no list, no reads.** The architectures list is read once per call. Missing, unreadable or empty: the
  answer is no rows and **no model file is opened**.

### What it costs, and what is cached

- **AR122.9 A bounded read, not the header.** For a file not in the cache the manager reads the first **64 KiB** of the
  first shard only, opened as `open_regular` opens (regular files only, never blocking on a FIFO), and walks the
  key/values until `general.architecture`. Not found in those bytes, not a GGUF, or an unreadable file: no name, so no
  row. No tokenizer, no tensor list, no other shard.
  Basis: llama.cpp's own writer puts the key first (`gguf-py/gguf/gguf_writer.py`, `GGUFWriter.__init__` calls
  `add_architecture()`), and all 14 first shards and single files found on this node (2026-12-23) hold it as their first key; the 4 later
  shards, which are never read here, hold none.
  A file that puts it later gets no line in the list and still gets the notice on its page, which reads the whole header.
- **AR122.10 The cache.** The manager keeps in memory, per resolved path, the file's length, its modification time and
  the name read (or that there was none). Same length and time: the file is not opened. Changed: read again. A path no
  profile names any more leaves the cache at the next call. What is cached is the **name**, never the verdict: the
  architectures list is read at each call, so updating llama.cpp clears the line at the next read of the page with no
  manager restart. An error other than "not a GGUF" (a missing or unreadable file) is not cached.
  Cost: one `stat` per llama.cpp profile at each list, plus one 64 KiB read per profile after a manager start or a
  changed file. No disk state.

### The line

- **AR122.11 When and where.** With a non-empty string in `unknownArchitecture`, and `engines` holding llama.cpp, the name
  cell holds a `span.profile-arch`, after the engines line and before the tags, outside the span that names the row's link
  and delete (so their accessible names do not change). Any other value of the key (absent, `null`, a number, `""`):
  no line, and the row and the list still read. A row with a Strata form alone, or with no engine, never shows it.
- **AR122.12 What.** New key `model-profiles-arch-unknown`: "llama.cpp cannot load it: unknown architecture {0}", `{0}` in a
  `span.mono`. The outcome first, then the cause in the words llama.cpp's own log uses. It names llama.cpp, so on a row
  with both engines it does not read as a verdict on Strata. No link in it: the row's name leads to the page with the
  remedies, one click.
- **AR122.13 Look.** `.profile-arch` shares `.profile-tags`' rule (block, `--muted`, `--fs-sm`, `overflow-wrap: anywhere`).
  **Not** the class `.muted`: the sheet hides `.model-profiles td:first-child .muted` from 480 px up
  (`fe/src/index.css`), so the line would show on a phone only. The line shows at every width.

## Layout and accessibility (both slices)

- 320 px and 200 % text: the lines wrap in their column, a 64-character name with no break point breaking inside its
  span; no sideways scroll, the list's delete buttons inside the table's box
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). On the
  configuration page, if `p.muted` does not break the span by inheritance, the span takes `overflow-wrap: anywhere`.
- The words carry the meaning; no colour, icon or tip does
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). `--muted` keeps its measured contrast (`fe/DESIGN.md`, the
  token table; [1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum)).
- Neither line is a live region or an alert (ruled): each arrives with the page's content, not after an action of the
  user, and a list of several such rows would speak them all. The screen reader meets each in reading order, right after
  the name it is about ([1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)). No Tab stop is added and no focus
  moves; the tab order is unchanged.

## Strings (`fe/src/strings/en_US.json`)

New, one: `"model-profiles-arch-unknown": "llama.cpp cannot load it: unknown architecture {0}"`.
Reused unchanged: `model-profile-arch-unknown`. No manager or bff text (`cli.toml` unchanged).

## Tests

New:
- `fe/src/ConfigurationArchUnknown122.test.tsx` (AR122.1 to .4): shown on `false` with a name, text, place and
  `span.mono`; shown for a Shadow from its original's facts; absent for `true`, `null`, a missing key, a `reason`, a
  failed read; absent on a Strata configuration whose reply says `false`.
- `fe/src/ModelProfilesArchUnknown122.test.tsx` (AR122.11 to .13): the line, its place, the link's and the delete's names
  unchanged; none for each malformed value, with the list still drawn; none on a Strata-only row; shown on a two-engine
  row; the class is not `muted`.
- `pai-bff` route tests (AR122.5, .6): the key present, absent; the verb failing, refused, and later than the bound, each a
  200 with every row.
- `pai-core` (AR122.9): the key first; after `split.*` keys; past the bound; not a GGUF; cut short.
- `pai-manager` (AR122.7, .8, .10): the rows; a Strata-only profile absent; no list, no file opened; unchanged file not
  opened twice; a changed file read again; a changed architectures list changes the answer from the cached name.

Existing tests that change: only the protocol pins, 27 to 28: `crates/manager/src/tests/s8d2_strata_scan.rs` 913,
`pipe_client.rs` 4010, `dbus_client.rs` 1301. `ModelArchUnknown116.test.tsx`, `ModelProfilesEngines121.test.tsx` and the
bff's exact-row tests must pass **unedited**; the new client method gets a default in the `ManagerClient` trait (no rows),
so the fakes do not change. The pins
of one connect and its principal in `crates/bff/tests/model_profiles.rs` stand too (AR122.6).

## Stub and UX check

- `fe/ux/stub.py`: with the existing `arch=unknown`, the list's row `Qwen3-27B` also carries `unknownArchitecture`, the
  same 64-character name; `known` and `nolist` leave the key out. The model-info reply already follows `arch`.
- `fe/ux/check.js`, two states, `session=admin&arch=unknown`:
  - `instance-profile-entry-arch-unknown` (the `ENTRY` hash): the line is the summary's next element sibling, the span's
    rects stay inside the paragraph, no sideways scroll.
  - `model-profiles-arch-unknown` (`#/profiles/model`): the row's `.profile-arch` is **visible at 1280 and at 320 px**, on
    its own line under the name, every delete button inside `.table-scroll` (`scrollWidth` = `clientWidth`). One line only:
    the other rows have none.

## Docs that follow (the `docs` agent)

`fe/briefs/api-contract.md` and `crates/bff/README.md` "The list" (the field, AR122.5 and .6), `crates/README.md` (the
verb, protocol 28), the page rows of `crates/bff/README.md`. `fe/DESIGN.md` needs no change: no new component or token.
