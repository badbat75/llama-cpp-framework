# docs\

The configuration references and the developer references. The `.md` files are the source:
read as is on GitHub and by agents. `tools\site\` (`cargo run -p docs-site`) generates the HTML
site from them and from `benchmarks\bench.db`: the charts drawn, the citations linked, a page
per cited campaign; `.github\workflows\docs-site.yml` publishes it on GitHub Pages at every push to
`main`. Nothing here may need the site to be read.

`cargo run -p docs-site -- --check` checks every rule below that a program can (front matter,
required sections, cited campaigns, chart blocks) and the site build fails on the same; run it
before committing a change to `docs\`. Without `--check` it writes the site to
`build\<os>\site\` (`--out <dir>` elsewhere).

## Page types

Every page starts with a YAML front matter block (GitHub shows it as a table) whose `type`
says which rules apply. `README.md` is the index: a new page gets its line there.

| `type` | pages | what it is |
| --- | --- | --- |
| `gpu` | `amd_ai_pro_r9700.md`, `nvidia_rtx4070_super.md` | one card: the measured optimum per llama.cpp/server/model-profile parameter on it |
| `model` | `qwen3.8_27b.md`, `qwen3.8_flash_next.md` | one model: the same, on the cards it was measured on |
| `engine` | `strata.md` | one inference engine that is not llama.cpp: its settings, measurements and profiling on the test machine's cards |
| `reference` | `build-pipeline.md`, `build-prerequisites.md`, `build-compiling.md`, `build-packaging.md`, `build-macos.md` | developer reference; the measurement rules below do not apply |

A new `gpu`, `model` or `engine` page starts from `templates\<type>.md` (a copy, then fill it; `templates\` holds no pages and the site skips it). File
names stay flat in `docs\` and are never renamed: code, the frozen benchmark prompts and
bench.db notes cite them by path.

## Front matter

```yaml
---
title: Qwen3.8-27B                  # the page's subject, as a heading would name it
type: model                         # gpu | model | engine | reference
status: draft                       # draft | reference (every Settings row measured)
gpus: [AMD Radeon AI PRO R9700]     # bench.db gpu.name of each card it covers
models: [Qwen3.8-27B]               # bench.db model.name prefixes it covers
platforms: [linux, windows]
llama-cpp: v0.5.0 to v0.8.0         # the releases its rows were measured with
updated: 2026-10-31                 # the last change to a measured value
---
```

`gpus` and `models` are how the site links a campaign page to the guides that cite it;
a `reference` page has neither. An `engine` page has `engine: <name>` (`strata`), with `status` and `platforms`
required as on the other two; `llama-cpp` is neither required nor refused there. The campaigns a page cites are NOT listed here: they are
read from its "(campaign `name`)" citations, so the list cannot drift.

## Sections (`gpu`, `model` and `engine`)

Numbered `## N. <title>`, cited by number within the page as a link to the heading's anchor
(in `qwen3.8_27b.md`, `[section 6](#6-linux-against-windows)`). Required, under these names:

- `gpu`: `Runtime prerequisites`, `Device facts`, `Settings`, `Choices that look better than they measure`, `Checking a configuration`, `Not yet measured (placeholders)`.
- `model`: `Model facts`, `Recommended settings`, `Choices that look better than they measure`, `Not yet measured (placeholders)`.
- `engine`: `Engine facts`, `Settings`, `Choices that look better than they measure`, `Profiling`, `Not yet measured (placeholders)`.

A required title may carry a qualifier in parentheses (`Recommended settings (two cards)`).
Other sections are topics a reader looks for (drafters, the KV cache, Windows), placed where the
page reads best, not appended by date; when one moves, update the citations to it across the repo
(`PLAN.md`, `patches\llama.cpp\README.md`, `patches\llama.cpp\candidates.md`, code comments, skills). The tables keep their columns:
settings `key | value | evidence`, choices `option | result`, placeholders
`parameter | current value | question | result` (`TBD` until a campaign answers it, `partly: ...`
for what one answered, `TBD: needs ...` if it needs hardware missing from the test machine; a row
fully answered moves to the settings or the choices table).

## Rules for `gpu`, `model` and `engine` pages

- A complete review, not a log: follow the `write-docs` skill (`.agents\skills\write-docs\SKILL.md`), through the `docs` agent. A new finding is merged into the topic it changes, and the page is written as of today, with no history.
- Terse: a table cell holds one headline comparison; the reasoning goes in the prose under the table.
- Every value traces to a measurement; a value recorded in `benchmarks\bench.db` names its campaign, as in (campaign `27b-kv-f16-20261016`) (`pai bench query campaigns --db benchmarks\bench.db` lists them), never a local archive file or path; no absolute paths. A cited campaign must exist in bench.db. A campaign reaches the site only once a guide cites or charts it. A failed leg is left out, unless it sets a limit a reader must respect; then state the limit.
- A value with no bench.db campaign (an engine's run, a figure read by hand) is stated with its date, its method and `not in bench.db`, never cited as a campaign. A later `pai bench` campaign of the same setup replaces it with its citation.
- When a campaign changes a result, update the row (and fill or retire its placeholder) in the same change, and `updated` in the front matter.
- Runs recorded without a spec are `spec = custom`: say the method in the row or the section intro (temperature, repetitions, prompt, output cap), since no spec version stands for it.
- An `engine` page covers ITS engine: card facts go to the card's page. A model measured only on an engine gets a section of the engine page, not a `model` page, because a `model` page needs a `llama-cpp` key that such figures cannot fill.
- A `gpu` page covers ITS card only: no split vector of one pairing, no mention of the other card. One exception: an example `models.ini` section, folded in `<details>` under the multi-GPU section, may keep its `tensor-split`, with absolute paths removed.
- No hardware identifiers: MAC addresses, serial numbers, GPU UUIDs and the like. A backend device id (`ROCm1`, `CUDA0`) is fine: an enumeration index that identifies no machine. Its numbering depends on the machine, so a reader checks their own with `llama-server --list-devices`. A PCI address is fine too: it names a slot position and identifies no machine.
- A `model` page names the cards it was measured on but stays about the model; per-card detail stays in the card guides, which it cites.

## Charts: `bench-chart` blocks

A chart is a fenced code block tagged `bench-chart`, placed right after the table that
holds the same numbers (the table stays: the chart illustrates it and never replaces it).
GitHub shows the block as text; the site draws it from bench.db. One `key = value` per line,
`;` starts a comment:

````md
```bench-chart
title    = Decode total by scenario, 43.7k tokens
campaign = swift27b-concurrency-2xr9700-linux-20261031
metric   = decode-total        ; see the list below
x        = concurrency         ; a run parameter (bench scope first, then preset, server)
series   = split-mode          ; one bar or line per value; unset reads as the default
where    = prompt=bench-prompt-long   ; optional filter
```
````

- `campaign`: one name, or several separated by `,`. Every one must exist in bench.db.
- `metric`, per run, mean over repetitions (± sd shown on hover):
  - `prefill`, `decode`: t/s per request (`result.prefill_tps`, `decode_tps`), cold requests only for `prefill`;
  - `prefill-total`, `decode-total`: the tokens of the requests that ran at once over the window they share, per repetition, then the mean (`bench::concurrent_totals`: recomputed from each request's send offset in `result.detail` and its timings, since bench.db stores no total row); a single request's total is its own rate;
  - `decode-warm`, `decode-cold`: per request, by the request's role in a concurrency scenario;
  - `acceptance`: drafted tokens accepted, %;
  - `free-mib`: free memory per device after the first prefill (`run_device`), one bar per device.
- `x`, `series`: a run parameter key (`concurrency`, `prompt`, `split-mode`, `ctx-size`...) or `label`. A key a run lacks reads as `unset` (the llama.cpp default). Numeric `x` values are drawn in ascending order, others in run order.
- `where`: `key=value` pairs separated by `,`, all required to match.
- Optional: `title` (else the metric and campaign), `unit` (else from the metric), `rename` (display names of values, `a=b` pairs separated by `,`, e.g. `unset=layer`: labels only, `where` still matches the raw value; a value holding a comma is written as is, `ngram-map-k4v,draft-mtp=k4v + mtp`).

A block that names a missing campaign, metric or key, or finds no data after `where`, fails
`--check` and the site build. On the site each chart carries its numbers in a "Data" table, and
`tools\site\src\site.js` adds a tooltip and legend toggles (the page reads the same without it).
Check that a chart's bars match its table: a run holding several prompts pools them.

## Other rules

- No em-dashes (the repo rule): the only exceptions are data: the rows of `benchmarks\bench.db`, the sha256-pinned prompts under `benchmarks\prompts\`, and a glyph inside a code span that names it.
- `flyer\product-sheet.html` is a printable product sheet for people to share (A4, opens in a browser, prints to PDF from it), not a page: the site reads only the `.md` files of `docs\` and copies `docs\assets\` (`tools\site\src\page.rs` `load_all`, `tools\site\src\main.rs`), so it publishes no flyer and `--check` never reads one.
- Images go in `assets\`, referenced by relative path; no page has a screenshot today, one added later goes in `assets\screenshots\` (the site serves what is under `assets\`). Diagrams are hand-written SVG in `assets\diagrams\` (GitHub and the site show the same file): colours as CSS variables with a `prefers-color-scheme: dark` block, no script, no external font, and only what the page's text states.
- The site puts an index of the `##` and `###` headings under each page's title (GitHub's anchors); nothing to write for it.
- `build-pipeline.md` (the entry page) and its topic pages `build-prerequisites.md`, `build-compiling.md`, `build-packaging.md`, `build-macos.md`: developer reference for the build phases and conventions; only the front matter and the em-dash rule apply.
