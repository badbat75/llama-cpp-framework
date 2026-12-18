# Brief 116: an architecture llama.cpp does not know, and Strata's catalog as served (PLAN step 35, LA5 and CA3)

The web UI half of step 35's catalog design (architect, 2026-12-18). The data is built and served: LA4
(`GET /api/profiles/model/{id}/model-info` gains `info.architecture` and `info.architectureKnown`) and CA2
(`GET /api/strata/scan` gains `catalog`), both in `fe/briefs/api-contract.md`. Criteria are `CL116.N`; test names
cite `116 CL116.N`. Out of scope: the warning on a configuration's page (`InstanceProfileModelEntry.tsx`, which
also reads model-info: a later slice if wanted), a warning in the New model profile form before the file is saved,
and anything in the bff or the manager.

## Part 1. LA5: the model page says when llama.cpp does not know the architecture (CL116.1 to CL116.5)

What a user meets today: a model profile whose GGUF names an architecture the installed llama.cpp lacks saves
fine and then fails to load, with llama.cpp's "unknown model architecture" in the instance's log
(`src/llama-model.cpp` 441 of the llama.cpp clone: `throw std::runtime_error("unknown model architecture: ...")`).
Nothing on the page says so before a start.

**CL116.1 Data.** `readModelInfo` (`fe/src/api.ts`) reads two more facts: `architecture`, a non-empty string or
`null` (anything else: `null`), and `architectureKnown`, `true`, `false` or `null` (anything else, or absent: `null`).
A read with a `reason` and no facts carries neither. The page already reads model-info with the profile
(`ModelProfilePage.tsx` ~602, again after a Reload or a save), so no new request.

**CL116.2 When.** The warning shows only when all hold: the profile is a llama.cpp one (its engine is llama.cpp;
never on a Strata profile, where the manager sends `null` anyway), the read has facts, `architectureKnown ===
false`, and `architecture` is a string. `true`, `null`, a missing key, a read with a reason, or a failed read: no
warning and no empty box.

**CL116.3 Where and what.** Right under the page's summary line (`p.model-profile-summary`, the "Engine llama.cpp,
model …" line, which names the same saved file), before the prepare status line: a `div.notice` (the existing
Notice look) holding one inner `div` (the notice is a flex row, as brief 99.6's) with two `p`:
- `model-profile-arch-unknown` filled with the architecture: "The installed llama.cpp does not know this model's
  architecture, {0}, so it cannot load this model." (`{0}` in `span.mono`, the name whole, wrapping anywhere: a
  64-byte name has no break point);
- `model-profile-arch-unknown-next`: "Update llama.cpp to a release that supports it, or choose another model
  file in the Assets card."
The summary keeps its own 24 px under it, the notice has `--space-5` under it, so the page below keeps its rhythm.
Why here (preference): it is about the saved file the summary line names, and it is the first thing on the page,
before a user opens a card; the Assets card's Model file is where the second remedy happens, and the text names it.

**CL116.4 Screen reader.** The notice sits in an always-mounted `div role="status"` (empty, no height, while there
is no warning), so it is announced once when it appears: at the page's first read, and after a save or a Reload
whose read turns it on ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Not an alert: it does not
interrupt and needs no action now (ruled). The words carry the meaning; the Notice's border and surface are not the
only cue ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). No focus moves.

**CL116.5 Layout.** At 320 px and at 200 % text the notice wraps inside the column with no sideways scroll, a
64-character architecture name breaking inside its `span` ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
[1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). Light and dark, axe clean.

## Part 2. CA3: the Strata notice names the catalog the scan serves (CL116.6 to CL116.9)

What exists (brief 112 SA112.7, brief 113 RA113.4): for a build with `custom && !canStart && missing.length === 0`
the card shows a `div.notice` with `prepare-outside-catalog` (the catalog's names fixed in the text) and
`prepare-outside-catalog-next` (the link to Model profiles), and a Cancel-only actions row.

**CL116.6 Data.** The scan's reply is read with `catalog`: an array of strings, blank or non-string entries
dropped, order kept; absent or not an array: `[]`.

**CL116.7 With titles** (`catalog.length >= 1`), the notice's inner `div` holds, in order:
- a `p` with `prepare-outside-catalog` (new text, no names);
- a `p` with `prepare-outside-catalog-list`, then right after it a `ul` with one `li` per title, in the reply's
  order, each title whole (a title holding `, ` is one item), disc markers kept, `overflow-wrap: break-word` as
  inherited (the briefs 112 and 113 list conventions, `fe/DESIGN.md` 7 "Several profile names are a list");
- a `p` with `prepare-outside-catalog-next`, its "Model profiles" words the link to `#/profiles/model` (unchanged).
No cap on the list: Strata's catalog is the whole answer, and a cut list would hide the one the user wants.

**CL116.8 With no titles** (`[]`, an older Strata): the first `p` (`prepare-outside-catalog`), then a `p` with
`prepare-outside-catalog-next-none`, its "Model profiles" words the same link. No list, no list intro, no names.

**CL116.9** Everything else of the card stays as built (the status `prepare-scanned-outside`, the Found list, the
Cancel-only row, no description target). The screen reader hears the notice's sentences and "list, N items" with
each title (1.3.1). At 320 px and 200 % text no sideways scroll.

## Strings (`fe/src/strings/en_US.json`)

Changed (the fixed names go, user's ruling 2026-12-18):

    "prepare-outside-catalog": "Strata prepares only the builds in its catalog, and this file is not one of them, so Strata cannot prepare it."

Unchanged: `prepare-outside-catalog-next` ("Download one of those builds with the llama.cpp download on the Model
profiles page, then prepare that model profile."), `prepare-models-link`, `prepare-scanned-outside`.

New:

    "prepare-outside-catalog-list": "The builds in Strata's catalog:",
    "prepare-outside-catalog-next-none": "Download a build Strata supports with the llama.cpp download on the Model profiles page, then prepare that model profile.",
    "model-profile-arch-unknown": "The installed llama.cpp does not know this model's architecture, {0}, so it cannot load this model.",
    "model-profile-arch-unknown-next": "Update llama.cpp to a release that supports it, or choose another model file in the Assets card."

No em-dash. `fe/src/test/bff.ts` gets the same values (it copies `prepare-outside-catalog` today, line ~2534).

## Pins that flip

- `fe/src/StrataOutsideCatalog112.test.tsx`: the notice's text is no longer one `p` with the names; its fixture
  gains `catalog` (two titles, one holding `, `), and the 112.7 notice test reads the CL116.7 order. Add the
  CL116.8 case (`catalog: []` and `catalog` absent).
- `fe/src/test/bff.ts` ~2534: the new `prepare-outside-catalog` value.
- New tests: `fe/src/ModelArchUnknown116.test.tsx` (CL116.1 to CL116.4: shown on `false` with a name; absent on
  `true`, `null`, a missing key, a reason read, a Strata profile; the text and the `span.mono`; the status wrapper
  mounted empty; shown after a Reload whose read turns it on).

## Stub and UX check

- `fe/ux/stub.py` model-info (~2640): a key `arch` with values `known` (default: `"architecture": "qwen3",
  "architectureKnown": true`), `unknown` (`"architecture": "a-very-long-architecture-name-with-no-break-0123456789abcdefghij"`,
  64 characters, `"architectureKnown": false`) and `nolist` (`"architecture": "qwen3", "architectureKnown": null`).
- `fe/ux/stub.py` scan (~2571): `scan=custom` answers `catalog` with three titles, one holding `, ` (for example
  `"Qwen3.6 27B, Unsloth UD-Q8_K_XL"`); a new `scan=customnone` answers `catalog: []`.
- `fe/ux/check.js`: new state `model-profile-arch-unknown` (`session=admin&arch=unknown`, the model page
  `MODEL_PROFILE_ID`, wait for the text of `model-profile-arch-unknown` before `{0}` with `S[key]?.split('{0}')[0]`,
  a probe: the notice right after the summary line, inside a `[role=status]`, no sideways scroll, the `span.mono`'s
  `scrollWidth <= clientWidth`). The state `prepare-add-custom` waits for `prepare-outside-catalog-list`'s text and
  expects three `li` in the notice; new state `prepare-add-custom-none` (`scan=customnone`) waits for
  `prepare-outside-catalog-next-none`'s first 20 characters and expects no `ul` in the notice. Every model page
  state keeps passing with `arch=known` (no notice).

## Files the coder touches

`fe/src/api.ts` (CL116.1), `fe/src/ModelProfilePage.tsx` (CL116.2 to CL116.5), `fe/src/StrataPrepare.tsx`
(CL116.6 to CL116.9), `fe/src/strings/en_US.json`, and `fe/src/index.css` only if the notice's bottom margin or the
`span.mono` wrap needs a rule (measure first: `.notice` and `.mono` may already do it).
