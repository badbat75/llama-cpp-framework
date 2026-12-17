# Brief 104: the six standing UX-check failures (PLAN step 38)

Criteria are numbered **38.n**. No em-dashes. Edit no page code: all six are a stale STATE or check, the pages are right.
Reproduced 2026-12-17 in Chromium (`UX_STATES=<names> UX_SHARDS=6 npm --prefix fe/ux run check`, `fe/dist` newer than
`fe/src`); the full log shows the same 32 lines per state in all three browsers. With the fixes below, a copy of
`check.js` ran the six states green in Chromium, Firefox and WebKit (0 failing, 1280 and 320 px, light and dark, both
text modes). Screenshots: `build/ux-review/104/*.png`.

Verdict per state:

| State | Page or check | Cause |
|---|---|---|
| `server-profile-devices` | check | `set` lacks `key=shown`; the stub default `key=withheld` makes the `default` server page show `server-load-failed` ("The server settings could not be read."), so no GPUs fieldset |
| `server-profile-devices-failed` | check | same |
| `server-profile-delete-disabled` | check | same (the Save bar never renders) |
| `ip-enabled-all-off` | check | heading is the instance PROFILE's name `default`; `DEFAULT_NAME` ("llama.cpp :9931") is the instance's label, which the page shows under "Used by" |
| `ip-enabled-table` | check | (a) at 320 px the "Off" word is `display: none` by design (brief 96.10, `index.css` 912), and `waitFor` wants it visible; (b) `count: 0` is not "none": `rendered()` (`check.js` 5889) reads `loc.nth(-1)`, which never exists, so it fails at 1280 px too |
| `instance-profile-placement-long` | check | the 4-line bound of 87.8 predates the Enabled column (brief 96); the page keeps brief 96.10's floor (first cell 122 px at 320 px, measured; floor 120) and the 59-character name takes 5 lines |

## Acceptance criteria

**38.1** The three server-profile states set `key=shown` (`fe/ux/check.js` 774, 792, 2262; the playbook pitfall: the stub
default `key=withheld` fails the page). `set` becomes `session=admin&key=shown&probe=node&devices=pick`,
`session=admin&key=shown&devicesfail=503` and `session=admin&key=shown&pool=long`. No page change.

**38.2** `ip-enabled-all-off` (3843): the heading marker is `text: 'default'` (the instance profile's id), not
`DEFAULT_NAME`. Nothing else changes. (4.1.2 is untouched: the heading is the page's name.)

**38.3** `ip-enabled-table` (3821), the Off marker: replace the `span:text-is("Off")` expect by
`main tbody tr[data-enabled="false"]` with `count: 1`, message "one switched-off row, the disabled entry (96.2; its Off
word is hidden below 480 px, 96.10)". The word itself stays pinned by `InstanceProfileEnabled96.test.tsx` (lines 244, 259).
The state has no per-width marker, so a marker visible at both widths is the only honest one; the word is not the
state's information below 480 px, the switch's role and knob are (1.4.1 is met by the knob and the role, brief 96.10).

**38.4** `ip-enabled-table`, the absent line: replace `count: 0` by `absent: true` (the verb `rendered()` provides, 5878),
same message. `count: 0` can never pass.

**38.5** `placementStacked` (`check.js` 8613): the name link's bound is `height / line > 5.5` (five lines), message
"the name link takes more than 5 lines at 320 px (87.8, 96.10)". The measured link is 127 px at a 26.35 px line (4.8
lines) in a 122 px cell. Brief 87.8's 4 lines assumed a 140 px cell; the Enabled column of brief 96 took 38 px of it, and 96.10
chose a 120 px floor on purpose. Keep the other probes of that function as they are.

**38.6** After 38.1 to 38.5 a full UX check (`UX_SHARDS=16`) reports none of these six states; the other 303 are not
touched. The tester has nothing to write: these are check edits, so the coder makes them (a failing run first is the
current `ux.log`).

## Advice beyond the brief (ranked, for a later slice)

1. **Stub: the `coder` instance profile points at a server profile `coder` that `GET /api/profiles/server` does not
   list**, so every coder page in the check shows "Some names could not be read" and an empty "Server profile in use"
   select. A real defect of the stub's data, not of the page, and it hides the real look (a named server profile, no
   error line above "Used by") in 320 px shots of the Configurations table. Fix: add `coder` (engine llama.cpp, a port,
   `instance: null`) to the stub's server list, or point coder's `server` at `fast`. Check the states that count server
   rows afterwards (`list=*` states).
2. **The Placement copy at 320 px puts each GPU id on its own line** (`CUDA0,` / `CUDA1,` ... in a 100 px column), so a
   six-GPU row is 12 lines tall and the Configurations table reads as a tall strip. Proposed: let the in-cell copy flow as
   one wrapping run (ids joined by ", ", wrapping at the commas), at most 3 lines, then "N more". Cheap, measurable
   (`placementStacked` can pin lines <= 3 at 320 px).
3. **Name column is the narrowest column at 320 px** (122 of 286 px) while Actions takes 104 px for two icons and Enabled
   60. Option: put the switch above the two icon buttons in the Actions cell, as 96.10 offered, giving the name about 60 px
   more. Preference, not a standard; measure before adopting.

Fe/DESIGN.md: no change (no new rule).
