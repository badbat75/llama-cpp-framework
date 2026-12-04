# Brief 38: Browse the models folder and search Hugging Face, for every model file field

User, 2026-12-04: when a model profile names a model file, (1) a **Browse** dialog over the model files
in the node's models folder, and (2) a **Hugging Face search** dialog: type a query, get the GGUF
repositories (sorted by downloads, likes or last update), pick one, then its quants (sizes, shards) to
choose the file ("repos, then quants"). Same day, added: both apply to **every file field**, wherever it
is edited: the main model, the multimodal projector (`mmproj`) and the draft model (speculative
decoding). One reusable picker, attached to each field.

Criteria are numbered **38 X.n**; test names cite them so (`38 B.4`). No `38 ` id exists in `fe/src`
(grep, 2026-12-04).

| Sub-slice | Criteria | Holds | Needs |
|---|---|---|---|
| **38H** (bff) | 38 H.1 to 38 H.10 | `GET /api/hf/search` | nothing: checked by the architect, `ARCHITECTURE.md` (10) |
| **38K** (bff, core, app) | 38 K.1 to 38 K.7 | the save takes `mmproj`, `model-draft`, `hf-repo-draft` | nothing: checked by the architect, `ARCHITECTURE.md` (10) |
| **38B** | 38 B.1 to 38 B.12 | the Browse dialog, on the main model field (create form and Assets card) | nothing: the folder read is served |
| **38S** | 38 S.1 to 38 S.13 | the Search dialog, on the main model's Hugging Face choice | 38H (the tester stubs section 5's shape meanwhile) |
| **38F** | 38 F.1 to 38 F.11 | the projector and the draft model as editable fields with the same picker | 38K, 38B, 38S |

Order: 38B now (beside 38H and 38K); 38S after 38H; 38F last. A tester on any web sub-slice reads
sections 0 to 4 and its own criteria.

## 0. What exists (read on main at 4417d7df)

- **The model source picker** (`fe/src/ModelSource.tsx`, brief 22 22P, `fe/DESIGN.md` 5.2 "Model source
  picker"): a radio choice "A model file" / "A Hugging Face repo" (the create form adds "A copy of
  another model profile"); the file is the APG combobox over `GET /api/node/model-files` (at most 50
  options, the six `NOT_A_MODEL` words filtered out: `ModelSource.tsx` 69); the repo is a text field and
  **Show quants** (`GET /api/hf/files?repo=`), the quants a radio group (`quantLabel` 166: tag, size,
  parts, llama.cpp's default). "Only listed items" (brief 22 decision 3): a value is a pick from a list,
  never typed text. Hosts: `fe/src/NewModelProfile.tsx` 483 (inside its `form`, 400) and the Assets card
  of `fe/src/ModelProfilePage.tsx` 1997.
- **The projector and the draft model are read-only today**: the Assets card's rows `MMProj` and
  `Draft model` (`ModelProfilePage.tsx` 236, 237, `assetRows`), because `mmproj` and `model-draft` are in
  `MODEL_PROFILE_KEYS_NOT_ON_WEB` (`crates/core/src/checks.rs` 441, "The Assets card's file picks, until it
  exists"): a save naming them is 400. The Vision card (`ModelProfileCards.tsx` 989, `needsFile mmproj`)
  and the draft rows (616 to 634, `rule: 'file', key: 'model-draft'`) are gated on those values; the
  instance profile entry reads both from the model (`InstanceProfileModelEntry.tsx` 196 `FROM_MODEL`).
- **The folder read** `GET /api/node/model-files` (`crates/bff/README.md` 453): `dir`, `files[{path,
  size, shards, category}]` (`category` the first subfolder or `null`), `truncated` (5 000 rows), `error`
  `models-dir-unreadable`; a split model is one row, its first shard. No cache.
- **The listing** `GET /api/hf/files?repo=` (`crates/bff/README.md` "The Hugging Face file listing"):
  rows `{tag, file, shards, size, sha256, sidecars{mmproj}, value{hf-repo, hf-file?}, default}`; the
  bff's own curl runner (`-q`, no `-L`, `proto =https`, connect 10 s, max 20 s, 16 MiB), fixed endpoint,
  10 min cache per repo, 2 listings at once (429 `hf-busy`), the node account's token when fresh.
- **The CLI's search** (`crates/app/src/hf.rs` 34 to 78, `search_url` 522, `hits_from_search` 572): one
  `GET /api/models?search=<q>&filter=gguf&sort=downloads&direction=-1&limit=30&expand[]=downloads,gated,
  private,siblings,gguf`, the brackets percent-encoded; every `id` held to `valid_repo_id`; quant tags per
  row from the file names (`quants_of`), the MoE or dense marker (`model_kind`, `kind_label`);
  `classify_input`: a text `parse_spec` accepts is a repo, not a query; `parse_query`: trimmed, spaces
  folded, at most 200 characters, no control character. It lives in `pai-app`, which `pai-bff` does not
  link.
- **llama.cpp's keys** (`common/arg.cpp` at the release tag **v1.1.0**, the engine's clone, as
  `ARCHITECTURE.md` "(10) Searching Hugging Face and the optional file fields" reads it): `--hf-repo` "mmproj is also
  downloaded automatically if available. to disable, add --no-mmproj"; `--mmproj` "note: if -hf is used,
  this argument can be omitted"; `--mmproj-url URL`; `--hf-repo-draft` (`-hfd`) "Same as --hf-repo, but
  for the draft model" (alias of `--spec-draft-hf`), with **no** `--hf-file-draft`; `--model-draft FNAME`
  (alias of `--spec-draft-model`) sets the draft's path **and** its `hf_file`, "used if --spec-draft-hf is
  set" (`arg.cpp` 4336 to 4342). Every spelling of an option, dashes removed, is a `--models-preset` key
  (`common/preset.cpp` 251 to 261), so `mmproj`, `model-draft` and `hf-repo-draft` are accepted keys.
- **The Hugging Face search API**, measured 2026-12-04 with curl against huggingface.co (the list route
  is not in the Hub's OpenAPI file, https://huggingface.co/.well-known/openapi.json, so this is a real run,
  not a documented contract): `sort=downloads`, `likes`, `lastModified` and `trendingScore` each answer
  200 in that order; `expand[]=likes` and `expand[]=lastModified` add those fields; more rows are paged
  by a `Link: <...&cursor=...>; rel="next"` header; no match is `[]`; the headers say
  `ratelimit-policy: "fixed window";"api";q=500;w=300` (500 calls per 300 s, unauthenticated). 30 rows
  with `siblings` and `gguf` weighed 319 KB (`qwen3`) and 144 KB (`llama`), 58 KB without `gguf` (the
  chat templates), in under 0.5 s.
- **Dialog** (`fe/src/Dialog.tsx`, `fe/DESIGN.md` 5.2): native `<dialog>`, `showModal()`, `h2` named by
  `aria-labelledby`, Escape closes, the opener takes the focus back, a visible button does what Escape
  does; `.dialog` is 28rem wide (`index.css` 3304). Used today for sign-in and Discard only. No
  `createPortal` in `fe/src` yet.

## 1. Decisions (each a preference unless it cites a source)

1. **One picker, three field kinds.** Every model file field is the existing source picker, given a
   kind: `model` (main model), `mmproj` (projector), `draft` (draft model). Each file choice gets a
   **Browse** button after its combobox; each Hugging Face choice gets a **Search Hugging Face** button
   after Show quants. The combobox and the repo field stay: typing part of a known name, or pasting a
   repo address, is still the fastest path (two clicks fewer than a dialog); the dialogs are for looking.
   Better than replacing the combobox: no test of 22P is lost and keyboard users keep the quick path
   (user, 2026-12-04: keep the typing fields beside the dialogs).
2. **What each kind lists, and what a pick writes.**

   | Kind | Folder files offered | Hugging Face | Keys a pick writes |
   |---|---|---|---|
   | `model` | names without the six `NOT_A_MODEL` words (as today) | yes: search and quants | `model`, or `hf-repo` (+ `hf-file`) |
   | `draft` | the same as `model` | yes: search and quants, only quants whose `value` has no `hf-file` | `model-draft`, or `hf-repo-draft` |
   | `mmproj` | names holding `mmproj` | **no** (below) | `mmproj` |

   A draft quant whose `value` carries `hf-file` (several files share its tag) is shown disabled with
   the reason `hf-quant-draft-ambiguous`: here a repo draft is named by its tag alone. llama.cpp has no
   `--hf-file-draft`; `model-draft` doubles as the draft's `hf_file` when a draft repo is set (section 0),
   but one key with two meanings would also fail the walk check of `model-draft` (38 K.2), so the web
   never writes that pair (38 K.4) and the ambiguous quant stays disabled. The projector has no Hugging Face search: llama.cpp has no repo key for it, and
   with a Hugging Face main model it downloads the repo's projector by itself (section 0). Its field says
   so when the main model is a repo (`mmproj-from-repo`, naming `sidecars.mmproj` when the listing gave
   one). `--mmproj-url` would allow it; left out (user, 2026-12-04: the projector is local only).
3. **The projector and the draft model are optional.** Their picker adds a first choice **None**
   (`model-source-none`), checked when the profile names neither key; saving None removes the keys
   (`mmproj`; `model-draft` and `hf-repo-draft`). The main model has no None (a profile needs a model,
   `model-profile-no-model`).
4. **The Browse dialog lists every offered file, grouped by folder**, not a folder tree: the walk is 6
   deep and at most 5 000 rows, a tree would cost a click per level. Groups are the file's folder under
   `dir` (the path minus the file name, not only `category`), sorted by name, the top of the folder
   first; inside a group, files by name. A filter field narrows by name (substring, letter case aside,
   on the path under `dir`, as the combobox does). At most **200** rows shown, a status line counting
   the rest. A checkbox **Show every .gguf file** lifts the kind's name rule, for a file named against
   the convention.
5. **The Search dialog has two steps in one dialog**: results, then the chosen repo's quants, with
   **Back** between them; Choose closes it. One dialog, not two stacked, so Escape always means "leave
   with nothing changed" and the focus has one place to return to. Text that `parse_spec` accepts
   (`owner/name`, a huggingface.co address) skips the result list and opens step 2 at once, as `pai`'s
   `classify_input` does: the bff judges it (38 H.1 `spec`, nothing fetched), so the page holds no
   copy of the repo rule for the query.
6. **The sort is a select of three** (Most downloaded, Most liked, Recently updated), sent with the
   query. Changing it while results show searches again, **500 ms after the last change** (a closed
   `select` fires `change` on each arrow key: designer playbook), the answer of an older search dropped.
   Server-side sort, not a re-sort of 30 rows in the page: the top 30 by likes is a different set.
7. **30 results, no paging.** The bff asks Hugging Face for 31 and answers `more: true` when it got 31:
   the page then says to add words. Paging through HF's cursor would pass a remote token through the
   browser for little: a search that needs page 2 needs better words. Matches `pai`'s `SEARCH_LIMIT`
   (user, 2026-12-04: 30 results, no paging).
8. **The dialogs keep their state for the page's life**: reopening Search shows the last query, sort,
   results and step; reopening Browse keeps its filter. A session that ends closes the dialog and the
   field shows its sign-in line (22P's); after signing in, the reopened dialog still holds the query
   ([3.3.7 Redundant Entry](https://www.w3.org/TR/WCAG22/#redundant-entry)).
9. **A choice fills the field exactly as the manual path would**, with no second request: Browse sets
   the combobox's pick (text and value); Search sets the source to "A Hugging Face repo", the repo text
   to the quant's `value['hf-repo']`, hands the listing's rows to the quant radios and checks the chosen
   one, as Show quants and a click would. The save, its checks and its refusals are 22C's and 22E's,
   unchanged.
10. **The dialogs render through `createPortal` into `document.body`.** Both hosts sit inside a `form`,
    and the Search dialog needs its own `form role="search"` so Enter searches; a `form` inside a `form`
    is not allowed (HTML, https://html.spec.whatwg.org/multipage/forms.html#the-form-element: "no form
    element descendants"). React still bubbles a portal's events to the React parent
    (https://react.dev/reference/react-dom/createPortal), so the dialog's `submit` handler calls
    `preventDefault()` and `stopPropagation()`, or Enter would also submit the create form.
    `fe/DESIGN.md` 5.3 is amended.
11. **Differs from `pai`**: `pai model-profile download` searches, lists and downloads; the web writes
    the source and the instance downloads at its first load (brief 22). `pai`'s search has no sort and no
    Browse; the web's search sends no token (section 5, H.6).

## 2. Layout

- **Buttons on the field.** Browse sits after the combobox, Search Hugging Face after Show quants, in the
  same `.field-control` row, `--space-2` apart; the input `flex: 1 1 12rem`, each button `flex: none`, so
  at 320 px the buttons wrap under the input (amended by brief 39, DL1.6: Show quants and Search need
  358 px and wrap one under the other at 1280 and 320, each `--space-2` below the box above it). Both are
  secondary buttons with an icon (`folder-open`, `search`, Lucide, as `Icon.tsx` copies them) and their
  word. Visible words `Browse` and `Search Hugging Face`; the accessible name adds the field in a
  visually hidden span, `Browse files for {label}` and `Search Hugging Face for {label}` (three of each
  on the Assets card would read the same otherwise; [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name):
  the visible words start the name).
- **The wide dialog** (`.dialog.dialog-wide`, a new modifier, the one size change): `width: 40rem`,
  `max-width: calc(100vw - 2 * var(--space-4))` as today, `max-height: calc(100dvh - 2 * var(--space-4))`,
  a flex column: the `h2` and the controls on top, the list in the middle (`flex: 1 1 auto; min-height:
  0; overflow-y: auto`), the actions row last (`.dialog-actions`, never scrolled away). Below 30rem of
  viewport width its padding is `--space-4` instead of `--space-5` (288 px wide at 320, 256 px of
  content). `fe/src/HearthTokens.test.ts` H1a.12 is amended for the new min/max sizes.
- **Browse**: `h2`; one muted line `In {dir}` (the folder, mono); the filter (label `Filter`, a
  `type="search"` input) and the Show every file checkbox, in one wrapping row; the list; the status
  line; the alert place; actions **Choose** (primary) then **Cancel** (secondary), right-aligned. The
  list is one `fieldset` (legend `Files`, visually hidden) holding one inner `fieldset` per folder,
  its `legend` the folder path (mono; the top folder reads `Top of the models folder`), then the radios
  one per line (`fe/DESIGN.md` Radio group: a list to scan, `--space-2` apart), each label `name,
  size[, N parts]` with the name mono and `overflow-wrap: anywhere` (long names at 320 px). All radios
  share one `name`, so the arrow keys move through every listed file.
- **Search, step 1**: `h2` `Search Hugging Face`; a `form role="search"` (named by the `h2`): the query
  (label `Search`, `type="search"`, hint `hf-search-hint`), the sort (label `Sort by`, a `select`), and
  **Search** (primary), one wrapping row, the query `flex: 1 1 14rem`; the status line; the alert place;
  the results as a `ul` (no bullets), one `li` per repo: a full-width button (`.hf-result`, left-aligned
  text, a `chevron-right` icon at its end saying it leads on, at least 40 px high) whose name is the
  repo id (mono), and under its id, inside the button but outside its name, one muted line of facts
  referenced by `aria-describedby`: `{downloads} downloads, {likes} likes, updated {date}`, then
  `Gated` when gated, the marker (`MoE 30.5B`, `dense 8.2B`, as `pai`'s `kind_label`) when known, and
  the first five quant tags with `+N` for the rest. Numbers as `pai`'s `format_count` (`1.2M`,
  `644.6k`); the date `YYYY-MM-DD` from `updated`. Actions: **Cancel** only (a result button is the way
  on).
- **Search, step 2**: the same `h2`; **Back** (`arrow-left`, secondary, `Back to results`); the repo as
  an `h3` (mono, `tabindex="-1"`) with 33 E3's link `Open {repo} on Hugging Face` after it; the status
  line; the alert place (with 33 E3.2's two links for `hf-repo-unavailable`); the quant radios exactly as
  the field draws them (`quantLabel`); actions **Choose** (primary) then **Cancel**.

## 3. Behaviour, states and focus

**Browse.**
- Opens on the folder read the field already has (one read for both; a field still loading shows the
  same loading line in the dialog). The current pick is checked and scrolled into view; else nothing is
  checked and Choose is `aria-disabled` with the status `browse-pick-one`.
- Focus on open: the filter. Typing filters at once (`useDeferredValue` over a memoized list, 5.3).
- States, each a polite status line in the dialog (the field's 22P keys reused): loading
  `model-files-loading`; empty `model-files-empty` with **Read the folder again**; unreadable
  `model-files-unreadable` and failed `model-files-failed`, each with Read again; truncated
  `model-files-truncated` after the count; no match `browse-no-match`; over 200 `browse-more`; else
  `browse-count` / `browse-count-one`. With the kind's rule hiding every file (a folder of models and no
  projector): `browse-none-of-kind`, with the checkbox as the way out. Read again re-reads for both the
  dialog and the field.
- A 401 on Read again closes the dialog; the field shows `session-ended-retry` and Sign in (22P),
  focus on Sign in.
- Choose: sets the field's pick (decision 9), closes, focus to the Browse button, the field's status line
  says `file-picked` with the file's name. Cancel, Escape: nothing changes, focus to Browse.

**Search.**
- Focus on open: the query (step 1), or the step 2 heading when it reopens there.
- Search with an empty query: the field error `field-error-search-empty` under the query, focus stays
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)). Otherwise `GET /api/hf/search?q=&sort=`;
  Search `aria-disabled` while it runs, a second press ignored. An answer whose `spec` is set opens step
  2 on that repo (decision 5).
- Step 1 states (status line, polite): idle `hf-search-idle`; running `hf-search-running` naming the
  query; done `hf-search-count` / `hf-search-count-one`, and `hf-search-more` when `more`; nothing
  `hf-search-none`. Refusals in the alert (`role="alert"`), focus on the query:
  `api-hf-search-invalid` (400), `api-hf-rate-limited` (429 `hf-rate-limited`), `api-hf-busy` (429),
  `api-hf-unreachable` (504), `api-hf-bad-answer` (502), `api-hf-tool-missing` (503), a network failure
  or unknown key `request-failed`; 401 and 403 as Browse's.
- A result button: step 2, the results kept; focus to the repo `h3`; `GET /api/hf/files?repo=` with
  `hf-quants-loading`; its answer and refusals are 22P's (same texts, same 33 E3 gated links). The quant
  `value` the field holds (same repo), else the one the tag names, else `default`, is checked. For the
  draft kind, ambiguous quants are disabled with `hf-quant-draft-ambiguous` beside them (decision 2), and
  a `default` that is ambiguous checks nothing.
- Back: step 1 as it was (no new request), focus to the result button of that repo.
- Choose (`aria-disabled` until a quant is checked): fills the field (decision 9), closes, focus to
  Search Hugging Face, the field's status says `quant-picked` with the `hf-repo` value. Cancel, Escape:
  nothing changes, focus to the opener.

**The field after a choice** behaves as after the manual path: the source radio, the repo text and the
quant radios show the choice; editing the repo text drops it (22P); the page's Save bar marks the field
changed (22E).

## 4. Texts (`fe/src/strings/en_US.json`)

Reused: `model-files-*`, `model-file-parts`, `hf-quants-loading`, `hf-quant-legend`, `hf-quant-default`,
`hf-repo-open`, `hf-repo-account`, the `api-hf-*` of 22P and 33, `session-ended-retry`,
`session-sign-in`, `session-revoked`, `request-failed`. The create form's `create-cancel` is not reused:
the dialogs get their own `dialog-cancel`.

| Key | English |
|---|---|
| `file-browse` | `Browse` |
| `file-browse-for` | `files for {0}` (visually hidden, after `Browse`) |
| `hf-search-open` | `Search Hugging Face` |
| `hf-search-open-for` | `for {0}` (visually hidden, after `Search Hugging Face`) |
| `browse-title-model` | `Choose the model file` |
| `browse-title-mmproj` | `Choose the projector file` |
| `browse-title-draft` | `Choose the draft model file` |
| `browse-in` | `In {0}` |
| `browse-filter` | `Filter` |
| `browse-show-all` | `Show every .gguf file` |
| `browse-files` | `Files` |
| `browse-top` | `Top of the models folder` |
| `browse-pick-one` | `Pick a file, then Choose.` |
| `browse-count` | `{0} files.` |
| `browse-count-one` | `1 file.` |
| `browse-more` | `Showing {0} of {1} files: type part of the name to narrow the list.` |
| `browse-no-match` | `No file matches the filter.` |
| `browse-none-of-kind` | `No file in the models folder looks like one for this field. Show every .gguf file to pick another.` |
| `dialog-choose` | `Choose` |
| `dialog-cancel` | `Cancel` |
| `file-picked` | `{0} picked.` |
| `quant-picked` | `{0} picked.` |
| `hf-search-title` | `Search Hugging Face` |
| `hf-search-query` | `Search` |
| `hf-search-hint` | `Words of the model's name, such as qwen3 8b, or a repo as owner/name. Only repos with GGUF files are searched.` |
| `hf-search-sort` | `Sort by` |
| `hf-search-sort-downloads` | `Most downloaded` |
| `hf-search-sort-likes` | `Most liked` |
| `hf-search-sort-updated` | `Recently updated` |
| `hf-search-button` | `Search` |
| `hf-search-idle` | `Type words of a model's name, then Search.` |
| `hf-search-running` | `Searching Hugging Face for {0}…` |
| `hf-search-count` | `{0} repos found.` |
| `hf-search-count-one` | `1 repo found.` |
| `hf-search-more` | `Showing the first {0}: add words to narrow the search.` |
| `hf-search-none` | `No GGUF repo on Hugging Face matches {0}. Try fewer or other words.` |
| `hf-result-facts` | `{0} downloads, {1} likes, updated {2}` |
| `hf-result-gated` | `Gated` |
| `hf-result-facts-undated` | `{0} downloads, {1} likes` (`updated` is `null`; added in the 38S review) |
| `hf-result-dense` | `dense` (the marker with no `params`, as `pai`'s `modality-dense`) |
| `hf-result-dense-params` | `dense {0}` (as `pai`'s `kind-dense-params`) |
| `hf-result-moe` | `MoE` |
| `hf-result-moe-params` | `MoE {0}` (as `pai`'s `kind-moe-params`) |
| `hf-search-back` | `Back to results` |
| `field-error-search-empty` | `Type what to search for.` |
| `hf-quant-draft-ambiguous` | `Several files share this tag, and a draft model can name only a tag: pick another quant.` |
| `model-source-none` | `None` |
| `mmproj-from-repo` | `With a Hugging Face model, llama.cpp downloads the repo's projector by itself ({0}), so this can stay None.` |
| `mmproj-from-repo-unnamed` | `With a Hugging Face model, llama.cpp downloads the repo's projector by itself when it has one, so this can stay None.` |
| `api-hf-search-invalid` | `The search must be 1 to 200 characters, with no control characters.` |
| `api-hf-rate-limited` | `Too many searches have reached Hugging Face from this machine. Try again in a few minutes.` (both the node's window of 38 H.7 and HF's own 429; `pai`'s `hf-rate-limited` says "retry in a minute", but both windows are 300 s) |

`+N` after the quant tags is a number, written by the code, not a key (`AGENTS.md` "Key conventions").
Labels of 38F: the Assets card's existing `MMProj` and `model-profile-draft-model`
(`Draft model`) become the fields' labels.

Texts of 38F (added 2026-12-04, from the 38F tester's questions):

| Key | English |
|---|---|
| `model-profile-assets-read-only` (kept, text changed) | `The Project URL, Drafter and N-gram drafters cannot be changed here yet; they stay as the file has them.` (the rows that stay read-only, named by their labels; the key name says nothing of which rows, so it is not renamed) |
| `model-profile-draft-hf-repo` | `Draft model Hugging Face repo` (the draft's repo textbox label; the main model's stays `model-profile-hf-repo`, `Hugging Face repo`) |
| `api-model-profile-bad-draft-source` | `Model profile {0} names its draft model twice, as a file and as a Hugging Face repo. Pick one of the two, or None.` (`model-profile-bad-source` with `field` `model-draft`, 38 K.4; with any other `field` the refusal keeps `api-model-profile-bad-source`, whose "must name exactly one model" is the main model's rule and is wrong for an optional draft) |

Added in the 38F review (2026-12-04): the projector's file choice is not a model, so its radio reads its
own text; the draft's stays `model-source-file` (`A model file`: a draft is a model).

| Key | English |
|---|---|
| `model-source-mmproj-file` | `A projector file` (the projector picker's second radio, after `None`; matches the Browse title `Choose the projector file`) |

So the draft's Search button is named `Search Hugging Face for Draft model Hugging Face repo` and the
main model's `Search Hugging Face for Hugging Face repo`: tests name each in full, not by
`/^Search Hugging Face/`. 38F covers the Assets card only: the create form keeps the main model
picker alone (a new profile gets its projector and draft on its page, after the create).

## 5. The bff (38H, 38K): what the architect must check

**38H, `GET /api/hf/search?q=<text>&sort=downloads|likes|updated`**, behind a session like
`/api/hf/files`:

1. **38 H.1** 200 `{"query", "sort", "spec": string|null, "more": bool, "repos": [{"repo", "downloads",
   "likes", "updated": string|null, "gated": bool, "params": n|null, "kind": "moe"|"dense"|null,
   "quants": [tag...], "mmproj": bool}]}`, in Hugging Face's order, at most 30. `updated` is the RFC 3339
   time Hugging Face gave, `null` when it does not parse as one. A `q` that `parse_spec` accepts answers
   `"spec": "<owner>/<name>"`, `repos` empty, nothing fetched; every other answer has `"spec": null`.
2. **38 H.2** One request: `api/models?search=<q>&filter=gguf&sort=<downloads|likes|lastModified>&
   direction=-1&limit=31` with one `expand%5B%5D=<field>` per field (`downloads`, `likes`, `lastModified`,
   `gated`, `siblings`, `gguf`; no `private`, since no token is sent), as `pai`'s `search_url` sends them,
   from the fixed endpoint; `q` percent-encoded byte by byte; `more` is 31 rows got, the 31st dropped.
3. **38 H.3** `q` held to `pai`'s `parse_query` rule (trimmed, spaces folded, 1 to 200 characters, no
   control character) and `sort` to the three words; else 400 `hf-search-invalid`, nothing fetched.
4. **38 H.4** Every row's `id` held to `valid_repo_id`, a row that fails dropped (the remote's data).
5. **38 H.5** The listing's runner and config unchanged: `-q`, no `-L`, `proto =https`, 10 s connect,
   20 s total, 16 MiB; the whole read on `HF_TIMEOUT`.
6. **38 H.6** **No token** (preference: the node's token is scoped to gated repos and adds no result;
   an invalid token is ignored by this endpoint, `hf.rs` header), so no 401 path.
7. **38 H.7** A cache of the answered rows per `(q, sort)`, 10 min, 32 entries; at most 2 searches at
   once, apart from the 2 listings (a search must not block the quant read that follows it); and a
   node-wide window of **100 searches per 300 s** that reach Hugging Face (cache hits not counted),
   leaving the node's per-IP budget of 500 calls room for listings.
8. **38 H.8** The 101st search in the window is 429 `hf-rate-limited`, nothing fetched; a third
   concurrent search 429 `hf-busy`; HF's own 429 is 429 `hf-rate-limited`; no answer 504 `hf-unreachable`; not JSON, not an array,
   over the cap 502 `hf-bad-answer`; no curl 503 `hf-tool-missing`; no session 401, nothing fetched.
9. **38 H.9** The search code moves from `pai-app` to `pai_core::hf` (`search_url`, `hits_from_search`,
   `quants_of`, `model_kind`, `parse_query`): the bff links `pai-core` only (designer playbook).
10. **38 H.10** `crates/bff/README.md` and `fe/briefs/api-contract.md` name the route.

Checked by the architect (`ARCHITECTURE.md` "(10) Searching Hugging Face and the optional file
fields"): the trust boundary is the listing's, the search answer display only (a pick goes through
`/api/hf/files` and the save's check); `gguf` kept for `params` and `kind`; the separate pool and the
node-wide window as above.

**38K, the save takes the two optional file fields** (`crates/core/src/checks.rs`,
`fe/briefs/api-contract.md` "Accepted keys"):

1. **38 K.1** `mmproj` and `model-draft` move from `MODEL_PROFILE_KEYS_NOT_ON_WEB` to
   `WEB_MODEL_PROFILE_KEYS`; `hf-repo-draft` joins `WEB_MODEL_PROFILE_KEYS`, `MODEL_PROFILE_STAY_KEYS` and
   `MODEL_PROFILE_TEXT_KEYS`, and `pai-app`'s `ModelProfile` gains its field, read in `from_keys` and
   written by `render_section` beside `model-draft` (else a `pai` save drops it; the pin test
   `web_key_lists_are_exactly_what_render_section_writes` names it).
2. **38 K.2** A `mmproj` or `model-draft` the body changed must be a path of the models walk (asked once
   per save, however many of `model`, `mmproj`, `model-draft` changed), else 422
   `model-profile-model-not-listed` `[path]` with `field` the key. A value the body leaves alone is not
   checked.
3. **38 K.3** A `hf-repo-draft` must pass `parse_spec`: 422 `hf-repo-invalid` `field` `hf-repo-draft`;
   and its tag must name exactly one candidate of the cached listing (no `hf-file` exists for it): else
   422 `model-profile-file-not-listed` `[repo, tag]` `field` `hf-repo-draft`.
4. **38 K.4** The draft has at most one source: `model-draft` and `hf-repo-draft` both set is 422
   `model-profile-bad-source` `field` `model-draft`, judged only when the body touches a draft key (a
   hand-written pair does not block other saves). So the page, switching the draft's source, sends the
   other key empty; an empty value removes the key (None).
5. **38 K.5** The text keys' `;`/`#` rule covers the new key.
6. **38 K.6** No manager check reads `model-draft` (its model-file check and memory estimate read
   `model` only: verified by the architect, 2026-12-04), so the manager needs no draft skip. The web's
   draft gates (the `rule: 'file', key: 'model-draft'` rows, the entry's `FROM_MODEL`) count
   `hf-repo-draft` as a draft named (38 F.8).
7. **38 K.7** `--models-preset` accepts `hf-repo-draft` (section 0, `preset.cpp`); not yet run with a
   real draft repo.

## 6. Acceptance criteria (web)

### 38B: Browse, main model field (create form and Assets card)

1. **38 B.1** Each host's file choice shows a button named `Browse files for Model file` after the
   combobox; it opens a modal dialog named `Choose the model file` (`showModal`, rendered in
   `document.body`).
2. **38 B.2** The dialog lists the folder's offered files (model kind: the `NOT_A_MODEL` rule) grouped in
   one inner fieldset per folder, legends sorted with `Top of the models folder` first, files by name;
   each radio named `name, size[, N parts]`; a split model once.
3. **38 B.3** Focus lands on Filter; typing narrows by the path under `dir`, letter case aside; the
   status line counts (`browse-count`, `-one`, `browse-no-match`, `browse-more` past 200).
4. **38 B.4** Show every .gguf file lists the files the kind's rule hid; unchecked hides them again.
5. **38 B.5** The field's current pick is checked on open; with none, Choose is `aria-disabled` and
   pressing it does nothing.
6. **38 B.6** Choose sets the combobox's text and value to the file, closes the dialog, focuses Browse,
   and the field's status reads `file-picked`; the create sends that `model` (22C), the page marks it
   changed (22E).
7. **38 B.7** Cancel and Escape close it with the field unchanged and the focus on Browse.
8. **38 B.8** The folder is read once for the field and the dialog: opening Browse sends no request.
9. **38 B.9** Loading, empty, unreadable, failed and truncated show 22P's texts in the dialog; Read the
   folder again re-reads once and updates field and dialog.
10. **38 B.10** A 401 on Read again closes the dialog and the field shows `session-ended-retry` with Sign
    in focused.
11. **38 B.11** Pressing Enter in Filter submits neither the dialog nor the host form (no create sent, no
    save).
12. **38 B.12** (review, 3 engines, 1280 and 320 px, light and dark, axe) The dialog fits 320 px with no
    sideways scroll, its actions in view while the list scrolls; a 64-character file name wraps.

### 38S: Search, main model field

1. **38 S.1** The Hugging Face choice shows `Search Hugging Face for Hugging Face repo` after Show
   quants; it opens the modal `Search Hugging Face`, focus on Search (the query).
2. **38 S.2** An empty query shows `field-error-search-empty` under it (`aria-invalid`), nothing sent.
3. **38 S.3** A query and the sort send one `GET /api/hf/search?q=<encoded>&sort=downloads` (the default)
   while the status reads `hf-search-running`; Search is `aria-disabled` and a second press sends nothing.
4. **38 S.4** Results: one button per repo named by the repo id, its facts line its description; the
   status counts; `more` adds `hf-search-more`; `[]` reads `hf-search-none`.
5. **38 S.5** Changing the sort with results shown sends one search 500 ms after the last change; an
   older answer arriving later is dropped (fake timers).
6. **38 S.6** Each refusal of section 3 shows its text in the alert, focus on the query; 401 closes the
   dialog with the field's sign-in line.
7. **38 S.7** A result opens step 2: focus on the repo heading, one `GET /api/hf/files?repo=`, the quants
   as radios with the checked rule of section 3; its refusals are 22P's, `hf-repo-unavailable` with 33
   E3.2's links.
8. **38 S.8** A search answer with `spec` set (`owner/name`, a huggingface.co address typed) opens step 2
   on that repo and its one `/api/hf/files` read, showing no result list.
9. **38 S.9** Back shows the results unchanged with no request, focus on that repo's button.
10. **38 S.10** Choose fills the field (source `A Hugging Face repo`, repo text the `value['hf-repo']`,
    the quant radios with the chosen one checked), closes, focus on the opener, status `quant-picked`;
    no further `/api/hf/files` request. Cancel and Escape change nothing.
11. **38 S.11** Reopening shows the last query, sort and results (and step); after a sign-in too.
12. **38 S.12** (review, as 38 B.12) Result rows at least 40 px, the facts wrap under the id at 320 px,
    the chevron stays at the row's end, centred on the id's line within 1 px. Amended in the 38S review
    (measured by injection in Chromium, Firefox and WebKit): the rows are no pills (computed
    `border-radius` `var(--radius-card)`), `--space-2` apart, the button `align-items: flex-start`
    with the icon's `margin-top: calc((var(--lh) * 1em - 1.25em) / 2)`, and the text span
    `min-width: 0; overflow-wrap: anywhere` (an id with no break point, such as one joined by `_`,
    scrolled the list 226 to 580 px sideways without it; `10 R1.1` amended for that rule). The
    selectors may stay `.dialog-wide ul ...` (no `.hf-result` class needed, `10 R1.8` unchanged).
13. **38 S.13** (review) At 320 x 800 with 200 % text (Browse too: the rules are shared), the dialog
    has no sideways scroll, the list box is at least `min(12rem, 40dvh)` high and every result takes
    a click; the dialog then scrolls as a whole. `input[type='search']` and the sort `select` get
    `min-width: 0`.

### 38F: the projector and the draft model fields (Assets card)

1. **38 F.1** The Assets card's `MMProj` and `Draft model` rows become pickers (kinds `mmproj`, `draft`)
   in the GUI's order (model source, projector, draft model), each a radio group with `None` first. The
   projector's radios read `None`, `A projector file` (`model-source-mmproj-file`, amended in the 38F
   review); the draft's `None`, `A model file`, `A Hugging Face repo`.
2. **38 F.2** The projector picker has a file choice with Browse (`Choose the projector file`) and its
   combobox and Browse offer only names holding `mmproj` (Show every .gguf file lifts it, in Browse).
3. **38 F.3** The projector picker has no Hugging Face choice; while the model source is a repo it shows
   `mmproj-from-repo` naming the listing's `sidecars.mmproj`, else `mmproj-from-repo-unnamed`.
4. **38 F.4** The draft picker has a file choice (Browse `Choose the draft model file`, the model kind's
   file rule) and a Hugging Face choice with Show quants and Search.
5. **38 F.5** A draft quant whose `value` has `hf-file` is disabled with `hf-quant-draft-ambiguous`, in
   the field and in step 2. Added in the 38F re-review: its quant text and reason are muted, both inside one
   wrapper span after the radio (the label is a flex row: two loose spans squeeze the first to one
   character per line, measured in the field in 3 engines); the quant text starts at the other quants'
   text x and the reason sits on the next line at that x, within 1 px, at 1280 and 320 px.
6. **38 F.6** Saving sends only what changed: `mmproj`; `model-draft`; `hf-repo-draft` = the quant's
   `value['hf-repo']`; switching the draft's source also sends the other draft key empty, and None sends
   the keys the profile held empty (38 K.4).
7. **38 F.7** A saved value the lists cannot show is kept (22's decision 3, `model-file-kept`,
   `hf-repo-kept`) and saved unchanged.
8. **38 F.8** The Vision card's gate follows the projector field's value as edited. Amended in the 38F
   review: the draft rows and their note are no longer on the model profile page (IP5.5 moved them to
   the instance profile entry, brief 22), so the model page has no draft gate to test; on the entry page
   the draft group counts `model-draft` or `hf-repo-draft` read from the model (`FROM_MODEL`, 38 K.6),
   pinned there (`InstanceProfiles3.test.tsx` `26.10 (38 F.8, ...)`).
9. **38 F.9** Refusals with `field` `mmproj`, `model-draft` or `hf-repo-draft` sit under that picker (`model-profile-bad-source` with `field` `model-draft` reads `api-model-profile-bad-draft-source`),
   the Assets card opens, focus on the picker's first control (22E's rule).
10. **38 F.10** Three Browse buttons on the page have three names (`... for Model file`, `... for
    MMProj`, `... for Draft model`).
11. **38 F.11** (review) The Assets card at 320 px: three pickers, no sideways scroll, `--space-5`
    between pickers, `--space-3` between a list and the buttons after it (principle 9). Made exact in
    the 38F review (measured 48 px between pickers in Chromium, Firefox and WebKit at 1280 and 320 px:
    the kept line's 12 px margin, the folder status line's and the picker status line's 12 px margins
    while empty, and the two fields' 12 px paddings): from the last visible line of one picker (its kept
    line, its last button or its quant list) to the next picker's legend text, and from the draft
    picker's last line to the `Project URL` term, is 24 px (`--space-5`), within 1 px, at 1280 and 320
    px in the three engines. Measured by injection with the same result: in the Assets card a status
    line (`p.save-status`) with no text has no block margin, and a muted note that is the field's
    after-block's line (`div.field > div > p.muted`) has no bottom margin. An empty status line stays
    rendered (no `display: none`, no `hidden`), so its live region keeps announcing. A field error under a
    kept line stays at least 8 px (`--space-2`) below it.

## 7. Accessibility (WCAG 2.2 AA)

- Modal: `showModal()` makes the rest of the page inert (HTML, "modal dialogs",
  https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element), so Tab stays in
  the dialog without a script trap; Escape and a visible Cancel leave it
  ([2.1.2](https://www.w3.org/TR/WCAG22/#no-keyboard-trap)); the focus returns to the opener, set by the
  code (jsdom has no `showModal`) ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
  [APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)).
- Names: dialogs by their `h2`; buttons by visible words plus a hidden field name
  ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name), [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value));
  groups by legends ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- Counts, loading, results and picks in polite status lines; refusals in `role="alert"`
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); errors in text beside the field, with what
  to do ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- Changing the filter, the checkbox or a radio changes no field outside the dialog; only Choose does
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). The sort's re-search changes the results only, never
  the context.
- 320 px with no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); targets at least 24 px
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); a focused radio or result never hidden
  under the dialog's actions row ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)):
  `scroll-padding-block-end` on the list.
- Facts not by colour alone: `Gated` is a word ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).

## 8. Out of scope

Downloading a model from the web (the instance downloads at its first load); paging HF results; the
`mmproj-url` key and a projector from another repo (user, 2026-12-04); `--no-mmproj` (switching off the
repo's automatic projector); the drafter files of `spec-type` (MTP, DFlash: the `mtps`, `dflashs`
folders) and `model-vocoder`; a folder tree; uploading a file; the instance profile entry page (it reads
the two files from the model, it does not edit them).

## 9. Tests that move

`ModelSource22E.test.tsx`, `ModelProfilesNew4.test.tsx`, `ModelProfilesNew5.test.tsx` and the 22P tests
that count a field's buttons or the Assets card's rows (`assetRows` loses two rows in 38F); the UX check
(`fe/ux/check.js`, `fe/ux/stub.py`): add `GET /api/hf/search` to the stub and the states Browse open,
Search results, Search step 2, at 1280 and 320 px.
