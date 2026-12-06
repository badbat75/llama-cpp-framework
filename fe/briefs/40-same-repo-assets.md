# Brief 40: the projector and the draft model from the main model's own repo (slice 19c-F)

Criteria are numbered **40 F.n**; test names cite them so (`40 F.3`). Revised 2026-12-04 to the built
design, `ARCHITECTURE.md` "(11) The projector and the draft from the main model's repo" option B
(19c-K1 to K4, built); the first version's P1/D1 options and its 19c K.n criteria are gone. `PLAN.md`
step 19, 19c. Builds on DL1 (brief 39, built) and 19d-F1 (brief 41, built).

User's words (2026-12-04): "se volessi scaricare gli mmproj ed il draft model sempre da hugging face, mi
fa scegliere dei modelli base da altri repo, se invece volessi usare quelli nello stesso repo del
modello principale, non li vedo da qui." User's choices (questionnaire, same day): projector None means
really none (`no-mmproj = true`); a free pick among every projector of the repo; drafts both the
drafter sidecars and the separate model files of the repo; the instance profile entry's vision rows
count a repo projector.

**Proposed split** (preference: two slices of the tester's size): **19c-Fa** = 40 F.1 to F.8 (the
read, the projector, the Vision gate, the entry page, the projector's refusal texts); **19c-Fb** = 40
F.9 to F.16 (the draft, its texts, the clash lines on the three pickers). Fb needs Fa's read.

## 0. What exists (read on main at befa8cb3)

**The listing**, `GET /api/hf/files?repo=<id>[:<tag>]` (`crates/bff/src/hf.rs` 825 to 912, (11)(c);
`crates/bff/README.md` 1253 and `fe/briefs/api-contract.md` 798 still show the pre-K2 shape: the docs
agent updates them). 200 answers:
- `projectors: [{file, size, sha256, url}]`: every unsplit `.gguf` of the repo whose file name holds
  `mmproj`, sorted by path; `url` is the `https://huggingface.co/<repo>/resolve/main/<file>` the save
  takes back as it came.
- `drafters: [{file, kind, specType, shards, size, sha256}]`: every drafter's first shard, `kind`
  `mtp|dflash|dspark|eagle3`, `specType` `draft-<kind>`, sorted by `file`.
- `files` rows as before, each `sidecars: {mmproj, drafter}`: `mmproj` the projector llama.cpp pairs
  with that row by itself, or `null`; `drafter` `{kind, file}` the drafter it pairs at that row's tag,
  or `null`. `default` marks the row `llama-server -hf <repo>[:<tag>]` loads, so a read with the
  profile's whole `hf-repo` value (tag included) marks the row the profile loads.
- Errors as before: 401 `session-required`, 400 `hf-repo-invalid`, 404 `hf-repo-unavailable`, 429
  `hf-busy`, 502 `hf-repo-moved` / `hf-bad-answer`, 503 `hf-tool-missing`, 504 `hf-unreachable`
  (`HF_REFUSALS`, `fe/src/ModelSource.tsx` 194).

**The save**, `PUT /api/profiles/model/{id}` (`crates/bff/src/model_profiles.rs` 1355 to 1545, (11)(d)).
Web keys now include `mmproj-url`, `no-mmproj` and `spec-type` (`crates/core/src/checks.rs` 352).
- Projector: a body that sets `mmproj-url` must not set `mmproj` (422 `model-profile-bad-source` field
  `mmproj`); the bff writes `mmproj` itself, the node's derived path. The URL must be a `projectors`
  `url` of the section's `hf-repo` repo, else 422 **`model-profile-projector-not-in-repo`** `[repo,
  file]` field `mmproj`; an unparsable URL is 422 `model-profile-bad-projector-url` `[value]` field
  `mmproj`. Clearing `mmproj-url` clears the bound `mmproj`. `no-mmproj = true` beside a `mmproj` or
  `mmproj-url` is 422 `model-profile-bad-source` field `mmproj`. The manager also answers
  `model-profile-projector-off` `[value]` and `model-profile-bad-projector-url` (`checks.rs` 1378).
- Draft: `model-draft` beside `hf-repo-draft` names a file of that repo. With a file: not a file of the
  listing, 422 **`model-profile-draft-not-in-repo`** `[repo, file]`; the main model's own file, 422
  **`model-profile-draft-is-model`** `[file]`; the `draft-*` entries of `spec-type` not exactly the
  file's `specType` (`draft-simple` for a model row; n-gram entries kept), 422
  **`model-profile-draft-spec-type`** `[spec-type, expected]`; all three field `model-draft`. A
  same-repo `hf-repo-draft` with no file, 422 **`model-profile-draft-needs-file`** `[repo]` field
  `hf-repo-draft`. Another repo with no file keeps 38's `repo_is_listed` rule.

**The page** (`fe/src/ModelProfilePage.tsx` 1235 to 1300, 2271 to 2310; `fe/src/OptionalPicker.tsx`):
the projector offers None and A projector file, the note `mmproj-from-repo` ("... so this can stay
None") between its radios and its fields, at the box's left edge (the label column), while the main
model is a repo; the draft offers None, A model file and A Hugging Face repo (another repo, tag only).
So **None is not none** under a repo main model (llama.cpp fetches the paired projector), and the
same repo's files are offered nowhere: the defect. The clash line (19d-F1) shows under the model file
only (`pickElsewhere`, 1622); a clash on `hf-repo`, `mmproj` or a draft key has no line and no label in
the bar's alert (`clashLabels` rows, 1548).

**The entry page** (`fe/src/InstanceProfileModelEntry.tsx` 206): `FROM_MODEL` reads `mmproj`,
`model-draft`, `hf-repo-draft`; its vision rows open only with `mmproj` set.

**`pai`** (`crates/app/src/hf.rs`, `derive_model_profile`): `pai model-profile download` fetches the
paired projector and a drafter (`--draft mtp|dflash|dspark`) next to the model and writes local
`mmproj` and `model-draft` paths with `spec-type`; it keeps `mmproj-url` and `no-mmproj` on its own
saves (K1). **Different on purpose**: the web downloads nothing; it names the repo's file and the
instance fetches it at its first load (brief 22). Same files, same `spec-type` names. The web also
offers Eagle3 drafters and separate models, which `pai --draft` does not.

## 1. The design

**Why a list and not one line naming llama.cpp's pick** (the first version): the user asked for a free
pick, and a list shows every file before a search, in the form the main model's quants already use. Each
list marks the file llama.cpp would pick by itself with the words the quants use, `llama.cpp's
default`, so the safe choice is visible without explaining the engine's rules.

1. **A choice "From the model's repo"** right after None in both optional pickers, rendered only while
   the main model's source, as edited, is a Hugging Face repo. Projector: `None`, `From the model's
   repo`, `A projector file`. Draft: `None`, `From the model's repo`, `A model file`, `A Hugging Face
   repo` (the last unchanged: another repo, tag only). Three or more choices stack (DL1.4), so the
   projector stacks too.
2. **Under it, one `.field` fieldset, "Repo file"**: its legend in the label column (visible `Repo
   file`, a visually hidden `MMProj ` or `Draft model ` before it, as DL1.1 names the file fields),
   its radios one per line in the control column, as the quants list (`.hf-quants`). Projector rows:
   one per `projectors` entry, `<file>, <size>`. Draft rows: the `drafters` first, in the answer's
   order, `<KIND> drafter: <file>, <size>[, n parts]`; then the `files` rows by size, smallest first
   (draft models are small: preference), `Model: <file>, <size>[, n parts]`. The main model's own row
   is shown disabled, with `, the main model, not a draft` muted after its text (the 38 F.5 pattern).
   The file llama.cpp pairs by itself with the main model's row carries `, llama.cpp's default`
   (projector: that row's `sidecars.mmproj`; draft: its `sidecars.drafter.file`).
3. **The main model's row**: the checked quant when the main picker lists quants; else the `default`
   row of the page's read, made with the main model's `hf-repo` value as saved (tag included).
4. **One read for both pickers.** While the Assets card is open, the main model is a repo and either
   picker has From the model's repo checked, the page sends one `GET /api/hf/files?repo=<the main
   model's hf-repo value, URL-encoded>`. It sends none when the main picker's Show quants already
   answered for the same repo id (that answer carries `projectors` and `drafters`), and a later Show
   quants answer of the main picker replaces the page's. This read never shows the main picker's
   quants (22 E.2's kept line stays). Read again reads once for both.
5. **Which radio is checked follows the keys** (on load, after a save, after Discard; and on a switch
   of the main model's source while that picker is unchanged, with no changed mark):
   - Projector: `mmproj-url` set: From the model's repo, the row whose `url` equals it checked; else
     `mmproj` set: A projector file; else `no-mmproj = true`: None; else a repo main model: From the
     model's repo, the `llama.cpp's default` row checked (the file the engine loads today, unchanged
     until the user picks); else None.
   - Draft: `model-draft` and `hf-repo-draft` both set and the latter's repo id (before `:`) equal to
     the main model's repo id: From the model's repo, the `model-draft` row checked; `hf-repo-draft`
     alone with that same repo id: From the model's repo, nothing checked, the line `draft-repo-unfiled`;
     another `hf-repo-draft` (with or without a file, or under a file main model): A Hugging Face repo,
     its text the `hf-repo-draft` value, with `draft-repo-file-kept` when a `model-draft` is beside
     it; `model-draft` alone: A model file; else None.
6. **What a save sends** (only while the picker is changed; the radio or the checked row differs from
   what step 5 derived):
   - Projector From the model's repo: `mmproj-url` = the row's `url`; `no-mmproj` null if held.
     Never `mmproj` (the bff writes it). None, with a repo main model: `no-mmproj = true`; `mmproj-url`
     null if held, else `mmproj` null if held. None with a file main model: as 38 (`mmproj` null if
     held), plus `mmproj-url` null if held. A projector file: `mmproj` = the path; `mmproj-url` null if
     held; `no-mmproj` null if held.
   - Draft From the model's repo: `hf-repo-draft` = the main model's repo id, bare (no tag);
     `model-draft` = the row's `file`; `spec-type` = the held value with its `draft-*` entries replaced
     by the row's `specType` (`draft-simple` for a model row), the draft entry first, the n-gram
     entries after it in their order, sent only if it differs. Leaving a held same-repo file (to None,
     A model file or A Hugging Face repo) also sends `spec-type` without its `draft-*` entries (null when
     nothing is left), beside 38 F.6's keys. While From the model's repo is checked, a change of the
     main model's repo id marks the draft picker changed and the save sends the new `hf-repo-draft`.
7. **Choosing From the model's repo** checks, on the draft, the main row's `sidecars.drafter.file`
   when it has one (else nothing), and on the projector the `llama.cpp's default` row (else nothing).
   Moving the focus is not part of it (3.2.2).
8. **The Vision card's gate** (38 F.8) is open while the projector is A projector file with a file,
   or From the model's repo with a row checked, or From the model's repo before the read answered. The
   draft gates and the Speculative card's group rule read the draft as edited, `spec-type` included.
   The Assets card's Drafter row shows the `spec-type` as edited.
9. **The entry page** (`(11)(f)`): `FROM_MODEL` adds `hf-repo` and `no-mmproj`; the vision rows open
   while `mmproj` is set, or `hf-repo` is set and `no-mmproj` is not `true` (no listing read there: a
   repo with no projector opens rows that do nothing, accepted in (11)(f)).
10. **The clash line on every picker** (DESIGN.md 5.2 "Clash line"; 19d-F1 built it on the model file
    only). Each picker is one field over several keys: the main model's Hugging Face choice
    (`hf-repo`, `hf-file`), the projector (`mmproj-url`, `mmproj`, `no-mmproj`), the draft
    (`model-draft`, `hf-repo-draft`, `spec-type`). When any of them clashes, one line sits at the end of
    the checked choice's controls (after its kept line or list, before its error): `field-changed-elsewhere`
    with `{0}` the fresh values of the picker's keys the file holds, each `key = value`, joined by
    `, `, in the order just listed, or `field-changed-elsewhere-unset` when it holds none; then **Use
    this value**, named `Use this value for <legend>` (`Hugging Face repo` for the main model's repo
    field, `MMProj`, `Draft model`). The button puts the picker back to the fresh values (step 5 on the
    fresh keys), removes the line, and focuses the picker's checked radio (the main model: its repo
    field). The bar's alert names them in page order: `Model file` or `Hugging Face repo`, `MMProj`,
    `Draft model`, then the cards' fields.
11. **DL1's two notes** (designer, DL1 review): a line inside a picker sits in the control column,
    never across the label column; a line right after a radio group starts 16 px (`--space-4`) below
    its last label, so it does not read as one more choice (the labels are 8 px apart).

## 2. States

| State | Projector (From the model's repo checked) | Draft (From the model's repo checked) |
|---|---|---|
| reading | the picker's status line (polite): `hf-quants-loading` with the repo id; no rows | the same, in its own box |
| rows | the list, the default marked | the list, drafters then models, the main row disabled |
| no projector in the repo (`projectors` empty) | no list; the line `mmproj-repo-empty` | |
| projectors but none paired, nothing held | the list, nothing checked, the line `mmproj-repo-unpaired` | |
| `mmproj-url` matches no row | the list, nothing checked, the line `mmproj-url-kept` | |
| same-repo `hf-repo-draft` with no file | | the list, nothing checked, the line `draft-repo-unfiled` |
| read failed (each key above) | the picker's alert: `repo-files-failed` with the `api-<key>` text, then **Read again** in the list's control column | the same in its own box; either button reads once for both |
| 401 / 403 on the read | the picker's alert `session-ended-retry` with Sign in / `session-revoked` (22 P.10) | same |
| Save with nothing checked | `field-error-pick-file` under the list, nothing sent (22 E.5) | same |
| 422 field `mmproj` | its text under the list (From the model's repo) or the file field, focus on the checked radio or the field (38 F.9) | |
| 422 field `model-draft` or `hf-repo-draft` | | its text under the list while From the model's repo is checked, focus on its checked radio, else its first enabled radio; otherwise 38 F.9 |

## 3. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-source-from-repo` (new) | `From the model's repo` |
| `model-profile-repo-file` (new) | `Repo file` |
| `draft-repo-drafter-row` (new) | `{0} drafter: {1}` ({0} `MTP`, `DFlash`, `DSpark` or `Eagle3`, acronyms from `kind`; {1} the file) |
| `draft-repo-model-row` (new) | `Model: {0}` |
| `draft-repo-main` (new) | `the main model, not a draft` |
| `mmproj-repo-empty` (new) | `{0} has no projector file, so none is loaded.` |
| `mmproj-repo-unpaired` (new) | `llama.cpp pairs none of these with this model by itself, so none is loaded until you pick one.` |
| `mmproj-url-kept` (new) | `Kept as saved: {0} is not among this repo's projectors. Pick one to change it.` ({0} the URL) |
| `draft-repo-unfiled` (new) | `Saved with no file, so llama.cpp could load the whole model again as the draft. Pick a file.` |
| `draft-repo-file-kept` (new) | `Kept as saved: {1} of {0}. Show quants to pick a quant instead.` |
| `mmproj-url-dropped` (new, review of Fa) | `{0} comes from the model's repo, so Save drops it with a model file. Pick a projector file to keep a projector.` ({0} the file of the held `mmproj-url`, its last path segment) |
| `repo-files-failed` (new) | `The files of {0} could not be read: {1}` |
| `mmproj-from-repo`, `mmproj-from-repo-unnamed` | removed |
| `model-profile-assets-read-only` (changed) | `The Project URL and N-gram drafters cannot be changed here yet; they stay as the file has them. The Drafter follows the draft model picked above.` |
| `api-model-profile-projector-not-in-repo` (new) | `{1} is not a projector of {0}, the repo the model comes from. Pick a projector from the list, a projector file, or None.` |
| `api-model-profile-draft-not-in-repo` (new) | `{1} is not a file of {0}. Pick the draft model again from the list.` |
| `api-model-profile-draft-is-model` (new) | `{0} is the main model itself, so it cannot be its own draft. Pick a drafter or a smaller model.` |
| `api-model-profile-draft-spec-type` (new) | `The draft model picked runs as {1}, and spec-type does not name exactly that drafter. Pick the draft model again so this page writes it.` ({0}, the held value, can be empty: not shown) |
| `api-model-profile-draft-needs-file` (new) | `A draft model from {0}, the model's own repo, must name a file, or llama.cpp could load the whole model again as the draft. Pick a file from the list.` |
| `api-model-profile-bad-projector-url` (new) | `{0} is not a projector this page can save. Pick the projector again from the list.` |
| `api-model-profile-projector-off` (new) | `None takes no projector, but this model profile still names {0}. Pick None again, or a projector.` |

Reused: `model-source-none`, `model-source-mmproj-file`, `model-source-file`, `model-source-hf`,
`hf-quant-default` (`llama.cpp's default`), `model-file-parts`, `hf-quants-loading`, `read-again`,
`field-error-pick-file`, `session-ended-retry`, `session-revoked`, `session-sign-in`,
`field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere`,
`field-use-elsewhere-for`, `model-profile-hf-repo`, `model-profile-draft-model`, `save-rebased-clash`.
Sizes through `fileSize`; `MMProj` stays the code's acronym.

## 4. Acceptance criteria

**19c-Fa: the read, the projector, the gates**

1. **40 F.1 The choices.** With a repo main model the projector's radios read `None`, `From the
   model's repo`, `A projector file` and the draft's `None`, `From the model's repo`, `A model file`,
   `A Hugging Face repo`, in that order; with a file main model neither has `From the model's repo`.
2. **40 F.2 One read.** Opening the Assets card with a repo main model and either picker on From the
   model's repo sends one `GET /api/hf/files?repo=<hf-repo value>` (the tag kept); none with a file
   main model, none when both pickers are elsewhere, none when the main picker's Show quants already
   answered for that repo id. The main picker still shows its kept line, not quants. Read again sends
   one more.
3. **40 F.3 The projector list.** The Repo file fieldset (name `MMProj Repo file`) lists every
   `projectors` entry as `<file>, <size>`, the main row's `sidecars.mmproj` with `, llama.cpp's
   default`; the main row is section 1.3's (a checked main quant wins over the read's `default`).
4. **40 F.4 The projector's checked radio** follows section 1.5 for each of: no key (repo main: From
   the model's repo, the default row checked, page clean), `mmproj-url` of a listed row, of no listed
   row (`mmproj-url-kept`), `mmproj`, `no-mmproj = true`, and no key under a file main model (None).
   Switching the main model between a file and a repo re-derives it with no changed mark.
5. **40 F.5 The projector's save** sends exactly section 1.6's keys for each move: to From the
   model's repo (a row; from `mmproj` held; from `no-mmproj` held), to None (repo main; from a held
   URL), to A projector file (from a held URL). Nothing sent while unchanged; picking another row
   then the first one back is unchanged.
6. **40 F.6 The projector's states**: reading (polite status), `mmproj-repo-empty`,
   `mmproj-repo-unpaired`, a failed read per key with Read again, 401 with Sign in, Save with nothing
   checked (`field-error-pick-file`, nothing sent), and the 422s `model-profile-projector-not-in-repo`,
   `model-profile-bad-projector-url`, `model-profile-projector-off` and `model-profile-bad-source`
   field `mmproj` under the list, focus on its checked radio, the bar `save-refused`.
7. **40 F.7 The gates.** The Vision card follows section 1.8 (open on a checked row and before the
   read answers, closed on None and on `mmproj-repo-empty`). On the entry page the vision rows open
   for a model profile with `hf-repo` and no `mmproj`, and stay closed with `no-mmproj = true`.
7a. **40 F.7a The gate before any read** (designer's decision (b), review of Fa). With the Assets card
   closed, a repo main model and no projector key, the page sends no `GET /api/hf/files` and the
   Vision rows are enabled (no `model-profile-vision-off`); opening the card with `projectors: []`
   sends one read, then shows `mmproj-repo-empty` and the Vision note, its rows disabled. Accepted on
   purpose: the read is a Hugging Face round trip the page makes only on demand, and a gate wrongly
   open leaves inert rows enabled while one wrongly closed would hide rows the profile uses ((11)(f)
   accepts the same on the entry page).
4a. **40 F.4a A held URL under a file main model** (designer's decision (a), review of Fa). A profile
   with `hf-repo` and an `mmproj-url` of a listed row, the main model switched to A model file in the
   same edit: the projector shows None checked of `None`, `A projector file`; no Repo file list is
   rendered; the picker is marked changed (`Changed, not saved.`), and `mmproj-url-dropped` with the
   URL's file sits in the radios' control column 16 px under the last radio, in the radio fieldset's
   `aria-describedby`. Save sends `mmproj-url: null` and neither `mmproj` nor `no-mmproj` (the bff
   clears the bound `mmproj`; it refuses a URL beside a file main model, `model_profiles.rs` 1377 to
   1489). Switching the main model back to the repo, or Discard, shows From the model's repo with the
   saved row checked, unchanged, the line gone. The one move where re-deriving changes what is saved,
   so it shows as a change, not silently (3.2.2).
8. **40 F.8 Layout** (UX check). The projector's three choices stack per DL1.4 (one x, 8 px gaps);
   the Repo file legend's centre y equals its first radio label's within 1 px at 1280 (DL1.5); every
   line of section 2 starts at the radios' left x within 1 px at 1280 (section 1.11), and a line after
   the list starts 16 px below its last label box within 1 px; no `mmproj-from-repo` line remains; no
   sideways scroll at 320 px; axe clean, light and dark.

**19c-Fb: the draft and the clash lines**

9. **40 F.9 The draft list.** The Repo file fieldset (name `Draft model Repo file`) lists the
   `drafters` (`<KIND> drafter: <file>, <size>[, n parts]`) then the `files` rows smallest first
   (`Model: <file>, ...`); the main row disabled with `the main model, not a draft`; the main row's
   `sidecars.drafter.file` with `, llama.cpp's default`. Choosing From the model's repo checks that
   file, or nothing when it is `null`.
10. **40 F.10 The draft's checked radio** follows section 1.5 for: a same-repo `hf-repo-draft` with a
    `model-draft` (a drafter; a model row; another tag in the held value), a same-repo `hf-repo-draft`
    alone (`draft-repo-unfiled`), another repo with a file (`draft-repo-file-kept`), another repo
    alone, `model-draft` alone, nothing. Under a file main model a held same-repo pair shows A Hugging
    Face repo with `draft-repo-file-kept`.
11. **40 F.11 The draft's save** sends section 1.6's keys: a drafter (`spec-type` `draft-mtp` from
    empty; `draft-dflash` replacing `draft-mtp` and keeping `ngram-mod` after it), a model row
    (`draft-simple`), leaving a held same-repo file for None (`spec-type` without its `draft-*`
    entry; null when none is left), a main quant of another repo id while From the model's repo is
    checked (draft marked changed, new `hf-repo-draft`). Save with nothing checked marks
    `field-error-pick-file` and sends nothing.
12. **40 F.12 The draft's refusals**: 422 `model-profile-draft-not-in-repo`, `-draft-is-model`,
    `-draft-spec-type` (field `model-draft`) and `-draft-needs-file` (field `hf-repo-draft`) each read
    their text under the list while From the model's repo is checked, focus on its checked or first
    enabled radio; the bar reads `save-refused`. The Drafter row and the Speculative card's group rule
    follow the edited `spec-type`.
13. **40 F.13 The clash line, three pickers.** After a 409 and the read again, a clash on `hf-repo`
    (main picker on A Hugging Face repo), on `mmproj-url` (projector) and on `model-draft` (draft)
    each shows section 1.10's line with its `key = value` text (or the unset text), in the picker's
    radio fieldset description after `Changed, not saved.` (the main model's: its repo field's);
    not an error (no `aria-invalid`). The bar's alert names `Hugging Face repo`, `MMProj`, `Draft
    model` in that order; the focus goes to the first.
14. **40 F.14 Use this value** on each of the three resets that picker to the fresh keys (the radio of
    section 1.5 on them, the picker unchanged, its keys out of the next save while the other edits stay
    in it), removes the line and focuses the checked radio (the main model: its repo field). Named
    `Use this value for Hugging Face repo`, `... for MMProj`, `... for Draft model` (2.5.3).
15. **40 F.15 Strings.** Every key of section 3 is in `en_US.json` with that text; `mmproj-from-repo`
    and `mmproj-from-repo-unnamed` are gone; the five bff keys and the two manager keys map through the
    page's refusal table (`ModelProfilePage.tsx` 800 to 900).
16. **40 F.16 Layout** (UX check). The draft's four choices stack per DL1.4; its Repo file legend on
    its first radio line (DL1.5); the disabled main row's muted words wrap under its text, not under
    the radio, at 320 px; a clash line and its button inside each picker box, at the radios' x; no
    sideways scroll at 320 px; axe clean, light and dark.

## 5. Accessibility (WCAG 2.2 AA)

- Each Repo file list is a `fieldset` with a `legend` whose name carries the picker
  (`MMProj Repo file`, `Draft model Repo file`) and the visible words in order
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); its lines (empty, unpaired, kept) are in the fieldset's `aria-describedby`
  ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). `draft-repo-unfiled` speaks of the saved
  choice, not of a row: it sits after the radios and is in the Draft model radio fieldset's
  `aria-describedby`, as Fb built it (amended 2026-12-06, brief 42 DR.5).
- The default mark and the main row's reason are words in the label, not colour or a tooltip
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)); a disabled radio is skipped by the
  arrow keys, as native radios do.
- Loading in the picker's polite status line; a failed read in its alert with the cause and Read
  again; a refusal under the list with focus on it
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages),
  [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- A choice, a re-derived radio and the draft following the main repo move no focus and change no
  other field ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)); the follow is a visible changed mark
  with "Changed, not saved." in text.
- Focus order: the main picker, then the projector's radios, its Repo file radios, its line's
  button; then the draft's, the same way ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). Use this
  value names its field ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
- Labels at least 24 px high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); 320 px with
  no sideways scroll, long file names wrapping anywhere inside the label's text span
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

## 6. Out of scope

Another repo's projector, and another repo's drafter or file for the draft (A Hugging Face repo stays
tag only); `spec-type`'s n-gram entries on the web; the Drafter row as a control; the create form (the
main picker only, 38); the aliased projector switches (`mmproj-auto`, `no-mmproj-auto`, env names: the
page reads `no-mmproj` only, the spelling `pai` and the web write); a split projector (left out of
`projectors` by the bff). Eagle3 drafters are listed but never ran (19c-R).

## 7. Tests that change

- `fe/src/FilePickers38F.test.tsx`: 38 F.1's radio lists (261) and the None case (295) with a repo main
  model; 38 F.3 (390) and every use of `mmproj-from-repo` / `-unnamed`.
- `fe/src/DesignLeftovers39.test.tsx` 245 (DL1.2's note) and `fe/ux/check.js` 3229 to 3246 (DL1.4
  counts three draft choices and a two-choice MMProj row): four and three with a repo main model.
- `fe/src/ModelSource22E.test.tsx` 170, `fe/src/HearthAssets.test.tsx` 315,
  `fe/src/ModelProfileCards1.test.tsx` 784: the changed `model-profile-assets-read-only`.
- `fe/src/Rebase41.test.tsx`, `fe/src/Defect19d.test.tsx`: clash rows beyond `model`.
- `fe/src/test/bff.ts` 2422 to 2500 and `fe/ux/stub.py` 367 to 390: the listing gains `projectors`,
  `drafters` and `sidecars.drafter`; a stub state with a repo main model and the Assets card open
  (both pickers on From the model's repo). `fe/src/HfSearch38.test.tsx`: rows gain `drafter: null`.
