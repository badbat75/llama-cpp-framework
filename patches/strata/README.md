# Patches applied to Strata

Our own changes to the Strata release the framework builds, applied in file-name order. Not offered upstream.
A patch that no longer applies must stop `xtask build strata`: refresh it for the new tag, or delete it,
and update its sha256 here.

| Patch | For | Upstream |
| --- | --- | --- |
| `0001-speeds-line` | Logs each request's speed figures, for the framework's observer | No equivalent |

## `0001-speeds-line`

sha256 `c6f7de5d445f4a722c009ff0b6879781299f0e8fb4bf1af08ecbb5bd9d239e66`, made on `v0.2.44` (2026-12-25), on
`terminal/serve/server.py` alone. Refreshed from `v0.2.41`: one context line had changed upstream, our lines are
the same. On `v0.2.44` it was applied and the file parsed, no request run yet.

**Why.** Strata's own log lines cannot give a history of speeds: the `done:` line has no prompt time or
prompt tokens and a rounded speed, and the progress lines do not name their request. The server holds the
exact figures at that point.

**What.** Lines `[strata] speeds <json>` on the server's output, numbers, ids and `finish` only, no text of
a request or an answer; what clients receive does not change.

- `{"event": "start"}`, once, when the server starts.
- `{"event": "progress", "id", "prompt_read", "generated"}`, beside each progress line. `prompt_read` is
  `null` until the engine has reported this request's position; after a read that gave way to a shorter
  request it can be lower than before.
- `{"event": "end", "id", "finish", "prompt_n", "prompt_ms", "cache_n", "predicted_n", "predicted_ms"}`,
  beside the `done:` line: the values of the `timings` the client gets, `null` where there is none.

`finish` is `error` for a request an exception ended (`disconnect` when the client left).

A request that ends while still queued, or times out waiting for its turn after admission, has no `end` line,
nor has the raw `/completion` of `hy4-flash`
(`/v1/completions` has its lines). With MCP tools each round prints its own lines, while the client
gets the `timings` of the last round only.

**Drop it** when an upstream release logs these figures per request, or the framework reads them another way.
