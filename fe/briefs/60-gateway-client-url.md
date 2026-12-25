# Brief 60: Settings > Gateway shows the client base URL, with Copy (step 13f, slice CU)

The second follow-up of brief 58 section 7, in the user's order (2026-12-10). The Gateway page
(`fe/src/SettingsGateway.tsx`, `#/settings/gateway`) shows the gateway's listen address
(`127.0.0.1:23600`, `0.0.0.0:23600`), which is not what a user types into an OpenAI-compatible client:
the client asks for a base URL, `http://<host>:<port>/v1`. This slice adds that URL to the page's
facts, with a Copy button, so the task "connect a client" is: Gateway in the nav, Copy (2 clicks from
the Overview; 3 at 320 px through the menu), then a key made with the command the page already shows.

Grounded in:
- `GET /api/settings` (`crates/bff/README.md`, the routes table): `settings["gateway.listen"]` is
  `{value, effective, reason, default}`; the manager writes `effective` as a Rust `SocketAddr`
  (`crates/manager/src/manager/service.rs` `listen_row`: `a.to_string()`), so it is `a.b.c.d:port` or
  `[v6]:port`, a zone id written `%<scope>` inside the brackets, and `null` with a `reason` when the
  file's value is refused, and `null` with no reason when the gateway is not installed.
- The gateway's routes are under `/v1` (`crates/gateway/src/router.rs`: `/v1/models`,
  `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`, `/v1/rerank`), so
  `/v1` is the base a client appends its paths to.
- The url rule of brief 57 (`fe/src/SettingsNetwork.tsx` `movedUrl`, the bff's `node.rs`
  `moved_url`) and the instance page's address (`fe/src/instanceAddress.ts` `addressOf`): the
  wildcard is shown as the host the browser used. Where this brief differs on purpose: CU.2.
- The copy pattern already in the web UI, twice: the instance page's Copy address
  (`fe/src/InstancePage.tsx` `AddressLine`) and the Hugging Face code's Copy code
  (`fe/src/HfAccount.tsx`): a 40 px `.ot-add` icon button with the `copy` icon and a visually hidden
  name, then an always-present `p[role="status"]`. The Hugging Face one selects the value when the
  clipboard fails; this brief takes that one. `fe/DESIGN.md` 5.2 gains it as **Copy a value**.
- `pai` has no client URL to show: nothing to agree with in `crates/config/` or `cli.toml`.

No new API: the arrival read already carries `effective`, and the page's host is `location.hostname`.

## 1. Decisions

1. **The URL is a row of the facts list, after Address.** It is derived from the address, so it sits
   right under it, and the exposure lines that follow the list (loopback only, or reachable over
   plain HTTP) now read as notes on the URL too. A block of its own above the list would repeat the
   address twice in different shapes (preference).
2. **Label "Client base URL".** "Base URL" is the word the clients use for this field (the OpenAI
   SDKs' `base_url`, "API Base URL" in most chat apps); "Client" says who it is for, so it does not
   read as a second Address (preference; brief 58 section 7 sketched "Client URL").
3. **Plain text, not a link.** Opened in a browser, `/v1` answers no page (the routes are below it,
   each needing a key: `crates/README.md` "The gateway"), so a link would lead nowhere useful. The URL
   is `.mono` text the user can also select by hand.
4. **Shown whatever the Switch says.** The URL does not change when the gateway starts, and a user
   sets up the client before or after turning it on; the state beside the Switch already says
   whether it runs. Brief 58 GS.9 shows the exposure lines the same way.
5. **The reused copy pattern, icon-only.** Two pages already copy a value with the 40 px icon button
   and a hidden name; a third shape would make the user learn one more. 2.5.3 does not apply to a
   control with no visible text label.
6. **Without a clipboard, select the URL.** The web UI is plain HTTP on a LAN address, where
   `navigator.clipboard` is missing (the Clipboard API is
   [secure-context only](https://developer.mozilla.org/en-US/docs/Web/API/Clipboard/writeText);
   `http://127.0.0.1` and `localhost` count as secure,
   [W3C Secure Contexts](https://www.w3.org/TR/secure-contexts/#is-origin-trustworthy)), and
   `writeText` may also reject (`NotAllowedError`, same MDN page). Then the page selects the URL's
   text and says so, the focus staying on the button, so Ctrl+C (Cmd+C) copies the selection. No
   `document.execCommand('copy')` fallback:
   [deprecated](https://developer.mozilla.org/en-US/docs/Web/API/Document/execCommand).

## 2. What the user sees

```
Source            This node's manager
Address           0.0.0.0:23600
                  Change on Network
Client base URL   http://node.lan:23600/v1  [copy]          (third dt, its dd)
                  Copied.                                   (p[role=status], empty until a copy)
Reachable from other machines, over plain HTTP: ...         (unchanged)
Each client needs a key, made on the server with: pai key create <name>
```

At 320 px (one column): the label on its line, then the URL with the button beside it, or under it
when the URL is too long, the URL breaking anywhere rather than scrolling.

## 3. Strings (`fe/src/strings/en_US.json`)

Reused: `page-copied` "Copied." (the success status, the same word as Copy this page).

New (no em-dash):

| Key | English |
| --- | --- |
| `settings-gateway-client-url` | Client base URL |
| `settings-gateway-client-url-copy` | Copy client base URL |
| `settings-gateway-client-url-selected` | Not copied: the URL is selected, copy it from there. |

`http://`, the port and `/v1` are not language: the URL is built in code from the address.

## 4. Acceptance criteria (prefix `60 CU.`; no test in `fe/src` uses it today)

Ids: the URL `span#settings-gateway-client-url`, the button `button#settings-gateway-client-url-copy`,
the status `p#settings-gateway-client-url-status`.

**CU.1 The row.** On the installed page with a URL (CU.2, CU.3), `dl.assets` holds three `dt` in this
order: `settings-source`, `settings-address`, `settings-gateway-client-url`; the third `dt` is
followed by one `dd` that holds, in order, a `div.field-control` with `span.mono#settings-gateway-client-url`
(the URL as text, no link) and the button, then `p#settings-gateway-client-url-status`
(`role="status"`, in the DOM and empty until a copy). Nothing else on the page moves: the Address row's
two `dd`, the notes and the keys line stay as brief 58 GS.1 and GS.9 set them.
([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships))

**CU.2 The host.** The URL is `http://<host>:<port>/v1`, `<port>` the port of `effective`, `<host>`:
- the wildcard (`0.0.0.0` or `[::]`): `location.hostname` as the browser gives it (an IPv6 page host
  already has its brackets, `new URL('http://[::1]:1/').hostname` is `[::1]`), because the gateway
  then listens on every interface of the machine that served this page, so the name the browser used
  to reach that machine is the one most likely to reach the gateway from where the user sits;
- any other IP, loopback included, is written as it is: `127.0.0.1`, `[::1]`, `192.168.1.5`. A
  specific loopback such as `127.0.0.2` stays itself (a socket bound to it does not answer on
  `127.0.0.1`); this is where the page differs from brief 57's `movedUrl`, which maps every loopback
  to `127.0.0.1` (see section 6).
Fixtures (page host, `effective`, URL): `10.0.0.9`, `127.0.0.1:23600`, `http://127.0.0.1:23600/v1`;
`10.0.0.9`, `[::1]:23600`, `http://[::1]:23600/v1`; `node.lan`, `0.0.0.0:23600`,
`http://node.lan:23600/v1`; `node.lan`, `[::]:23600`, `http://node.lan:23600/v1`; `[fd00::5]`,
`0.0.0.0:23600`, `http://[fd00::5]:23600/v1`; `node.lan`, `192.168.1.5:23650`,
`http://192.168.1.5:23650/v1`; `node.lan`, `127.0.0.2:23600`, `http://127.0.0.2:23600/v1`.

**CU.3 When there is no URL.** No third `dt`, no button, no status line (the list as brief 58 GS.1)
when: the gateway is not installed (NS3b.9's view, unchanged, also after a poll or a 422 renders it:
59 GL.9, 58 GS.8); `effective` is `null` (a refused value: the Notice already says why); `effective`
is not `a.b.c.d:port` or `[v6]:port`; or its host carries a zone id (`[fe80::1%2]:23600`: a browser
URL cannot hold one, `new URL` refuses it). The URL is the saved address's as the page last read it: the
arrival read, then the read after each save (user, 2026-12-25); the poll of brief 59 does not change it.

**CU.4 The button.** `button#settings-gateway-client-url-copy`, `type="button"`, class `ot-add`, the
`copy` icon (`aria-hidden`) and a `span.visually-hidden` with `settings-gateway-client-url-copy`, so
its name is "Copy client base URL". It is never disabled: copying works whatever the gateway's state
and whether an action of the page runs. Tab order after the nav: the Switch, "Change on Network",
this button. ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
[2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum): 40 by 40 px)

**CU.5 A copy that lands.** A click, Enter or Space calls `navigator.clipboard.writeText` once with
exactly the URL shown (no space, no newline); when it resolves, the status reads `page-copied`. The
focus stays on the button; nothing else on the page changes and no request is sent.
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages))

**CU.6 No clipboard, or a refusal.** When `navigator.clipboard` is undefined, or `writeText` rejects,
the document's selection becomes exactly the URL span's contents (`getSelection().toString()` equals
the URL), the status reads `settings-gateway-client-url-selected`, and the focus stays on the button.
No `execCommand`. ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
[3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion))

**CU.7 Pressed again.** Each press first empties the status in its own render, then writes the
outcome, so a second press with the same outcome is announced again (as Copy this page, 17 U17f.6).
An answer that arrives after a later press, or after the page left, sets nothing.

**CU.8 The screen reader.** On the button: "Copy client base URL, button". The status speaks the
outcome once; the URL span is not a live region. The `dt`/`dd` pair gives the URL its label when read
in the list.

**CU.9 Layout.**
- At 1280 px (two columns from 45em): the URL's text line, the button's centre and the `dt` text's
  first line share a centre within 1 px. The 40 px button makes the `dd` taller than one text line,
  so the `dt` needs its first line lowered by `(2.5rem - 1lh) / 2`; suggested:
  `.assets dt:has(+ dd .ot-add) { padding-top: calc((2.5rem - 1lh) / 2) }` inside the 45em block
  (padding, not a size, so `HearthTokens.test.ts` H1a.12 is unchanged). The designer measures it in
  the review.
- The button sits `--space-3` after the URL (`.field-control`'s gap) and keeps `margin-top: 0`
  (`.field-control > .ot-add`, already in the sheet).
- The URL span has `min-width: 0` and `overflow-wrap: anywhere`, never `white-space: nowrap` (brief
  58's review: nowrap failed 1.4.10 at 320 px and 200 % text). With
  `http://[2001:db8:1234:5678:9abc:def0:1234:5678]:23600/v1` at 320 px, at 100 % and at 200 % text,
  nothing scrolls sideways and the button stays inside the viewport.
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text))
- The empty status adds no height; with text it sits under the URL line in the `dd`, `--space-1`
  below it.
- The focus ring of 5.1 on the button is not hidden by anything (2.4.11).

**CU.10 Forced colours.** The button keeps its border and icon as the other `.ot-add` buttons do; no
new rule. ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast))

### The UX check (`fe/ux/stub.py`, `fe/ux/check.js`)

Stub: a new `STATE["settings"]` mode `gwv6long`: the gateway installed, off, `gateway.listen`
`{value: "[2001:db8:1234:5678:9abc:def0:1234:5678]:23600", effective: the same, reason: null}`.

States, each in the three browsers at 1280 and 320 px, light and dark (axe, no sideways scroll):
1. `settings-gateway` (changed): `main dt` count 3; `#settings-gateway-client-url` text
   `http://127.0.0.1:23600/v1`; `#settings-gateway-client-url-copy` count 1.
2. `settings-gateway-active` (changed): `#settings-gateway-client-url` text
   `http://127.0.0.1:23600/v1` (the wildcard `0.0.0.0` shown as the page's host: the check serves on
   127.0.0.1).
3. `settings-gateway-client-url-long` (new): `settings=gwv6long`; the URL span holds the long URL;
   no sideways scroll at 320 px is the point of the state.
4. `settings-gateway-client-url-copy` (new): `settings=ok`; click the button; wait for
   `#settings-gateway-client-url-status` not empty (either `page-copied` or
   `settings-gateway-client-url-selected`: headless clipboard permission differs by engine); probe the
   focus on the button.
5. `settings-gateway-no-gateway` (unchanged): asserts `#settings-gateway-client-url` absent.

A probe `gateway-client-url-row` beside `gateway-switch-row`, if the check's probes allow it: the
three centres of CU.9 within 1 px at 1280 px.

Tests that change: `SettingsGatewaySwitch58.test.tsx` "58 GS.1: the dl keeps Source and Address
only" (its fixture `10.1.2.3:23600` now has a third `dt` and four `dd`), and any test in
`SettingsSystemGateway36b.test.tsx` that counts the gateway list's rows; check.js `settings-gateway`
(`main dt` count 2 becomes 3). Code: `SettingsGateway.tsx`, `index.css` (the `dt` padding, the URL
span), `en_US.json`, `fe/ux/stub.py`, `fe/ux/check.js`. Suggested: the URL rule as a small exported
function (`clientUrl(effective, pageHost): string | null`) tested on CU.2's and CU.3's fixtures.

## 5. Out of scope

The keys on the page (brief 58 section 7, proposal 3; the keys line keeps pointing to the shell); a
link that opens the gateway; a URL per model or a sample `curl`; refactoring the instance page's and
the Hugging Face code's copy into one component (they keep their own; a later tidy-up may join the
three); HTTPS; Windows (no gateway package until GW8: NS3b.9's view, no URL).

## 6. Notes for the coordinator

- **A page opened through an SSH tunnel on 127.0.0.1** with the gateway on the wildcard shows
  `http://127.0.0.1:<port>/v1`, which the tunnel does not forward. The page cannot tell a tunnel from
  a browser on the server itself; brief 57's url has the same limit. Accepted, not fixed.
- **Brief 57's `movedUrl` (fe) and `moved_url` (bff) map every loopback host to `127.0.0.1`**, so a
  web UI moved to `127.0.0.2:23601` is offered at `http://127.0.0.1:23601/`, which does not answer.
  Rare; a one-line fix in both (write a specific loopback as itself, as CU.2 does). Proposed as a
  separate slice, not this one.
