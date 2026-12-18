# Brief 118: the restart offer's leftovers from brief 110 (PLAN.md step 34, 34f)

Two leftovers from the brief 110 review:
1. the restart offer's "is restarting" sentence should name each instance as a link to its page;
2. a new save during a running restart chain leaves the instances not yet sent with no button.

Criteria are `RC118.N` (no test in `fe/src` or `fe/ux` uses that prefix). **No new strings.**

## 0. What exists (read in the code)

- `fe/src/RestartOffer.tsx` is shared by:
  - the model profile page;
  - the server profile save (`serverSave.tsx`, used by the server profile and instance pages);
  - the Strata forms;
  - the configuration's entry page (`InstanceProfileModelEntry.tsx`, which alone passes `chain`).
- When every id has restarted, the offer leaves a paragraph `p.restart-offer-status` (`tabIndex=-1`, focused when
  the last focused button goes, 56 RO.3). It holds `restart-offer-sent`, "{0} is restarting: its page shows when it is
  running again.", or `restart-offer-sent-many`. `{0}` is the display names joined with `, ` (an id when the list
  lacks the name).
- While some ids are left, the live status line shows the same words for the one just sent. In a chain, the ended
  state keeps that status node, visually hidden (RR110.5).
- **The chain, and why the case happens.** The chain is an async loop inside `RestartOffer` (lines ~167 to 191). It
  stops at its next `await` once the component unmounts (`if (!mounted.current) return`). The entry page renders
  the offer only while `offer.ids` is not empty (~2850). A new Save calls `offer.answer([])` and `setChain([])` before
  its PUT (~2118), so:
  1. the offer unmounts;
  2. the loop stops after the restart in flight;
  3. the ids it had not sent yet are never sent.

  The new save's answer then draws a fresh offer from its own `running`. An instance the answer does not name (one
  stopped meanwhile, or the one whose restart was in flight and is not `active` at that moment) gets neither a
  restart nor a button. The bar's `instance-profile-entry-rename-not-restarted` sentence, the one that says which
  instance did not restart, is reset too (`setRenameDone(null)`).

  The same unmount happens on **Discard** (`offer.discarded()`) of an edit made during the chain, and when the user
  **leaves the page**.
- `fe/DESIGN.md` 5.2 Reason tip: "Buttons off because a write runs, or because there is nothing to save, have no
  reason line and get no tip." The bar already holds Save while a save runs, and while the rename question is open
  (`saveDisabled={asking !== null}`, ~2829).

## 1. The design (and why)

A rename's restart chain is the second half of one write the user approved with one OK (brief 110, user
2026-12-17: "it restarts together with the OK"). So:
- the page treats the chain as a write in progress, as it treats a save;
- the chain finishes whatever the page does next.

That is the smallest change: no new control, no new words, and no merge of two offers. A chain lasts one restart
request per instance, a few seconds each. Holding Save for that long costs the user nothing; it is how the bar
already behaves while a save runs.

## 2. Criteria

### Part A. The names are links (34f, item 1)

**RC118.1 Where.** In each visible `restart-offer-sent` or `restart-offer-sent-many` text of the offer, each instance
name is a link `a` to that instance's page, `#/instances/<id>`, with the display name (else the id) as its text.
That covers the ended paragraph `p.restart-offer-status`, and the visible status line while other ids are still left.

- Several names are several links, in the offer's order, joined by `, ` as text between them.
- The sentence's other words are unchanged.
- The strings stay as they are: the page splits the string at `{0}` (the `prepare-models-link` way of
  `StrataPrepare.tsx`).
- The visually hidden status node of a chain (RR110.5) stays plain text. A live region reads text, and the visible
  paragraph next to it carries the links.

Why: the sentence tells the user to watch the instance's page. The page is one click away, so the name is the way
there ([2.4.4 Link Purpose (In Context)](https://www.w3.org/TR/WCAG22/#link-purpose-in-context): "its page" in the
same sentence gives the purpose).

**RC118.2 Behaviour kept.**
- The paragraph still takes the focus when the last focused button goes (56 RO.6). From it, Tab reaches the links in
  order ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)).
- A link is an ordinary hash link: following it leaves the page, under the page's leave rule as today.
- The links take the page's link style. They are inline in a sentence, so the inline exception of
  [2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum) applies.
- A long name wraps inside the offer at 320 px with no sideways scroll
  ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow)). If it does not today, the paragraph gets
  `overflow-wrap: anywhere`.

**RC118.3 Tests that read the sentence.** Testing Library's text query matches an element's own text nodes, so a
test that finds the paragraph by its whole sentence stops matching once the name sits in a link. The tester changes
those tests to read the paragraph's `textContent` (the words are unchanged) and adds the link checks: count, text,
`href` and order. Named:
- `RestartOfferClears56.test.tsx`
- `RestartOffer17d.test.tsx`
- `InstanceProfiles2.test.tsx`
- `InstanceProfiles3.test.tsx`
- `RenameRestarts110.test.tsx`

`fe/ux/check.js` uses Playwright's `:has-text`, which reads descendants, so it needs no change.

### Part B. A restart chain is a write in progress (34f, item 2)

**RC118.4 Save and Discard wait for the chain.**
- **When.** From the rename's OK until the chain is over: `onChain` called, after the last restart's answer or at a
  session refusal.
- **Save.** The entry page's Save changes is `aria-disabled`, and the page's `save()` sends nothing (Ctrl+S and
  Meta+S included), as during a save.
- **Discard.** Also `aria-disabled`, sending nothing and clearing nothing.
- **No tip, no reason line.** Per the 5.2 Reason tip rule: the bar's status line already says what runs (the
  offer's `restart-offer-running`, then `instance-profile-entry-renamed`).
- **Edits are still allowed.** An edit made during the chain makes the page dirty as today. When the chain ends, Save
  and Discard act on it normally, and the next Save asks again if the name is dirty (RR110.1, RR110.7).
- **The offer stays shown** during the chain whether the page is dirty or not. Today's
  `(!dirty || chain.length > 0)` already does this; it is kept.

WCAG: [3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input) (no write ends another one without a word), and
[4.1.2 Name, Role, Value](https://www.w3.org/TR/WCAG22/#name-role-value) (`aria-disabled` is announced).

**RC118.5 The chain finishes if the offer goes.**
- Once started, the chain sends every asked restart in order, as RR110.5 and RR110.6 say, even if `RestartOffer`
  unmounts meanwhile (the user leaves the page, or signs out by another tab).
- After an unmount the loop goes on sending, and only skips the state updates and `onChain`. A session refusal (401,
  403, revoked) still stops it (RR110.6).
- Nothing is shown elsewhere: each instance's page shows its state.

This replaces the loop's `if (!mounted.current) return`. Each `restart()` call already skips its own state updates
once unmounted.

**RC118.6 What the user sees in the reviewer's case, now that it cannot happen.** During the chain Save does nothing,
so there is no second save to cut it short. The ids not yet sent keep no button while the chain will still send them
(RR110.5). After the chain:
- every instance that did not restart has its button and the bar's `rename-not-restarted` sentence (RR110.6);
- every one that restarted is a link in the paragraph (RC118.1).

## 3. Tests

**Vitest, one behaviour each.**
- RC118.1:
  - one id: the paragraph's link has the display name and `href="#/instances/<id>"`;
  - two ids: two links in order with `, ` between;
  - an id the list lacks: the link text is the id;
  - the chain's hidden status holds no link;
  - the visible status line after one of two manual restarts holds the link.
- RC118.2: the focus goes to the paragraph after the last button, and Tab then reaches the first link.
- RC118.4:
  - with a chain of two whose first restart is held, a click on Save, Ctrl+S, and a click on Discard each send
    nothing;
  - Save is `aria-disabled` until `onChain`, then acts again;
  - an edit during the chain keeps the page dirty.
- RC118.5: with a chain of two, the page unmounted while the first restart is held, the second restart is still sent
  after the first answers. A 401 on the first sends no second one.

**UX check.**
- Amend `instance-profile-entry-rename-restarted` and `instance-profile-entry-rename-restarted-strata`: the paragraph
  holds `a[href="#/instances/default"]` (Strata: the stub's Strata id) with the instance's name, inside the offer's box
  at 320 px, and no sideways scroll.
- Amend one model profile state whose restart offer ends with the paragraph (the one at `check.js` ~2612): the same
  link check.

No new state: RC118.4 and RC118.5 depend on timing that the stub does not hold, so they are pinned in Vitest.

## Out of scope

- The instance profile page's other offers (their restarts are pressed one by one and have no chain).
- A warning on leaving the page during a chain: RC118.5 makes it needless.
- Any change to what `running` names on the manager's side.

## Files

- `fe/src/RestartOffer.tsx`: RC118.1, RC118.5.
- `fe/src/InstanceProfileModelEntry.tsx`: RC118.4, holding Save and Discard while the chain runs, with the `save()`
  guard.
- `fe/src/index.css`: only if RC118.2's wrap needs it.
- Tests:
  - the five named in RC118.3;
  - a new `fe/src/RestartOfferLeftovers118.test.tsx`;
  - `fe/ux/check.js`, the three amended states.
- No stub change.

## fe/DESIGN.md at review

5.2 "Restart offer": the sent sentence names each instance as a link to its page. A chain of restarts that a confirm
started is a write in progress: Save and Discard wait for it, and it finishes even if the page is left (brief 118).
