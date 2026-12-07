# Brief 47: the bootstrap interface under the AllReduce choice (RCCL off at boot)

Criteria are numbered **NS.n** (NS.1 to NS.12 the web page, NS.13 to NS.15 `pai`) (test names cite them so: `NS.4`); `47.n` is taken by brief 4.8's
timeout tests. One slice of the tester's size. `PLAN.md` "Bugs first", item "RCCL off at boot".

Why: RCCL's bootstrap needs a socket interface. An instance that loaded before the NIC had an address
fell back to the internal AllReduce with no warning; `NCCL_SOCKET_IFNAME=lo` fixed it in a standalone
RCCL run (the PLAN item has the reproduction). On one node every rank is in one process, so `lo`
always works.

## 0. What exists (main at 60ac781f)

- The AllReduce choice: `fe/src/ServerForm.tsx` 1179 to 1194, a `SelectField` in the SDK card's
  "CUDA and ROCm" subgroup, values `default`, `nccl`, `internal`, `none`; the CUDA graphs checkbox
  follows it. The page sends its whole document (`fe/DESIGN.md` "Changed field and partial save").
- The key in the file: `crates/core/src/server_cfg.rs` 740, `str_line_or_hint`: a set value is written
  `CudaAllreduce = nccl`, an unset one as the commented hint line. The bff maps each key in
  `crates/bff/src/server.rs` ~308 (`key`, `read`, `write`).
- The client checks: `checks()` in `ServerForm.tsx` 355; the refusals the form knows: `REFUSALS`
  ~385.
- `pai server set` sets the same key with `--cuda-allreduce` (`crates/cli/src/cli.rs` 380 to 385,
  applied 468); its string options clear a key with an empty value (`--state-dir ""`, `opt_nonblank`,
  cli.rs 492); `pai server show` prints one row per key (cli.rs ~1152).
- The engine: with `GGML_CUDA_ALLREDUCE` unset, Linux tries the NCCL (RCCL) init first, Windows the
  internal one (`ggml_backend_cuda_comm_init`, `ggml/src/ggml-cuda/ggml-cuda.cu` ~1640 in the clone).
  So the boot fallback hits `default` on Linux as much as `nccl`.

## 1. Design choices (and why)

1. **Key `NcclSocketIfname`**, a string in `[Server]`, exported as `NCCL_SOCKET_IFNAME` only beside
   `GGML_CUDA_ALLREDUCE=nccl` and when `CudaAllreduce` is unset (`default`), with `lo` when unset
   (user, 2026-12-08: under `default` Linux tries NCCL first, section 0); never under `internal` or
   `none`. Unset is written as the commented hint, as `CudaAllreduce` is:
   `; NcclSocketIfname = lo  ; bootstrap interface of RCCL/NCCL (env NCCL_SOCKET_IFNAME), exported with CudaAllreduce = nccl or unset; commented = lo`.
   A blank or all-space field saves `null`; a typed value is saved trimmed, as typed (`lo` typed is
   written as `lo`: harmless, and the user asked for it).
2. **One interface name, stricter than the kernel, on purpose.** Rule (the same in the form and in
   `pai-core`'s server check, so the bff and the manager agree):
   `/^(?!\.{1,2}$)[A-Za-z0-9._-]{1,15}$/` on the trimmed value. 15 is the kernel's limit
   (`IFNAMSIZ` 16 with the NUL; the kernel also refuses `.`, `..`, `/`, `:` and white space:
   [`dev_valid_name`, net/core/dev.c](https://elixir.bootlin.com/linux/latest/source/net/core/dev.c)).
   The character set covers systemd's predictable names and the usual `eth0`, `br-x`, `wg0`, and
   leaves out `;` and `#` (the INI cuts there), so no separate comment-marker check is needed.
   **NCCL's `^` (exclude), `=` (exact) and `,` (list) are refused**
   ([NCCL environment variables, NCCL_SOCKET_IFNAME](https://docs.nvidia.com/deeplearning/nccl/user-guide/docs/env.html)):
   one node needs one interface; an exclusion list picks by elimination and brings back the boot race
   (a NIC with no address yet); `=lo` would be written `NcclSocketIfname = =lo`, hard to read and with
   nothing to add on one node (accepted by the user, 2026-12-08). A hand-written value outside the rule is refused at the next save with
   the error below, so the user sees it.
3. **Shown while the choice is `default` or `nccl`, hidden under `internal` and `none`** (user,
   2026-12-08), directly after the AllReduce select, before the CUDA graphs checkbox. Not drawn
   disabled: the field has no use at all under the other two. This extends `fe/DESIGN.md`'s "One exception" for hidden
   fields to a select (amended in the same change).
4. **A value typed is kept when the choice moves to `internal` or `none`**, and saved as it is:
   hiding changes no value (`fe/DESIGN.md`, the same exception). It does nothing then, since the
   launch does not export it there; moving back shows it again.
5. **The AllReduce hint says the field appears** (3.2.2: a change that reveals content is announced
   beforehand), so no live region is added.

## 2. Texts (`fe/src/strings/en_US.json`)

| Key | English |
| --- | --- |
| `server-nccl-ifname` | `Bootstrap interface` |
| `server-nccl-ifname-hint` | `The network interface the collective library (RCCL, or NCCL on CUDA) uses to connect the GPUs when the instance starts.\nOn one node every GPU runs in one process, so lo, the loopback interface, always works, even at boot before the network card has an address. A network card with no address yet makes the library fail, and the engine falls back to the internal AllReduce without a warning.\nLeave it empty for lo.\nVariable: NCCL_SOCKET_IFNAME` |
| `server-nccl-ifname-default` | `unset: {0}` (placeholder; `{0}` is `lo`, not a string) |
| `field-error-nccl-ifname` | `Enter one interface name, such as lo or eth0: at most 15 letters, digits, dots, hyphens or underscores.` |
| `api-nccl-ifname-bad` | `{0} is not one interface name: use at most 15 letters, digits, dots, hyphens or underscores, such as lo.` |

Amended: `server-allreduce-hint`, two of its lines become
`default = don't set the variable: on Linux the collective library when the build links one (RCCL for ROCm), then the internal method; on Windows the internal one. Shows the Bootstrap interface field below.`
and
`nccl = the collective library (RCCL on ROCm; NCCL on CUDA where the build found it). Shows the Bootstrap interface field below.`

The server refusal: 422 `nccl-ifname-bad`, `args` `[value]`, `field` `NcclSocketIfname` (the bff's
`server_cfg::check`). `REFUSALS` maps it to `api-nccl-ifname-bad` and to the field.

## 3. Acceptance (NS.n)

- **NS.1** A document with `CudaAllreduce: "nccl"` or `null` (the select at `default`) shows a text
  field labelled `server-nccl-ifname` right after the AllReduce select and before the CUDA graphs
  checkbox; with `internal` or `none` the field has the `hidden` attribute (or is not rendered) and
  is not in the Tab order.
- **NS.2** Changing the select from `internal` to `nccl` or `default` shows the field and moves no
  focus (focus stays on the select); changing it to `internal` or `none` hides it. Tab from the select reaches the field's input next while shown
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- **NS.3** The input: `type="text"`, monospace, `autocomplete="off"`, `spellcheck="false"`, its
  placeholder `server-nccl-ifname-default` filled with `lo`, its value the document's
  `NcclSocketIfname` (empty for `null`).
- **NS.4** Accessible name `Bootstrap interface` from the visible label
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); the hint is the shared field hint (button
  with `aria-controls`, `fe/DESIGN.md` "Hint"), each `\n` a paragraph
  ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
- **NS.5** Save with the field empty or all spaces sends `NcclSocketIfname: null`; with ` eth0 ` sends
  `"eth0"`; with `lo` sends `"lo"`.
- **NS.6** A value typed under `nccl`, then the select moved to `internal`, then Save: the body
  carries `CudaAllreduce: "internal"` and the typed `NcclSocketIfname`. Moving back to `nccl` shows
  the typed value. The field counts in the SDK card's changed count while hidden.
- **NS.7** The client check refuses, with `field-error-nccl-ifname` and no request: `^lo`, `=lo`,
  `lo,eth0`, `eth 0`, `a/b`, `a:b`, `lo;x`, `.`, `..`, and 16 characters; it accepts `lo`, `eth0`,
  `enp19s0`, `br-lan`, `wlan0.1`, `a_b`, and exactly 15 characters.
- **NS.8** On a refused value the error paragraph sits under the input, the input has
  `aria-invalid="true"` and the error's id in `aria-describedby`, and focus goes to the input
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- **NS.9** A refused value while the field is hidden (typed under `nccl`, select moved to `none`,
  Save): the field is shown while the error stands, with NS.8's error and focus; fixing or clearing
  the value hides it again on the next render where the select is `internal` or `none`.
- **NS.10** A 422 `{key: "nccl-ifname-bad", args: ["^lo"], field: "NcclSocketIfname"}` shows
  `api-nccl-ifname-bad` filled with `^lo` under the input, as NS.8.
- **NS.11** `server-allreduce-hint`'s `default` and `nccl` lines carry the amended texts (section 2).
- **NS.12** At 320 px the label sits above the input, the input fills the field's width, and the page
  has no sideways scroll with a 15-character value and with the error shown
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

Rust side (tester and coder, not the web tests): `server_cfg` round-trips the key and writes the hint
line when unset; `check` refuses outside the rule with `nccl-ifname-bad`; the launch exports
`NCCL_SOCKET_IFNAME` = the value, else `lo`, when `CudaAllreduce` is `nccl` or unset, and not when it
is `internal` or `none`; the bff maps the key in `server.rs`.

The command line (same slice, user 2026-12-08), matching `--cuda-allreduce`'s place and style in
`ServerSet` (`crates/cli/src/cli.rs` 380 to 385, applied ~468):

- **NS.13** `pai server set --nccl-socket-ifname <name>` sets `NcclSocketIfname` to the trimmed name,
  after the same checks every save runs; `--nccl-socket-ifname ""` (empty or spaces) clears it back to
  the commented line, as `--state-dir ""` does (`server_cfg::opt_nonblank`). Its `--help` line
  (literal, not a strings key, per `AGENTS.md`): `Bootstrap interface of RCCL/NCCL (env
  NCCL_SOCKET_IFNAME), exported with --cuda-allreduce nccl or default; empty = lo.`
- **NS.14** A name outside the rule (`^lo`, `lo,eth0`, 16 characters) is refused with nothing written,
  the refusal key `nccl-ifname-bad` (the one `server_cfg::check` returns), its `cli.toml` text
  `nccl-ifname-bad = "{0} is not one interface name: use at most 15 letters, digits, dots, hyphens or underscores, such as lo"`,
  and a non-zero exit.
- **NS.15** `pai server show` prints a row `NcclSocketIfname:` with the value, or `lo (default)` when
  unset, after the `CudaAllreduce:` row (literal: `server show` output is read by scripts, `AGENTS.md`).

## 4. UX check (`fe/ux/check.js`, stub `fe/ux/stub.py`)

- Stub: a new parameter `allreduce=nccl` sets the server document's `CudaAllreduce` to `nccl`
  (`NcclSocketIfname` stays `null`); the default document gains `"NcclSocketIfname": None`.
- The default document (`CudaAllreduce: None`) now shows the field: the existing `server-profile`
  state covers the `default` case with no change.
- `server-profile-nccl`: `set: 'session=admin&key=shown&allreduce=nccl'`, hash
  `#/profiles/server/default`, expect `label[for$="-NcclSocketIfname-control"]` (a one-control `TextField` has no `-label` id, `fe/src/Field.tsx` 255) with `S['server-nccl-ifname']`
  (the SDK card opened if folded, as the existing SDK states do).
- `server-profile-nccl-error`: the same, then `opens` fill `[id$="-NcclSocketIfname-control"]` with
  `^enp19s0-longname`, click Save, then `[id$="-NcclSocketIfname-error"]`: measures the error and the
  Save bar at 320 px and 200 %.

## 5. Out of scope

- NCCL's other socket variables, and Windows: RCCL is not used there (the internal method is the
  default), so the field shows under `default` but does nothing, as the hint's Linux wording says.
