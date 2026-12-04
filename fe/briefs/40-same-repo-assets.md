# Brief 40: the projector and the draft model from the main model's own repo (defect 19c)

Criteria are numbered **19c.n** (the web) and **19c K.n** (the bff and core, for the architect). A
requirement change by the user on 2026-12-04, replacing brief 38's "the projector is local only"
(38 decision 2, 38 F.3) and the out-of-scope line on `--no-mmproj` (38 section 8). `PLAN.md` step 19.

User's words (2026-12-04): "se volessi scaricare gli mmproj ed il draft model sempre da hugging face, mi
fa scegliere dei modelli base da altri repo, se invece volessi usare quelli nello stesso repo del
modello principale, non li vedo da qui."

Builds on DL1 (brief 39: one `div.source-picker` per picker, three or more choices stack, legend on the
first radio line). Do not start the fe slice before DL1 is committed.

## 0. What exists (read on main at 94b60696, DL1 in the tree)

**The listing** (`crates/bff/src/hf.rs` 800 to 862 `document`, `crates/bff/README.md` "`GET
/api/hf/files`" 1217 to 1256): one row per main-model quant, `{tag, file, shards, size, sha256,
sidecars: {mmproj}, value: {hf-repo, hf-file?}, default}`. `sidecars.mmproj` is one path or `null`: the
projector llama.cpp pairs with that row (`pai_core::hf::build_listing`, `crates/core/src/hf.rs` 865 to
930, `find_best_sibling(files, model, "mmproj", "")`). Projector and drafter files are never rows
(`NOT_A_MODEL`, hf.rs 70). **The drafters are computed but not answered**: `Candidate` holds `mtp`,
`dflash`, `dspark` (hf.rs 727 to 742, each `find_best_sibling` at the row's tag), and `document` drops
them. Eagle3 is not computed ("no `draft-eagle3` handling yet", hf.rs 679 to 681).

**llama.cpp v1.1.1** (engine clone `~/.cache/private-ai/build-linux/llama.cpp`, tag `v1.1.1`):
- `--hf-repo`: "mmproj is also downloaded automatically if available. to disable, add --no-mmproj"
  (`common/arg.cpp` 3078 to 3086). The download runs when the example is the server, `no_mmproj` is
  false and neither `--mmproj` nor `--mmproj-url` is set (arg.cpp 394 to 395); the file is
  `find_best_sibling(all, primary, "mmproj")`, the same rule as the listing's `sidecars.mmproj`
  (`common/download.cpp` 876 to 886). **There is no key naming one projector file of the repo**: only
  `--mmproj FILE` (a local path), `--mmproj-url URL` and `--mmproj-auto` / `--no-mmproj` /
  `--no-mmproj-auto` (arg.cpp 2564 to 2586). A preset key may be the negated name: `no-mmproj = true`
  is read as `mmproj-auto = false` (`common/preset.cpp` 263 to 277).
- `--hf-repo-draft` (`-hfd`, `--spec-draft-hf`): "Same as --hf-repo, but for the draft model" (arg.cpp
  4057 to 4063). With no `--spec-type` (or `none`), llama.cpp lists every drafter sidecar of the draft
  repo at the tag, takes the first of **MTP, DSpark, DFlash, Eagle3**, sets `spec-type` to it and
  downloads only that sidecar, not the full model (arg.cpp 398 to 408, 567 to 583, 597 to 650). With a
  `spec-type` that names no `draft-*` entry, or a drafter the repo lacks, no sidecar is found and the
  **full model at that tag** becomes the draft (arg.cpp 647 to 651): for the main model's own repo,
  the main model loaded twice.
- `--model-draft FNAME` sets the draft's path and its `hf_file` "used if --spec-draft-hf is set"
  (arg.cpp 4348 to 4354); an explicit draft file turns the sidecar search off (arg.cpp 559 to 565).
- The main model's own drafter is fetched by the main `-hf` only when `spec-type` names it (arg.cpp
  390 to 393, 661 to 680).

**The framework's keys** (`crates/core/src/checks.rs`): `WEB_MODEL_PROFILE_KEYS` (346) holds `mmproj`,
`model-draft`, `hf-repo-draft` (38K); `spec-type` is in `MODEL_PROFILE_KEYS_NOT_ON_WEB` (445), read
only on the page. `no-mmproj`, `mmproj-auto` and `mmproj-url` are written nowhere (grep of `crates/`).
The save (`crates/bff/src/model_profiles.rs` 1280 to 1345): a `model-draft` and a `hf-repo-draft`
together are 422 `model-profile-bad-source` field `model-draft` (38 K.4); `model-draft` and `mmproj`
must be paths of the models walk (38 K.2); `hf-repo-draft` must be the `hf-repo` value of a listing
row that needs no `hf-file` (`hf::repo_is_listed`, hf.rs 698 to 716). Nothing checks that a draft repo
has a drafter.

**The web today** (`fe/src/OptionalPicker.tsx`, `ModelProfilePage.tsx` 1225 to 1260): the projector's
choices are None and A projector file, with the note `mmproj-from-repo` ("... so this can stay None")
while the main model is a repo, naming `sidecars.mmproj` only after the main model's Show quants.
**None is not none there**: with a repo main model and no key, llama.cpp loads the repo's projector.
The draft's choices are None, A model file and A Hugging Face repo (search and Show quants).

**`pai`** (`crates/app/src/hf.rs` 1471 to 1500, `derive_model_profile`): `pai model-profile download`
fetches the repo's projector (its tick, `--no-mmproj` off) and drafter (`--draft mtp|dflash|dspark`)
next to the model, and writes them as local `mmproj` and `model-draft` paths with `spec-type` from the
drafter's header. The web downloads nothing (brief 22): it names the repo and the instance fetches at
its first load. A difference on purpose, the same files.

## 1. Options

**Projector.**

| | What None, the repo choice and the file write | Key change | Trade-off |
|---|---|---|---|
| P1 | add **From the model's repo** (writes nothing: llama.cpp's own pick); None writes `no-mmproj = true` while the main model is a repo | `no-mmproj` joins the web keys | None means none; one bool key; the file is the one llama.cpp pairs, not a free pick |
| P2 | add From the model's repo, drop None while the main model is a repo | none | no way to switch the projector off on the web |
| P3 | list every projector of the repo, write `mmproj-url = https://huggingface.co/<repo>/resolve/<rev>/<file>` | `mmproj-url` + a bff host/file check | a free pick, but a second download path (`download_opts_for_url`, its own cache file, arg.cpp 497 to 529) and a URL check to build |

**Draft.**

| | What the repo choice writes | Key change | Trade-off |
|---|---|---|---|
| D1 | `hf-repo-draft = <main's hf-repo value>` (repo:tag): llama.cpp takes the repo's drafter at that tag | none; the listing answers the drafter, the save refuses a same-repo draft with none | uses keys the save already takes; the drafter is the one llama.cpp picks |
| D2 | `spec-type = draft-mtp` (or dflash, dspark), no draft key | `spec-type` onto the web | `spec-type` is a list with the n-gram entries, read only today: a bigger slice |

**Recommended: P1 and D1** (preference). Both show the user the file llama.cpp will fetch, before a
search, and keep llama.cpp's own pairing so the page holds no second rule. P1 fixes a None that lies
today. D1 needs no new save key. P3 is left for a later slice if a user needs another precision of
projector (question 2).

## 2. Design (P1, D1)

1. **A new first source choice.** While the main model's source, as edited, is a Hugging Face repo,
   both optional pickers show **From the model's repo** right after None: the projector `None`, `From
   the model's repo`, `A projector file`; the draft `None`, `From the model's repo`, `A model file`, `A
   Hugging Face repo`. With a local main model the choice is not rendered (the pickers are 38F's).
   Stacked one per line (DL1 decision 3: three or more choices stack).
2. **Which radio is checked follows the keys**, never the listing. Projector: `mmproj` set: A
   projector file; else `no-mmproj = true`: None; else a repo main model: From the model's repo; else
   None. Draft: `model-draft`: A model file; `hf-repo-draft` whose repo id (before `:`) equals the main
   model's repo id: From the model's repo; another `hf-repo-draft`: A Hugging Face repo; else None.
   Switching the main model's source between a file and a repo re-derives the projector's radio with
   no edit and no dirty mark (no key changes); a draft From the model's repo whose main model becomes a
   file shows A Hugging Face repo with the same repo text.
3. **The line under the repo choice names the file.** When the Assets card is open and the main model
   is a repo, the page reads `GET /api/hf/files?repo=<main model's hf-repo value>` once for both
   pickers, or reuses the main picker's quant list when Show quants already read it. The row is the
   main model's: the checked quant when the main picker lists quants, else the row whose `file` is the
   saved `hf-file`, else the `default` row. This read never shows the main model's quant list (22 E.2's
   kept line stays). The line is the description of the repo radio (`aria-describedby`) and sits under
   the radio group, inside the picker box, shown only while that radio is checked.
4. **The draft's repo choice is switched off when it would load the wrong thing**, with its reason as
   the radio's description, visible under it (the 38 F.5 pattern, muted): the row names no drafter
   (`draft-from-repo-none`); the main model's `value` carries `hf-file` (`draft-from-repo-ambiguous`:
   a draft repo names a tag only, 38 decision 2); the held `spec-type` is neither empty nor `none` and
   does not name the row's drafter type (`draft-from-repo-spec-type`). While the listing loads or
   failed, the choice stays enabled (the save checks, 19c K.3).
5. **The draft follows the main model's quant.** While the draft is From the model's repo, its value
   is the main model's current `value['hf-repo']`: picking another main quant changes it, the draft
   picker is marked changed and the save sends both.
6. **The Vision card counts the repo's projector**: its gate (38 F.8) is open while the projector is
   A projector file, or From the model's repo unless the listing answered `sidecars.mmproj: null`.
7. **Differs from `pai`**: `pai` downloads both files and writes local paths; the web names the repo.

## 3. States

| State | Projector line | Draft line |
|---|---|---|
| reading | `hf-quants-loading` with the repo (polite status) | the same text in its own box, from the one read |
| row has the file | `mmproj-from-repo` | `draft-from-repo` |
| row has none | `mmproj-from-repo-none` | radio switched off, `draft-from-repo-none` |
| read failed (each listing key: `hf-repo-unavailable`, `hf-busy`, `hf-repo-moved`, `hf-bad-answer`, `hf-tool-missing`, `hf-unreachable`, `hf-repo-invalid`) | `repo-files-failed` with the `api-<key>` text, then **Read again** (`read-again`) | the same line and button in its own box; either button reads once for both |
| 401 `session-required` | the picker's Sign in line (22P) | same |
| save refused 422 field `hf-repo-draft` `model-profile-draft-not-in-repo` | | alert under the draft picker (38 F.9) |

## 4. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-source-from-repo` (new) | `From the model's repo` |
| `mmproj-from-repo` (text changed) | `llama.cpp downloads {1} from {0} at the first load.` ({0} repo, {1} file) |
| `mmproj-from-repo-none` (new) | `{0} has no projector file for this model, so none is loaded.` |
| `mmproj-from-repo-unnamed` | removed (the failed line replaces it) |
| `draft-from-repo` (new) | `llama.cpp downloads the {1} drafter {2} from {0} at the first load.` ({1} MTP, DSpark or DFlash, an acronym from the reply) |
| `draft-from-repo-none` (new) | `{0} has no drafter file for {1}.` ({1} the tag) |
| `draft-from-repo-ambiguous` (new) | `Several files of {0} share the tag {1}, and a draft model can name only a tag.` |
| `draft-from-repo-spec-type` (new) | `This profile's spec-type, {0}, does not use the repo's {1} drafter, so llama.cpp would load the whole model again as the draft.` |
| `repo-files-failed` (new) | `The files of {0} could not be read: {1}` |
| `api-model-profile-draft-not-in-repo` (new) | `{0} has no drafter file for {1}, so the draft would be the whole model again. Pick another draft model, or None.` |

## 5. Acceptance criteria (web, slice 19c-F)

1. **19c.1** With a repo main model, the projector's radios read `None`, `From the model's repo`, `A
   projector file` and the draft's `None`, `From the model's repo`, `A model file`, `A Hugging Face
   repo`, in that order; with a file main model neither picker has `From the model's repo`.
2. **19c.2** The checked radio follows section 2.2, for each of: no key, `mmproj`, `no-mmproj = true`,
   `hf-repo-draft` of the same repo id (another tag included), of another repo, `model-draft`.
3. **19c.3** Opening the Assets card with a repo main model sends one `GET /api/hf/files` with the
   main model's `hf-repo` value (none when the main picker already listed quants, none with a file main
   model), and the main picker still shows its kept line, not its quants.
4. **19c.4** The projector line reads `mmproj-from-repo` with the row's `sidecars.mmproj`, or
   `mmproj-from-repo-none` when it is `null`; the row is the one section 2.3 names.
5. **19c.5** The draft line reads `draft-from-repo` with the row's drafter; the radio is disabled with
   `draft-from-repo-none`, `draft-from-repo-ambiguous` or `draft-from-repo-spec-type` in the three
   cases of section 2.4, the reason the radio's description.
6. **19c.6** A failed read shows `repo-files-failed` with the key's `api-` text and Read again, which
   reads once more; a 401 shows the Sign in line. A loading read is a polite status.
7. **19c.7** Saving the projector sends only what changed: From the model's repo sends `mmproj` and
   `no-mmproj` empty (each only if held); None with a repo main model sends `no-mmproj = true` (and
   `mmproj` empty if held); A projector file sends `mmproj` (and `no-mmproj` empty if held).
8. **19c.8** Saving the draft From the model's repo sends `hf-repo-draft` = the main model's current
   `value['hf-repo']` and `model-draft` empty if held; changing the main quant afterwards marks the
   draft picker changed and the save sends the new value.
9. **19c.9** Switching the main model between a file and a repo re-derives the projector's radio with
   no changed mark; a same-repo draft under a file main model shows A Hugging Face repo with its text.
10. **19c.10** The Vision card's gate follows section 2.6.
11. **19c.11** A 422 `model-profile-draft-not-in-repo` field `hf-repo-draft` reads its text under the
    draft picker, focus on its first radio (38 F.9's rule).
12. **19c.12** (UX check) The four-choice draft group and the three-choice projector group stack per
    DL1.4 (8 px gaps, one x); the repo line and a disabled reason sit at the radio text's x within 1 px;
    no sideways scroll at 320 px; axe clean, light and dark.

## 6. The bff and core (slice 19c-K, the architect first)

1. **19c K.1** The listing's rows add `sidecars.drafter`: `{kind: "mtp" | "dspark" | "dflash", file}`
   or `null`, the first of MTP, DSpark, DFlash the row has, llama.cpp's order (arg.cpp 567 to 583).
   Eagle3 is not computed by `pai_core::hf`: the architect decides whether to add it (then a repo with
   only an Eagle3 file is not refused by K.3) or to leave it (`draft-eagle3` has no handling yet).
2. **19c K.2** `no-mmproj` (bool, written `true` or absent) joins `WEB_MODEL_PROFILE_KEYS` and
   `MODEL_PROFILE_STAY_KEYS`, and `pai`'s `render_section` writes it (the pin test,
   `web_key_lists_are_exactly_what_render_section_writes`). Its value is `true` or `false` (checks).
3. **19c K.3** A save whose `hf-repo-draft` it changed names the same repo id as the section's `hf-repo`
   is 422 `model-profile-draft-not-in-repo` `[repo, tag]` field `hf-repo-draft` when that row has no
   drafter, or when the section's `spec-type` is set, not `none`, and names no `draft-*` entry of the
   row's drafter. Read through the listing cache, as `repo_is_listed`.
4. **19c K.4** Unverified: `--models-preset` with `hf-repo-draft` was never run with a real draft repo
   (38 K.7), nor `no-mmproj` in a preset. One real load of each on the node before the slice closes.

## 7. Accessibility (WCAG 2.2 AA)

- The repo radio's line and a disabled radio's reason are its description (`aria-describedby`), so
  they are read with the choice ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the reason is visible text, not a tooltip
  ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
- Loading in a polite status line, a failed read with its cause and Read again
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages),
  [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- A radio re-derived by the main model's switch moves no focus and changes no other field's value
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)); the draft value following the main quant is a
  changed mark, visible and in text ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- Focus order: each picker's radios in the order of 19c.1, then its fields
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); a disabled radio is skipped by the arrow keys,
  as native radios do. Labels at least 24 px high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)),
  320 px with no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

## 8. Out of scope

`mmproj-url` and a free pick among several projectors of the repo (P3, question 2); `spec-type` on the
web (D2); a separate small draft model kept in the main repo (D1 takes the repo's drafter sidecar
only); the create form (it has the main picker only, 38); the instance profile entry's projector rules
(`InstanceProfileModelEntry.tsx` 196 `FROM_MODEL` reads `mmproj` only, so a repo projector does not
yet open the vision device rows there: a follow-up, question 3).

## 9. Tests that change

- `fe/src/FilePickers38F.test.tsx`: 38 F.1's radio lists (261) and the None-on-both case (295) with a
  repo main model; 38 F.3 (392) and every use of `mmproj-from-repo` / `mmproj-from-repo-unnamed`.
- `fe/src/DesignLeftovers39.test.tsx` and `fe/ux/check.js` 3172 to 3190 (DL1.4 counts three draft
  choices): four with a repo main model, and the projector stacks.
- `fe/src/test/bff.ts` and `fe/ux/stub.py`: the listing rows gain `sidecars.drafter`; a stub state
  with a repo main model and the Assets card open.
- `fe/src/HfSearch38.test.tsx`: rows built with `sidecars` gain `drafter: null`.
