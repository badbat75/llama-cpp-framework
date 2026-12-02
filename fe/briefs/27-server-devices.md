# Brief 27: the GPUs of a server profile (slice R5)

User, 2026-11-21, `ARCHITECTURE.md` "Resources belong to the server profile": a server profile binds
the GPUs its instances may use, in the key `[Server] Devices`. R1 to R3 built the key, its checks and
the memory check. R4, taking `device` off the model profile page, is done: IP5 moved the GPU
distribution card to the instance profile's per-model entry page (`fe/briefs/26-instance-profiles.md`,
`EntryCards.tsx`). This slice is the one left: the server profile page edits `Devices`. Reshaped on
2026-12-01 (the designer's re-evaluation): **no warning** for a Draft device or a Vision GPU outside the
profile's GPUs, because the entry page's save already refuses a GPU outside them
(`api-instance-profile-device-outside`). Criteria are **27 R5.n**.

## 0. What exists (read on main, 2026-12-02)

- **The read** (`GET /api/profiles/server/{id}`, `crates/bff/README.md` "the server file"): `Devices`
  is one string, `ROCm0,ROCm1` (the order `--device` takes) or `none`, and `null` when the file names
  no key, which means every GPU of the node.
- **The save** (`PUT /api/profiles/server/{id}`, the same body as today's form, `values` with
  `Devices` among them): `null` writes no key (every GPU); `"none"`; or the ids joined by `,` with no
  space. The bff judges only the shape (`checks::device_list`): 422 `device-bad-name` (`args`
  `["Devices", "<entry>"]`, `field` `Devices`) and 422 `comment-markers` (`field` `Devices`). An id the
  node has no GPU for is taken. Today the form carries `Devices` through untouched
  (`ServerForm.tsx` 479).
- **The node's GPUs** (`GET /api/node/devices`): `{probedAt, ramMib, cpuThreads, devices: [{id, name,
  backend, totalMib, freeMib}]}`, the probe's order, the CPU left out; `devices: []` when no card, and
  `probedAt: null` when no probe answered. A first read can take up to 35 s (it starts the engine's
  probe). Failures: 401, 403 `session-not-administrator` (session ended), 503 `client-unavailable`,
  502 `client-other`. Node info (A5) and the entry page's GPU card already read it.
- **No new API.** Both routes are served. (The bff README's "No page calls it" about
  `/api/node/devices` has been stale since A5; for the docs agent.)
- **The model profile page loses nothing**: it lists no device since IP5.

## 1. Decisions (preferences unless they cite a source)

1. **A field in the Resources card, not a new card.** The GPUs are a resource beside the threads, and
   a sixth card would change K2's card ids and memory for one field. It is the card's first field.
2. **Three meanings, three radios.** `Devices` holds "every GPU" (no key), "no GPU" (`none`) or "these
   GPUs". A check list alone cannot tell "every GPU" (which follows the node when a card is added)
   from "all the GPUs there are today". So: a radio group, and under its middle radio the check list
   of the node's GPUs.
3. **Only listed GPUs can be checked**, as brief 22 decision 3 (no free text). A saved id the probe
   does not list (a card removed, a probe that failed) stays as a checked row saying so, and can be
   unchecked; it cannot be typed back.
4. **The order.** A list is written in the probe's order. A saved list whose order differs is kept as
   saved while its set of GPUs is unchanged, so opening and saving the page never reorders the GPUs
   the entry pages' `tensor-split` weights follow.

## 2. The texts

| Key | English |
|---|---|
| `server-devices` | `GPUs` |
| `server-devices-hint` | `The GPUs that instances running this server profile may use. Each model's entry splits its layers over them, in this order.` |
| `server-devices-all` | `Every GPU of this node` |
| `server-devices-some` | `Only these GPUs` |
| `server-devices-none` | `No GPU (CPU only)` |
| `server-devices-row` | `{0}: {1}, {2} MiB` (id, name, `totalMib`) |
| `server-devices-row-missing` | `{0}: not found by this node's GPU probe` |
| `server-devices-loading` | `Reading this node's GPUs… The first read can take half a minute.` |
| `server-devices-failed` | `The node's GPU list could not be read, so no GPU can be checked now. Every GPU and No GPU still work.` |
| `field-error-devices-pick` | `Check at least one GPU, or choose another option.` |

Reused: `node-gpus-probed` ("As of {0}", local time of `probedAt`), `model-profile-gpu-no-probe`
(`probedAt` null), `node-gpu-memory-none` (`devices: []`), `read-again`, `api-device-bad-name`,
`comment-markers`' text, the save bar's keys.

## 3. Criteria (12)

**27 R5.1 Where.** The Resources card of the Server form on `#/profiles/server/<id>` starts with a
`fieldset` (legend `server-devices`, hint `server-devices-hint` tied to it with `aria-describedby`)
holding three radios in this order: `server-devices-all`, `server-devices-some`, `server-devices-none`.

**27 R5.2 From the read.** `Devices` `null` checks "Every GPU"; `none` (letter case aside) checks "No
GPU"; anything else checks "Only these GPUs" with each listed id checked.

**27 R5.3 The list.** Under "Only these GPUs", and only while it is checked, a list of checkboxes:
one per row of `devices` in the probe's order, labelled `server-devices-row`; then one per saved id
the probe does not list, checked, labelled `server-devices-row-missing`. The list sits inside the
"Only these GPUs" item, indented. `node-gpus-probed` with the probe's local time is the text of the
one status line above the radios, shown in every mode (accepted 2026-12-02).

**27 R5.4 Loading.** The devices read starts with the page, beside the profile read, and never
holds the form back. While it runs, the status line shows `server-devices-loading`; the radios work,
and "Only these GPUs" shows each saved id alone, with no "not found" text, until the first read
answers (R5.4b, 2026-12-02).

**27 R5.5 No GPUs, no probe, failure.** `devices: []` shows `node-gpu-memory-none`; `probedAt: null`
shows `model-profile-gpu-no-probe`; 503 or 502 shows `server-devices-failed` with a `read-again`
button that reads the route again, the focus staying on it. In all three, saved ids still show as
missing rows. A 401 or 403 follows the page's session rule.

**27 R5.6 What Save sends** (only when the field changed; otherwise the value as read): "Every GPU"
`Devices: null`; "No GPU" `Devices: "none"`; "Only these GPUs" the checked ids joined by `,` in the
probe's order, missing ids last in their saved order. A saved list whose set of checked GPUs is
unchanged is sent exactly as read (decision 4).

**27 R5.7 Dirty.** The Save bar counts the field dirty only while its value differs from the saved
one: switching radios and back, or unchecking and rechecking a GPU, leaves the page clean. Discard
restores the saved choice and checks.

**27 R5.8 Page check.** Save with "Only these GPUs" and nothing checked: `field-error-devices-pick`
under the fieldset's controls, `save-invalid` in the bar, the Resources card opened (K.15) and the focus
on the first checkbox (or the "Only these GPUs" radio when the list has none). Every checkbox of the
list has `aria-invalid="true"` and `aria-describedby` the error; the fieldset has no `aria-invalid`, which
ARIA 1.2 deprecates on roles that do not list it, `group` among them ([WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/#aria-invalid))
(accepted 2026-12-02).

**27 R5.9 Refusals.** 422 `device-bad-name` or `comment-markers` with `field` `Devices` marks the
fieldset with its text, opens the card and focuses the checked radio, by the page's refusal rule.

**27 R5.10 Keyboard and screen reader.** The radios are one Tab stop moved by the arrow keys; each
checkbox is a Tab stop toggled by Space. The fieldset's legend names both groups
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); hint, status and error lines are
tied by `aria-describedby` ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the list's
arrival or failure is announced once by the status line ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)).
Hiding the list when another radio is checked never strands the focus, which is on that radio.

**27 R5.11 320 px and 1280 px.** At 1280 px the fieldset sits in the card's label and control columns
like the other fields; at 320 px it stacks. A long GPU name wraps inside its label, the checkbox kept
on the first line. Each radio and checkbox, with its label, is a target of at least 24 by 24 px
([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)). No sideways scroll at 320 px or at 200 %
text ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

**27 R5.12 The UX check.** `STATES` gains `server-profile-devices` (the stub's `probe=node`, "Only
these GPUs" checked with one saved id the probe lacks) and `server-profile-devices-failed` (the devices
read answering 503).

`en_US.json` gains exactly the ten keys of section 2.

## 4. Out of scope

- The Threads caps from the node's `cpuThreads` (the bff caps by its own CPU count; same machine).
- Reordering GPUs by hand; a GPU's free memory; a warning for Draft or Vision devices (the entry
  page's save refuses those).
- The CLI's `pai server show` Devices row (a CLI slice).
