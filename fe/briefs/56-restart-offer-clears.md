# Brief 56: the restart offer clears as its instances restart

User (2026-12-09, translated): "whenever the server has to be restarted for any reason, once Restart has
been clicked, that panel should go away."

Today a write whose answer names running instances leaves its "restart to apply" sentence and the
Restart offer (`fe/src/RestartOffer.tsx`, brief 16 17d and its "17d check"): one secondary "Restart
`<name>`" button per instance. After a successful click the button stays, enabled, under
`restart-offer-sent`, and the offer and the sentence go only at the surface's next edit or write. This
brief makes each button go once its restart is sent, and the offer and the sentence go once every
instance it listed has restarted. The user's decisions (2026-12-09, through the coordinator) add the
instance page's own two "restart it to apply" lines, which clear once that instance's restart is sent
(section 2b), and keep brief 16 decision 8 (no "Restart all"). Criteria are numbered `56 RO.n` (the prefix is free in `fe/src` and
`fe/briefs`).

## 0. What exists (read on main at 3eb4b032, working tree)

- The offer is rendered in five places, each with its own "restart" sentence:
  - the server profile page's Save bar (`ServerForm.tsx` 1331), sentence `save-saved-restart-ids`
    "Saved: restart {0} to apply." (`SaveBar.tsx` 56);
  - the model profile page's Save bar (`ModelProfilePage.tsx` 2753), same sentence;
  - the model profile page's rename (`ModelProfilePage.tsx` 715), sentence
    `model-profile-name-saved-restart` "Name saved: {0}. Restart {1} to serve it under the new name."
    (the pencil's outcome, 627);
  - the instance profile entry page's Save bar (`InstanceProfileModelEntry.tsx` 1662), same sentence as
    the Save bars;
  - the instance profile page's two sections, the server profile switch (831) and the model list's add
    and remove (1352): their status lines (`instance-profile-server-switched`,
    `instance-profile-model-added`, ...) say what changed and carry **no** restart words.
- `NewModelProfile.tsx` shows no offer (a new profile lands in the pool, in no launch): only a comment
  names `RestartOffer.tsx`. Nothing to change there.
- The restart is `POST /api/instances/{id}/restart` through `sendAction` (`run.ts`): `ok` on 204;
  otherwise `signed-out` (401), `revoked` (403 `session-not-administrator`), `client-timeout` (504),
  a refusal such as 409 `instance-no-model-profiles` `[id]`, 502/503; each failure's words are
  `failureText` (`crates/bff/README.md`, brief 16 17d.2, 17d.2a).
- Precedent: brief 01 44a already ends the legacy `save-saved-restart` when a run action settles, the
  line going **empty** rather than to "Saved." so a screen reader hears only the run's outcome (a live
  region announces additions and text changes, not removals: `aria-relevant` default
  `additions text`, [WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/#aria-relevant)).
- The instance page (`InstancePage.tsx`) shows no offer (17d.6a: its head has Start, Stop and Restart,
  with the run status line and alert). Two of its sections end a write with a restart line in their own
  `role="status"` paragraph: `InstanceProfileSection.tsx` 205, `instance-profile-switched-restart`
  "This instance now uses the instance profile {0}: restart it to apply.", and `InstanceAddress.tsx`
  228, `instance-address-saved-restart` "Saved: restart it to listen on {0}:{1}." (status line at
  318). Today neither changes when the head's Restart is clicked. The page counts its run actions
  (`runs`, `InstancePage.tsx` 150, 281 to 286: `started` when a click sends, `settled` when a read
  shows the outcome), already handed to `ServerForm` for 44a; the two sections do not get it.
- `pai` has no restart offer: `pai server restart` is a command of its own. Nothing to agree with.

## 1. Decisions

1. **A sent restart is done with: its button goes.** The restart's outcome (the instance coming back)
   is told on the instance's page and the Overview tile, not by the offer (17d: "its page shows when
   it is running again"). A button left enabled invites a second restart of an instance already
   restarting.
2. **The sentence follows the buttons.** It names only the instances still to restart, and goes empty
   when none is left (44a's rule, for the same reason).
3. **One line stays where the offer was**: who is restarting, so the user who looks away and back sees
   what happened. It is plain text, no box, no button: the "panel" the user means is gone. It goes at
   the surface's next edit or write, as the offer does today (user, 2026-12-09). Preferred over a line that fades after
   a few seconds: a timed removal would be missed by a slow reader and needs a pause control past 5 s
   anyway ([2.2.1](https://www.w3.org/TR/WCAG22/#timing-adjustable)) (preference).
4. **Failures keep today's behaviour**: the button stays, the sentence stays, the alert says why.
5. **On the instance page, a sent Restart, Stop or Start ends "restart it to apply"** (user: Restart;
   Stop and Start added as a preference). Each makes the line untrue: after a Restart or a Start the
   instance runs the new settings, after a Stop its next start will. "Sent" is the 2xx of the click, not
   the read that shows the outcome (user: "once Restart has been clicked"), so the line goes as the head
   says `run-restarting`; this differs on purpose from 44a, which waits for the action to settle.

## 2. Criteria

**56 RO.1 One button goes.** A restart answered `ok` removes that instance's button from the offer; the
other buttons keep their order and are enabled again (they are `aria-disabled` only while a restart is
in flight, 17d.2). The instance list is read again as today (`onChanged`).

**56 RO.2 The sentence shrinks.** In the same render, the surface's restart sentence names only the
instances whose buttons remain, joined as today (`, `): "Saved: restart B to apply." after A of
"Saved: restart A, B to apply."; the rename's "Name saved: X. Restart B to serve it under the new
name." likewise. The instance profile page's section status lines are unchanged (they carry no restart
words).

**56 RO.3 The last button goes, with the offer.** When the last remaining button's restart answers `ok`:
- the offer's buttons, its status line's text and any alert of it are gone;
- the restart sentence is **empty** (the Save bar's status shows what a clean form shows, as 44a; the
  rename's outcome is empty: the heading already shows the new name);
- one paragraph stays where the offer was, `restart-offer-sent` "{0} is restarting: its page shows when
  it is running again." when the offer restarted one instance, `restart-offer-sent-many` (new) "{0} are
  restarting: their pages show when they are running again." when it restarted several, `{0}` the
  instances restarted from this offer, in the offer's order, joined with `, `, each by display name
  (17d.1a).

**56 RO.4 What stays.** The Settings not applied Notice and its rows (`NotConvergedBar`,
`NotConvergedRows`, brief 30) stay as they were until the surface's next edit or write: a restart does
not make an instance's settings fit. The Save bar stays where it is, Save `aria-disabled` while clean.
On the instance profile page the section's status line and its text stay.

**56 RO.5 Edit and undo, before and after the last restart** (coordinator's ruling, 2026-12-10).
- Before the last restart, whether no instance or some have restarted yet (one rule for both,
  coordinator's ruling after the review): an edit hides the offer and the sentence; an undo back to
  the saved values brings back the remaining buttons and the shrunk sentence (every button and the
  whole sentence when none has restarted), never a restarted instance's button or name. This replaces
  the 17d rule that an edit ends the offer for good.
- After the last restart: RO.3's paragraph goes at the surface's next edit or write, and an undo back to
  the saved values brings back neither the paragraph, the sentence nor the offer (44a: "a later undo
  of an edit does not bring it back").

**56 RO.6 Focus when the focused button goes**
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)). Only when the focus is on the
button that goes (it is, after a click or Enter/Space, unless the user moved it during the restart):
- buttons remain: the focus moves to the next remaining button in the offer's order, else the previous
  one;
- none remain: the focus moves to RO.3's paragraph, which has `tabindex="-1"` (focusable by script, not
  a Tab stop) and no live role.
If the focus is elsewhere, it is not moved. Nothing focused is ever removed without the focus going to
one of these (no fall to `body`). On the Save bar, the focused element stays within the sticky bar,
so it is not hidden by it.

**56 RO.7 What a screen reader hears**
([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)):
- while a restart is in flight, as today: the offer's `role="status"` line says `restart-offer-running`
  "Restarting {0}…";
- one of several restarted: the focus names the next button ("Restart B, button"); the offer's status
  line says `restart-offer-sent` for A; the sentence's change ("Saved: restart B to apply.") is
  announced as a text change of the bar's status;
- the last restarted: the offer's status line is removed (silent), the sentence empties (silent, 44a),
  and the focus on the paragraph reads it once. The paragraph is not a live region, so it is not read
  twice.

**56 RO.8 Failures keep today's behaviour.** A restart answered 401 (`signed-out`), 403 (`revoked`), 409
(`instance-no-model-profiles` or any refusal), 502, 503 or 504 (`client-timeout`): the button stays,
enabled, the sentence keeps every name, the offer's alert says `failureText` and its Sign in shows for
401 and 403 as today (17d review D1: after the dialog the focus returns to that button); a 504 reads
the instance list again (17d.2a). A later successful click of the same button then follows RO.1 to
RO.7. A click of another instance's Restart clears the alert when it is sent, whatever its answer, as today.

**56 RO.9 Several instances, order of clicks.** With "Restart A", "Restart B", "Restart C": B then A then C
each follow RO.1 and RO.2; the third success follows RO.3, its paragraph saying
`restart-offer-sent-many` with "A, B, C" (the offer's order, not the clicks'). With A refused and B
sent after: only B's button goes, the sentence names A, and B's click clears A's alert (RO.8 wins:
a click of another instance's Restart clears the previous alert, as today; coordinator's ruling,
2026-12-10).

**56 RO.10 Everywhere the offer is.** RO.1 to RO.9 hold on all five surfaces of section 0, so the
tests drive at least: a Save bar surface with two instances (`ServerForm`), the rename
(`ModelProfilePage`), and an instance profile section (`InstanceProfilePage`, no sentence). The other
two Save bars share the bar's code path; one test each that the last success empties the sentence.

**56 RO.11 Layout.** RO.3's paragraph uses the offer's status line styling (`.restart-offer-status`, no
new class or token); it wraps by the body's rules at 320 px and 200 % text, no sideways scroll
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). Inside a Save bar it is a row of the bar where the
offer was, so the bar shrinks back to its buttons plus one line.

**56 RO.12 Strings.** `fe/src/strings/en_US.json` gains exactly one key:

| Key | English |
| --- | --- |
| `restart-offer-sent-many` | `{0} are restarting: their pages show when they are running again.` |

No other text changes. The existing tests that pin a success leaving the button enabled under
`restart-offer-sent` (`RestartOffer17d.test.tsx`, `InstanceProfiles2.test.tsx`,
`InstanceProfiles3.test.tsx`) are amended to this brief; `fe/ux/check.js` 513 waits on an offer button
before any click and stays valid.

## 2b. The instance page's restart lines

**56 RO.13 Which lines.** `instance-profile-switched-restart` (the Instance profile section) and
`instance-address-saved-restart` (the Address section). Their other outcomes (`instance-profile-switched`,
`instance-address-saved`, `save-saved-unfit`) and the Notice rows under them (`NotConvergedRows`) are
not touched.

**56 RO.14 What ends them.** A Start, Stop or Restart of the page's head, **clicked after the line
appeared** and answered 2xx by `POST /api/instances/{id}/<action>`, empties that line in the same
render in which the head's status says the action is running (`run-restarting` and its siblings). A
click made before the line appeared (still in flight when the save answered) does not end it. Both
lines end on the same click when both show. Nothing replaces them: the section's status line is empty,
the section's link and fields already show the profile and the address now saved.

**56 RO.15 What keeps them.** A head action answered 401, 403, 409, 502, 503 or 504 keeps the line as
it is, beside the head's alert as today (decision 4). An edit of the Address fields followed by an undo
never brings an ended line back; the next write of that section sets its line afresh, as today. Leaving
the page drops the line, as today (the Overview's tile buttons are on another page and need no rule).

**56 RO.16 Focus and what a screen reader hears**
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The focus stays where it is (the head's
button, which is not removed): nothing focused goes, so nothing moves. The line's removal is silent
(`aria-relevant` default, section 0), so the only thing announced is the head's own run status
(`run-restarting` then its settled text), one voice for one action. No new string.

Tests: `InstanceProfiles5.test.tsx` pins the two lines today; the new cases go beside it (one per
line for RO.14, one failure for RO.15, one "click before the line" for RO.14).

## 3. Out of scope

- The instance page's head buttons and the Overview tiles' run buttons themselves: they show no offer
  and keep today's texts and behaviour; only section 2b's lines listen to the head.
- The legacy `save-saved-restart` ("restart llama-server", no ids): 44a covers it.
- Restarting for the user, or a "Restart all" button: decision 8 of brief 16 stands (user, 2026-12-09).

## 4. Proposed next (ranked, for a later slice)

1. **The paragraph's names as links** (user, 2026-12-09: a later item) to each instance's page (`InstanceLink`), so "its page shows when
   it is running again" is one click away (principle 7, at most 2 clicks).
