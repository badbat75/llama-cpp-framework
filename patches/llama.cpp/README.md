# Patches applied to llama.cpp

`xtask build` checks out the newest `vX.Y.Z` tag in `build/<os>/llama.cpp` and applies every
`*.patch` here in file-name order. Before a checkout that moves to another tag it reverts them;
whatever the revert leaves behind is stashed in the clone (`git stash list`), never discarded.

**A patch that no longer applies stops the build.** Either refresh it for the new tag or delete
it. Refresh with `git apply --3way` on a clean checkout of the tag, and update its sha256 here.

| Patch | For | Upstream |
| --- | --- | --- |
| `0001-qwen35-fastmtp-d2t` | Load-time checks on the FastMTP `d2t` sidecar on `qwen35` | Trim itself in v1.2.0 (commit `04b24aa53`, PR #29143); not its checks |
| `0005-qwen35-mtp-graph-realloc-pr31415` | Stops draft reallocations after an image on `qwen35` | PR #31415, open |
| `0006-qwen4exp-mtp-graph-realloc` | The same fix on `qwen4exp` (Qwen3.8-Flash-Next) | Our port, not published |
| `0007-hf-oauth-token` | Accepts Hugging Face OAuth access tokens (`hf_oauth_`) in `is_valid_hf_token` | No equivalent |
| `0008-hip-staged-upload-multirow-pr35322` | Groups the HIP staged upload's small rows into ~1 MiB chunks, so a split-mode tensor load does not hang | Upstream PR #35322, merged 2026-12-22 |
| `next/0009-nemochonk-graph-realloc` | Stops graph reallocations on `nemochonk`, target and MTP draft; not applied by the build until the bundled release has `nemochonk` | Our patch, not published |

`0002`, `0003` and `0004` were dropped to reduce upkeep, and performance has dropped since. Whether to bring
them back is open: see "Decide whether to bring back patches 0002 to 0004" in
[PLAN.md](../../PLAN.md), step 2.

## `0001-qwen35-fastmtp-d2t`

sha256 `263aa8cd8e8d687d151c82be4a4fa943686372850d844012da99bc9bfffef874`. Derived from
[HauhauCS's patch](https://huggingface.co/HauhauCS/Qwen3.8-27B-Uncensored-HauhauCS-Aggressive-MTP-GGUF/resolve/main/HauhauCS-FastMTP-llama.cpp.patch),
refreshed locally, so it is no longer the publisher's bytes. Refreshed onto `v1.2.0` (2026-12-16): upstream
now carries the d2t trim itself (`src/models/qwen35.cpp` at v1.2.0, commit `04b24aa53`, PR #29143: the
`d2t` tensor, the `n_vocab_out` sizing and the `graph_mtp` scatter with `ggml_set_rows`, which takes I32
and I64 indices), so the patch no longer adds the trim. What remains is what upstream lacks: the
`load_tensors` entry check, the type and length checks, the `output.weight` assert and the `graph_mtp`
assert. Its `load_arch_tensors` d2t block replaces upstream's block and keeps the patch's log line,
now `QWEN35 MTP using d2t draft-vocab trim (n_vocab_out = ...)`. Its load condition is the patch's own
`(nf.trunk & TENSOR_NOT_REQUIRED)`; upstream's is `ml.load_mtp && nf.trunk != 0`.
Upstream's `qwen35moe.cpp` is untouched by this patch. Earlier, onto `v1.1.1` (2026-12-04):
the `load_arch_tensors` hunk moved, upstream wrapped the `output` load in `if (has_lm_head())`
and dropped the `*_s` scale arguments; the patch's `n_vocab_out` and its `d2t` assert now sit
inside that block. The d2t code is unchanged, the load-time checks and I32 included. Upstream
still has no `d2t` in `qwen35.cpp` at v1.1.1 (`git grep -l d2t v1.1.1 -- src/` lists other files, not that one). Earlier, onto `v1.1.0`
(2026-11-26): the `models.h` hunk moved.

**What it does.** A FastMTP sidecar is an MTP-only GGUF whose head covers fewer rows than the
target's vocabulary, plus a `d2t` tensor mapping them onto target token ids. Stock `qwen35.cpp`
refuses it at load (`expected 5120, 248320, got 5120, 32768`). The patch sizes the head from `d2t`
and scatters the draft logits back onto the full vocabulary. Only a file that carries `d2t` takes
the new path.

**Drop it** when upstream's `qwen35.cpp` checks the d2t entries at load (the range and the type), or when
the checks are judged not needed. Until then the trim alone is already upstream, and deleting the patch
drops the checks, which the publisher's version also lacks.

**Keep when refreshing:**

- The load-time checks, which the publisher's version lacks. `ggml_set_rows` writes wherever an
  index points, so a `d2t` of the wrong type, of the wrong length or with an entry outside
  `[0, n_vocab)` is refused.
- I32 accepted alongside I64. `dflash.cpp` and `eagle3.cpp` assert I64, but the FastMTP sidecar
  ships I32, so restoring that assert rejects the one file this patch exists for.

**Using it.** A preset with `model-draft = <...FastMTP-32K.gguf>`, `spec-type = draft-mtp` and
`spec-draft-n-max = 3`, the depth the publisher qualified. `device-draft` and `n-gpu-layers-draft`
apply to a separate draft file: pin the sidecar to the model's device.

**Confirming it is live.** At `-lv 4` the loader logs `QWEN35 MTP using d2t draft-vocab trim`.
Without the patch the load fails, so a server that starts with the sidecar is already evidence.


## `0005-qwen35-mtp-graph-realloc-pr31415`

sha256 `9345730ea1f76a5eaaf433f441d9cfe902a5bbd91b6c1982a0e2bba1c633fe4b`. Applies as is on `v1.2.0`
(2026-12-16): the `if (ubatch.token)` input choice is still in `qwen35.cpp` (line 561 at v1.2.0),
and PR #31415 (commit `dc704b74`) is not in the clone.
[PR #31415](https://github.com/ggml-org/llama.cpp/pull/31415) (commit `dc704b74`), 3-way
refreshed onto the bundled tag (hence its local `From` hash): upstream moved the `graph_mtp`
constructor and the `inp->h` line around it, the fix itself is the PR's. Fixes our issue
[#31302](https://github.com/ggml-org/llama.cpp/issues/31302). Applies after `0001`.

**What it does.** `graph_mtp` chose its input with an `if` on `ubatch.token`, so tokens and image
rows built two different graphs. After the first image the draft context switches between them on
every draft cycle and the scheduler re-reserves twice per cycle, for the rest of the server's life.
The patch builds both inputs and picks one with `ggml_build_forward_select`.

**Measured** (2x R9700, Swift-1.5-Qwen3.8-27B Q8_0, 2026-10-30). Draft reallocations over text
requests, an image and more text: 0 / 38 / 267 without the patch, 0 with it. Decode, response text
and draft acceptance unchanged: it removes the churn and brings no speed at this length.

**Confirming it is live.** At `-lv 4`, an image request followed by a text request logs no
`sched_graph_realloc` line with a two-digit node count.

**Drop it** when the bundled release contains #31415. If the PR changes first, download it again.

## `0006-qwen4exp-mtp-graph-realloc`

sha256 `b411f05246ae67544d87ab5d1fbff25debf579c21de0ec80252cb88deb4fb4b5`. Our port of `0005` to
`src/models/qwen4exp.cpp`, with the same defect and the same fix. Applies as is on `v1.2.0`
(2026-12-16): `qwen4exp.cpp` still picks the input with `if (ubatch.token)` (line 622 at v1.2.0).

**Measured** (2x R9700, Swift-Qwen3.8-Flash-Next IQ3_S, 2026-11-01). Draft reallocations over 2
text requests, an image and 3 more: 0 / 0 / 408 / 336 / 338 / 332 without the patch, 0 with it.
Decode, response text and draft acceptance unchanged. Only the path with the embedding in RAM ran:
the `ggml_dup` branch (`token_embd` on a GPU) is untested here.

**Confirming it is live.** At `-lv 4`, an image request followed by a text request logs no
`sched_graph_realloc` line after the load.

**Drop it** when the bundled release fixes `qwen4exp`. Merging #31415 as it stands does not.

## `0007-hf-oauth-token`

sha256 `0b68f9950ba13424bfddbd00393bbc63ebe1ffe941bce6e90c3784d0aba9b728`. Applies after `0006`. Applies as is on
`v1.2.0` (2026-12-16): `is_valid_hf_token` in `common/hf-cache.cpp` is still the classic-only rule (line 144 at
v1.2.0). Our patch, not published.

**What it does.** `is_valid_hf_token` in `common/hf-cache.cpp` accepts the classic token only: `hf_`
and alphanumerics, 37 to 256 bytes. The patch adds an OAuth access token from the device flow:
`hf_oauth_` and one or more of `[A-Za-z0-9._-]`, at most 8192 bytes in all, the limit the manager
judges a stored record by. Anything else is refused as before, including a control character, a
space, `/`, `;`, `"` and a NUL byte. The classic rule is unchanged.

**Why.** Without it the engine drops a `hf_oauth_` token with `invalid token, authentication
disabled` and sends the listing (`/refs`, the tree) anonymously, so a gated repository is refused.
The token reaches the engine through `HF_TOKEN` (`run-instance`, M5g).

**Status.** On main since 80775c91 (M5f), in llama.cpp 1.1.0+pai4, installed on this Linux node on 2026-12-03.
The check below was run then with the installed llama-server against a local stub endpoint; the real
Hugging Face was never used.

**Confirming it is live.** Point `MODEL_ENDPOINT` at a local stub that answers
`GET /api/models/<repo>/refs` and records the `Authorization` header, then run a `-hf <repo>` start
with `HF_TOKEN=hf_oauth_...`. The stub must see `Authorization: Bearer hf_oauth_...` and the engine's
log must show no `invalid token` warning. Without the patch the stub sees no `Authorization` header.
A bad token is never logged: the warning names no value.

**Drop it** when upstream's `is_valid_hf_token` accepts OAuth tokens.

## `0008-hip-staged-upload-multirow-pr35322`

sha256 `4d2d67049dcae006c094fe48717e8197be5334a80702693a21ca654f057d1b71`. [PR #35322](https://github.com/ggml-org/llama.cpp/pull/35322)
as its `.diff`, verbatim; applies as is on `v1.2.0` (2026-12-20). It replaces our own
`0008-hip-staged-upload-single-row` (kept out of the tree at
`/tmp/opencode/0008-backup.patch` while testing, then deleted), which routed multi-row 2D
uploads around the staged path entirely.

**What it does.** Upstream PR #33482 (commit `7c51d8cd0`, "HIP: staged uploads for mmapped
weights") copies a 2D upload through `memcpy_host_to_device_staged`: one host function and one
copy per row chunk. Under split-mode tensor the weights are 2D copies with very many small
rows, so the load issues tens of thousands of host functions and never finishes; the hang is
reported upstream as https://github.com/ggml-org/llama.cpp/issues/34919. PR #35322 keeps the
staged path but packs the small rows into chunks of at most `staged_memcpy_chunk_size`
(~1 MiB), so a tensor-split load issues a few hundred host functions instead of tens of
thousands.

**Measured** (2x R9700, this node, 2026-12-20): instance `e3c2f44b`,
Swift-Qwen4-35B-A3B-Q8_K_XL (2 split GGUFs), `--split-mode tensor --tensor-split 1,1
--load-mode none`, 42/42 layers offloaded: the model loaded and listened in about 10.7 s
(journal 20:10:28 to 20:10:38), the same as the pre-#33482 baseline, and served requests.
Without any fix the load never finished (the issue).

**Confirming it is live.** A load under split-mode tensor on HIP finishes in seconds, and a
`gdb` backtrace of `llama-server` no longer shows `memcpy_host_to_device_staged` spinning
under `load_all_data`.

**Drop it** at the first bundled release that contains #35322 (merged upstream 2026-12-22, after v1.2.0).

## `next/0009-nemochonk-graph-realloc`

sha256 `ab69cdb950d4f6007feb75d0b31656473792bf96ec2fd01378bb66b1ceffbf27`. Our patch, not published. Applies
after `0008` on `b13550`. **It does not apply to `v1.2.0`**, which has no `src/models/nemochonk.cpp`, and a build
stops on a patch that does not apply: so it waits in `next/`, which the build does not read, and moves up here at
the first bundled release that has `nemochonk`. `0006` needs `git apply -C1` on `b13550`.

**What it does.** A graph with another node count than the planned one replaces the reserved plan with one
sized for the current ubatch, and each later growth plans again. Two things changed the count:

- `build_indexer_mask` built no mask up to `indexer.top_k` cells. It now always builds it, keeping
  `min(top_k, cells)` of them.
- The MTP draft took its state from the target's device rows (catch-up decodes) or from the host (draft
  decodes), one node apart. It now builds both and selects one, and does the same for the token or embedding
  input. In `llama-graph.cpp` only `nemochonk` asks for this; other architectures build what they built.

**Measured** (CPU only, a tiny random model with the real layer layout, `draft-mtp` with 2 drafts, partial
rejections, ubatches of 1 to 512, embedding inputs, a context crossing 2048 cells; the device rows enabled by
a test-only change, the CPU having no events). After the reserves, re-plans in both contexts: hundreds without
the patch, 0 with it. Target logits and draft tokens with their probabilities: bit-identical.

**Measured on the real model** (2026-12-23: NemoChonk-Nano-95B-A7B with its MTP draft on llama.cpp `b13550`,
two R9700, only `libllama` replaced; two passes without the patch and two with it; not a bench.db campaign):

| | Without | With |
| --- | --- | --- |
| Answers to the 51 requests, token by token (images: text) | | the same |
| `sched_graph_realloc` lines a pass | 2014 | 0 |
| Prefill, 98.8k-token prompt (t/s) | 1070-1096 | 1603 |
| Decode, long answers (t/s) | 69.5-69.8 | 65.0-65.3 |
| Decode, short answers (t/s) | 86.5-87.9 | 82.2-82.5 |
| Decode after the 98.8k prompt (t/s) | 61.4 | 59.7-59.8 |
| Decode, image requests (t/s) | 95.8-95.9 | 89.5-90.0 |
| VRAM used at the end, second card (MiB; the first unchanged) | 31374-31433 | 31316-31345 |

**Variant C2, not this file** (same day, model and terms; two passes a build, raw results outside the repo).
It always builds the indexer's mask but does not compute the indexer up to 2048 cells, and a never computed
`ggml_get_rows` keeps each GPU's mask copy alive. Against the installed build: the same tokens and draft counts
on 57 of 57 requests, 0 re-plans against 2064 a pass, no new warning, free VRAM within 7 MiB. Prefill at 98.8k
tokens 1590-1610 t/s against 1070-1098, first token after 61-62 s against 90-92. Decode slower, outside the
spread (t/s):

| Decode | Installed | C2 |
| --- | --- | --- |
| Below 2048 cells | 115.5-118.2 | 113.2-113.5 |
| Growing conversation | 136.0-136.3 | 132.0-132.1 |
| Long answers | 69.7-69.8 | 66.6 |
| Short answers | 87.3-87.8 | 83.6-83.7 |
| Image requests | 94.3-95.7 | 91.4-91.5 |
| At 98.8k, then follow-ups | 61.3, 69.2-70.1 | 59.6, 68.5-68.7 |

An earlier variant C was wrong on GPUs (it freed the mask's copy before its last reader): do not use it.

**Not in use.** Decode was slower both times: this file was taken off the node again, and C2 was not installed
(the rule: only if nothing gets worse).

**Not known.** Why decode is slower, and which of this file's two changes costs it and which gives the prefill.

**Confirming it is live.** After the load, requests from an empty context past 2048 tokens log no
`sched_graph_realloc` line. That line is silent when the backend assignments changed, so also compare the splits.

**Drop it** when the bundled release's `nemochonk` keeps one topology in both places.
