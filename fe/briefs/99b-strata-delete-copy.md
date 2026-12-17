# Brief 99b: the offer to delete the llama.cpp copy (S8d8, UI part; user 2026-12-16)

Criteria are numbered **99b.n**; test names cite them. No em-dashes. Edit no code here. Continues 99.19 (the place
kept in `PrepareDone.tsx`). Design: `ARCHITECTURE.md` decision 12. API built in 8335311c: `DELETE
/api/profiles/model/{id}?files=model` answers `strataKept` (`api-contract.md`). Two slices, in this order:

- **S8d8a (backend, small, before the UI)**: the job row gains `source`. The manager's prepare job already holds the
  request's llama.cpp profile id (decision 12: "the done row knows its source profile"); the bff row and
  `api-contract.md` "GET /api/downloads" add `"source": "<llama.cpp model profile id>" | null` (null on a llama.cpp
  row, and on a Strata row whose id the job no longer has). Done when: a done Strata row carries the id the start
  was given, a llama.cpp row carries null. The web UI's `Job` type gains `source: string | null`. This is the
  only API need: **no free space in the scan**. The offer frees space, it needs none; the size shown comes from
  `GET /api/profiles/model/{source}/files`, which exists (brief 48).
- **S8d8b (UI)**: 99b.1 to 99b.12 below. No new component or token: the confirm in place (DESIGN.md 5.2), the
  files read of `DeleteFiles.tsx` (`useDeleteFiles`, `fileSize`, `baseName`) and the page's existing error
  mapping of a delete are reused.

## What the user sees

A prepared model is on Strata; the llama.cpp file is now only a copy of shard 1 (Strata keeps shard 2 and the
picture reader). The done row offers to free it, in one click plus one confirm, without leaving the panel.

- **99b.1 When.** `PrepareDone` draws the offer only for a done row with `engine` "strata" and `source` non-null,
  in the reserved place (99.19: after the links, same `div`). A row with `source` null (a llama.cpp row, a row
  whose job lost it) draws nothing there, no placeholder.
- **99b.2 The reads.** On mount the offer reads `GET /api/profiles/model/{source}` (for `usedBy`) and `GET
  /api/profiles/model/{source}/files` (the `model` role's `size`, `usedBy`, `deletable`), both through the panel's
  own session handling (a 401 signs out as everywhere). While they run it draws one muted `p`
  `prepare-copy-reading`, no live region. A 404 `no-model-profile-named` on the first read, or no `model` role in
  the files answer, or any other failure of either: nothing is drawn (the copy is gone, or unknown; never a
  blocking error on a finished job). The reads repeat only on remount (the panel's polling does not repeat them).
- **99b.3 Offer ready** (`usedBy` empty, the model file `deletable` and `usedBy` empty): a `p` `prepare-copy-offer`
  with the size (`fileSize`, as the confirm lists it; "up to" because a split model keeps the shard Strata names:
  the read cannot know) and a button `prepare-copy-delete` ("Delete the llama.cpp copy") with the page's delete
  look and the 24 px target (2.5.8). The button is the last control of the row (DESIGN.md 6, an action after the
  links).
- **99b.4 Blocked by instance profiles** (`usedBy` non-empty, the delete would be 409 `model-profile-assigned`):
  the same button drawn `aria-disabled="true"` and focusable, with the reason as visible text in a `p`
  `prepare-copy-blocked`, whose `{1}` are links to each listing instance profile (`#/profiles/instance/<id>`, text
  the instance profile's name by the names read the Models list already makes, else the id), comma separated.
  `aria-describedby` on the button names that `p` (1.3.1, 4.1.2; brief 92, 1.4.13). A click sends nothing.
- **99b.5 Kept by another profile or outside the models folder** (the file read says `usedBy` non-empty, or
  `deletable` false): no button; one `p` `prepare-copy-kept` ("The llama.cpp copy stays: {0}") with the existing
  `delete-file-in-use` or `delete-file-outside` words (48.25, 48.26).
- **99b.6 The confirm in place** (the button opens it where the button was; the offer's `p` stays above it): a
  `div role="group"` labelled by its question `prepare-copy-question`, then the buttons `confirm-delete` and
  `confirm-cancel`, `confirm-deleting` while it runs, as `RowDelete.tsx`. The question says what goes and what
  the model becomes: the llama.cpp model profile and its model file, and that it will run only on Strata (the user's
  wording). Focus moves to the confirm's first button when it opens and returns to the offer's button on Cancel and
  Escape (2.4.3, 3.2.2). The panel's polling does not close it (a poll rebuilds the row: the open state lives in
  `PrepareDone`, keyed by `row.job`).
- **99b.7 The delete.** `DELETE /api/profiles/model/{source}?files=model`, nothing else ticked (the `mmproj` and
  `draft` files are not Strata's to judge: they stay with a llama.cpp profile that is going, so the confirm lists
  them as "also kept": see 99b.12, decided). Success (200): the offer is replaced by a `p
  role="status"` `prepare-copy-deleted` ("The llama.cpp copy of {0} was deleted. {1} freed.", {1} the sum of
  `removed[].size`), and, when `strataKept` is non-empty, a second `p` `prepare-copy-strata-kept` ("Kept, because
  Strata uses them: {0}.", the names by `baseName`, `span.mono`, comma separated). A non-empty `failed`: a `p
  role="alert"` with the existing failed-files words of the page's delete. Focus moves to the status `p`
  (`tabIndex={-1}`), the button having gone (2.4.3). The Models list and the names are read again (the llama.cpp
  profile has left them); the "Open {0}" link of the Strata profile stays.
- **99b.8 Refusals.** 409 `model-profile-assigned` (raced) and 409 `model-profile-file-shared`: a `p role="alert"`
  by the page's own mapping of the delete (`api-model-profile-assigned`, the shared-file key), the offer re-read
  (99b.2) so it turns blocked or kept; focus on the button. 404 `no-model-profile-named`: the offer becomes the
  muted `p` `prepare-copy-gone`, no alert (another admin did it). 422 `not-on-this-os`, 5xx: the alert with the
  page's generic delete failure text; a timeout (the client's 120 s, not the write's 15 s; a bff 504 client-timeout) reads `delete-unknown`, a client abort `request-failed`, and a 401 the existing session-ended-retry text WITH the sign-in control, as the Download panel's own 401s do (`deleteRow`'s `signIn` flag); a 401 on the reads signs out as everywhere; in each the confirm closed, the button
  usable again, the reads repeated.
- **99b.9 The llama.cpp model page.** Its delete with files shows what Strata kept: when the 200 has a non-empty
  `strataKept`, the result paragraph (`model-profile-deleted-with-files`) is followed by `p`
  `model-profile-strata-kept` ("Kept, because a Strata model profile uses them: {0}.", as 99b.7, the names in `span.mono`). The page's
  confirm is unchanged: it cannot know beforehand (the files read has no Strata field; a later `strata: true` flag
  per file would let it warn, not asked for now). No other page changes.

## Strings, accessibility, the UX check

- **99b.10 Strings** (keys of `fe/src/strings/en_US.json`, none inline):

```json
"prepare-copy-reading": "Checking the llama.cpp copy of {0}…",
"prepare-copy-offer": "Strata no longer needs the llama.cpp model file of {0}. Deleting it frees up to {1}.",
"prepare-copy-delete": "Delete the llama.cpp copy",
"prepare-copy-blocked": "The llama.cpp copy cannot be deleted yet: {0} still lists {1}. Remove it from there first.",
"prepare-copy-kept": "The llama.cpp copy stays: {0}",
"prepare-copy-question": "Delete the llama.cpp model profile {0} and its model file? {0} will then run only on Strata. This cannot be undone.",
"prepare-copy-deleted": "The llama.cpp copy of {0} was deleted. {1} freed.",
"prepare-copy-strata-kept": "Kept, because Strata uses them: {0}.",
"prepare-copy-also-kept": "Also kept on disk: {0}.",
"prepare-copy-gone": "The llama.cpp copy of {0} is already gone.",
"model-profile-strata-kept": "Kept, because a Strata model profile uses them: {0}."
```

  `prepare-copy-blocked`'s `{0}` is the instance profile links, `{1}` the model name: the sentence is split around
  the links as `prepare-done-shadow` is (99.18). `prepare-copy-offer` and the question name the model by the
  llama.cpp profile's name (read in 99b.2).
- **99b.11 Accessibility.** The status `p` (99b.7) is `role="status"`, mounted when it appears with its text (4.1.3);
  alerts `role="alert"`; the confirm is a labelled group (1.3.1); every control has its words, the disabled
  button keeps its reason as text and is focusable (brief 92, 4.1.2, 1.4.13); focus is placed at each step as above
  (2.4.3, 3.2.2); the links to instance profiles are real links with their names (2.4.4); the file names wrap with
  `overflow-wrap: anywhere` (1.4.10) and the row has no sideways scroll at 320 px or 200 % text (1.4.4); colours,
  focus ring and targets are the existing tokens (1.4.3, 2.4.7, 2.5.8); Tab order: links, offer button (or the
  blocked links, then the aria-disabled button), then inside the confirm Delete, Cancel (2.1.1, 2.4.3).
- **99b.12 The UX check and the open point.** `fe/ux/stub.py` gains a done Strata row with `source` and, per state,
  the files read and the profile read of that source: offer ready, blocked (usedBy), kept (file used by another),
  and a delete 200 with and without `strataKept`, a 409 and a 404. `check.js` states at 1280 and 320 px, light and
  dark, three browsers, axe clean: offer ready, confirm open, deleted with kept files, blocked; one at 200 % text.
  **Decided** (coordinator, 2026-12-17, the designer's proposal; for the user's review): the delete takes
  `files=model` only, so a llama.cpp profile with an `mmproj` or `draft` file leaves those on disk once the profile
  is gone (the section goes with the profile). The confirm lists such files from the files read as
  "Also kept on disk: {names}" (`prepare-copy-also-kept`, muted `p` inside the confirm) so nothing is silent;
  every deletable role ticked by default was turned down: it risks deleting a picture reader shared by hand.

## Design advice (not asked)

0. Later (S8d8 review, 2026-12-17): while the confirm is open the offer sentence and the question both name the model;
   fold the size into the question and hide the offer sentence while the confirm is open.

1. The done row is the right place: the question comes when the user has just seen the model work, with the saving
   in the sentence, and the common path is two clicks (button, confirm).
2. Do not auto-offer on the Models list after a reload: an offer on every visit becomes nagging; the model page's
   own delete is the standing way (99b.9).
3. A later slice could show Strata's own disk use on the Strata model page, so the user can see the trade
   (llama.cpp copy gone, Strata copy stays) without leaving it.
