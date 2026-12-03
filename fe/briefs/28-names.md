# Brief 28: names shown, ids never, rename in place (V2: UR4 and UL3)

User, 2026-11-27: every profile and instance has a hidden generated id; people see one editable name
(`ARCHITECTURE.md` "Amendment: generated ids for every profile, names as editable fields", and
"Amendment: UR2, F2c, F3b, F3c, F5 and UL0 resliced", item 7). Criteria are **28 V2x.n**. It replaces
what briefs 05, 16 (17f, 17f2), 22, 23 and 26 say of an id on screen. WCAG is 2.2 AA.

## 0. What exists (read on main at 05348241, 2026-12-02)

- **Served**: `name` on each row and page of `/api/profiles/{server,instance,model}`: the display name,
  the id when the profile is unnamed, `null` when the names could not be read. Every **reference**
  stays an id with no name: `usedBy`, an instance profile's `server` and `models`, an entry's `profile`,
  `server` and `model`, an instance's `instanceProfile`.
- **Being built (V1b, V1c)**: `PUT /api/profiles/{server,instance,model}/{id}/name` `{name}`: 204, and
  for a model 200 `{running, notConverged}`; the creates take `name` in place of `id` and answer 201
  `{id}`. Their refusals by key: `profile-bad-name`, `profile-name-taken`, `comment-markers`,
  `invalid-model-profile-id`, `model-profile-name-taken`, the `no-...-named` of a profile that is gone.
  The tester takes status, `args` and `field` from `api-contract.md` once V1b and V1c land.
- **Name rules** (`profile_ids.rs` `check_name`, `check_names_unique`): server and instance profiles 1
  to 64 characters, no control character, no `;` or `#`; a model keeps the model id rule (letters,
  digits, `.`, `-`, `_`). Unique within a kind, ignoring ASCII letter case. Two kinds may share a name.
- **Refusal args** carry profile names since N6, except an id with no section (echoed) and the
  **instance** of three render refusals (`model-profile-device-outside`, `-over-memory`,
  `-model-missing`: arg 1 in all three texts of `en_US.json`), which is still the instance id.
- **Live defect, found writing this**: since UL1b the manager draws an instance's id, but
  `Instances.tsx` `send` still goes to `instanceHref(trimmed)` and remembers the port under the typed
  word, so a created instance opens "There is no instance". Fixed in V2c; it can be fixed first.
- **Likely defect, read and not run** (`server_profiles.rs` 504 to 510): the server profile's save answers
  the revision of the text the bff sent, but since N2 the manager writes that text with the name key
  added, so after one save of a named profile the next is a 409 `stale-revision`. A bff fix, to land
  before V2d makes named profiles common.
- A page that holds a `revision` (`ServerForm.tsx`, the instance profile entry) is hashed over a file
  the rename writes.

## 1. Decisions (preferences unless they cite a source)

1. **One names read for the app.** A reference needs a name on almost every page, and reading up to
   three lists for it makes three failure states per page. So **V1e** (bff, one small route before V2a):
   `GET /api/profiles/names` `{server: {<id>: <name>}, instance: {...}, model: {...}}`, the manager's
   `ProfileNames` as the signed-in user, 401/403/503/502 as the other reads. The app keeps one store of
   it, as `useInstanceNames` does, read at sign-in, on every page change and after every create, rename
   and delete. A row's own `name` wins over the store. (Without V1e: each page reads the lists it
   references; same screens, more requests.)
2. **An id is never text**: not in a heading, list, title, dialog, hint, status, alert, accessible name
   or filter. It stays in the URL (`href`, the hash), in request paths and in DOM ids.
3. **A name that cannot be read** shows the words "Name not read", never the id. Rename and Delete of
   that profile are not offered (nobody should delete what they cannot name), the link stays, and the
   page says so once with Read again.
4. **One rename for three kinds and the instance**: 17f2's pencil after the h1, with its form. A
   profile's name cannot be empty; an instance's can.
5. **The model rename warns inside the form**, before Save, not in a second dialog: the reader sees what
   will break while typing, with no extra step. Nothing is sent until Save.
6. **Uniqueness is the manager's word.** The forms do not pre-check; they show the refusal under the
   field. Two equal names can still exist in a hand-edited file: both show, told apart by the row's other
   columns, never by an id.
7. **Old bookmarks** by name resolve until the re-key and then give the not-found page (by design).

## 2. The texts

New keys:

| Key | English |
|---|---|
| `name-unread` | `Name not read` |
| `names-failed` | `Some names could not be read. Profiles with no name shown cannot be renamed or deleted now.` |
| `profile-name-edit` | `Edit name` |
| `profile-name-label` | `Name` |
| `profile-name-save` | `Save` |
| `profile-name-cancel` | `Cancel` |
| `profile-name-saving` | `Saving the name…` |
| `profile-name-saved` | `Name saved: {0}.` |
| `profile-name-hint` | `1 to 64 characters, without ; or #. Everything that uses this profile keeps using it.` |
| `model-profile-name-edit-hint` | `Letters, digits, '.', '-' and '_'. Clients such as OpenCode ask for the model by this name.` |
| `model-profile-name-warning` | `Clients that ask for {0} must be changed to {1}. Running instances keep serving {0} until they are restarted.` |
| `model-profile-name-warning-empty` | `Clients that ask for {0} must be changed to the new name. Running instances keep serving {0} until they are restarted.` |
| `model-profile-name-saved-restart` | `Name saved: {0}. Restart {1} to serve it under the new name.` |
| `model-profile-name-saved-unfit` | `Some instances could not take the new name: {0}.` |
| `api-profile-bad-name` | `A name has 1 to 64 characters and no control character.` |
| `api-profile-name-taken` | `There is already a profile named {0} (names are compared without letter case). Pick another name.` |
| `api-model-profile-name-key` | `{0} is the profile's name: change it with the pencil beside the name, not as a setting.` |
| `server-profile-gone`, `instance-profile-gone`, `model-profile-gone` | `This server profile does not exist: it may have been deleted elsewhere.` (and `instance profile`, `model profile`) |
| `server-profile-heading`, `instance-profile-heading`, `model-profile-heading` | `Server profile`, `Instance profile`, `Model profile` |
| `instance-gone` | `This instance does not exist: it may have been removed elsewhere.` |
| `instance-unnamed` | `Unnamed instance` |
| `instance-heading` | `Instance` |
| `instance-new-name-hint` | `Optional, 1 to 64 characters. Left empty, it is shown by its engine and port.` |

Reworded: `server-profile-intro` loses `({0})` (the file name); `server-profile-name-hint` and
`instance-profile-name-hint` become `1 to 64 characters, without ; or #.`; `model-profile-name-hint`
becomes the text of `model-profile-name-edit-hint` (one key, the old one kept); `instance-name-hint`
becomes `Shown in the menu, on the overview and on this page. Leave it empty to show {0}.`;
`api-instance-label-taken` becomes `Another instance already shows the display name {0}; pick another
one.` (its second arg is an id); `api-model-profile-assigned` becomes `{0} is listed by the instance profiles {1}, so it cannot be
deleted. Remove it from each of them first.`; `api-no-server-profile-named` and
`api-no-instance-profile-named` become `The server profile was deleted elsewhere.` and `The instance
profile was deleted elsewhere.`; `api-no-model-profile-named` becomes `The model profile was deleted
elsewhere. Open the list of all model profiles again to see them as they are.`

Removed when nothing asks for them: `instance-id-shown`, `instance-id-said`, `instance-id-fixed`,
`instance-name` ("ID"), `instance-new-id-hint`, `server-profile-not-found`, `instance-profile-missing`,
`model-profile-not-found`, `instance-not-found`, `api-server-profile-bad-id`,
`api-invalid-instance-profile-id`, `api-instance-exists`, `api-instance-bad-id` (the last four once no
route answers them; the tester checks the contract).

## 3. Slices

Order: **V2c** can go first (its defect is live). Then V2a, V2b, V2d, V2f, V2e. Each is installable alone,
because an old name is still a valid id. V2a needs V1e; V2d needs V1b; V2e needs V1c; V2c needs the bff
to read `POST /api/instances` `{engine, instanceProfile, label?}` (UL2; today `id` is required and the
label is not passed on).

### V2a: the names store and the three lists

Files: a new `names.ts` (the store and its hook), `App.tsx`, `ServerProfiles.tsx`,
`InstanceProfiles.tsx`, `ModelProfiles.tsx`, and `RowDelete.tsx` if its texts need it. Strings:
`name-unread`, `names-failed`.

- **28 V2a.1** The store reads once at sign-in, on each page change, and after a create, rename or
  delete; a read that fails keeps the last names; it never signs anybody out (the page's own reads do).
- **28 V2a.2** Each row's link text is its `name`; its `href` holds the id. Used by, Server profile and
  every other reference shows the store's name as the link text.
- **28 V2a.3** The first read is awaited with the list's own skeleton; no id and no "Name not read"
  flashes before it answers.
- **28 V2a.4** A row with `name: null`, or a reference the store does not have after a successful read,
  shows `name-unread`. The minus of a `null` row is `aria-disabled` with `names-failed` as its reason
  (the pattern of the in-use reason). `names-failed` shows once above the table, with `read-again`, when
  any name is unread; the failed read is not an alert, and Read again keeps the focus
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages): it is a polite status).
- **28 V2a.5** The minus's accessible name, its question and the deleted status carry the name
  ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context),
  [2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
- **28 V2a.6** The model list filters and sorts on names (its own and its Used by), never on ids; the
  file order stays the default.
- **28 V2a.7** Rendered with fixtures whose ids are 8 hex digits and whose names differ, no page text,
  `aria-label` or `title` holds an id. Every later slice repeats this test on its pages.
- **28 V2a.8** A 64 character name with no space wraps in its cell; no sideways page scroll at 320 px or
  200 % text ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). The UX check's stub gains ids unlike
  names and a 64 character name; `STATES` gains `profiles-names-failed`.

### V2b: the profile pages, the entry page and the pickers

Files: `ServerProfilePage.tsx` (and `ServerForm.tsx` for refusals), `InstanceProfilePage.tsx`,
`InstanceProfileModelEntry.tsx`, `ModelProfilePage.tsx`, `InstanceProfileSection.tsx`, and the pickers'
options in `StartFrom.tsx` users. One coder run per page. Strings: the `-heading` and `-gone` keys, the
reworded texts of section 2 that these pages show, `api-model-profile-name-key`.

- **28 V2b.1** The h1 and so `document.title` ("<name> | Private AI Framework", as `page-title`) are the
  name. While the first read runs the h1 is the kind's heading; the name replaces it without moving the
  focus ([2.4.2](https://www.w3.org/TR/WCAG22/#page-titled)).
- **28 V2b.2** A 404 or an unreadable id: the h1 is the kind's heading, the text the `-gone` key, the
  back link. `name: null`: the h1 is the kind's heading with `names-failed` and Read again under it.
- **28 V2b.3** Used by, Server profile, Placement in, the entry page's two links, its summary and its
  back link say names. An option of a picker is its name with the id as value, in the read's order; a
  `null` one is not offered.
- **28 V2b.4** Delete questions and statuses say the name; Delete is unavailable for `name: null`.
- **28 V2b.5** A refusal's profile args are shown as given (names since N6); where the arg is an
  instance id (the three render refusals, and any `running` or `notConverged` id) the page maps it with
  `nameOf`. A `no-...-named` refusal shows its reworded text, with no arg.
- **28 V2b.6** `model-profile-name-key` shows `api-model-profile-name-key` in the Save bar alert, on the
  model page's save and on the model create; it marks no field.

### V2c: instances (UL3)

Files: `Instances.tsx`, `InstancePage.tsx`, the UX stub's tester part. Strings: `instance-unnamed`,
`instance-gone`, `instance-new-name-hint`, the reworded `instance-name-hint`, the removals.

- **28 V2c.1** No id on tiles, in the menu, on the instance page, in Used by, in the tile's hidden text
  or in dialogs. `instanceName` and every `nameOf` end with `instance-unnamed`, not the id; `sharedOf` goes. The
  instance page's h1 is `instance-heading` while the list is read, when it failed and when it has no such
  instance: "unnamed" says something of an instance that is not there.
- **28 V2c.2** `instance-id-fixed` goes from the instance page; the pencil and its form (17f2) are
  otherwise as today. The remove question and status say the name; not found says `instance-gone`.
- **28 V2c.3** The create form has Name (optional, `profile-name-label` with `instance-new-name-hint`)
  in place of ID, and the Instance profile select with names. The focus opens on Name. A blank name
  sends no `label`; `instance-bad-label` and `instance-label-taken` mark Name. A profile
  with `name: null` is not offered; when that leaves none the field says `instance-profiles-failed`, not
  `instance-new-no-instance-profile`.
- **28 V2c.4** The 201's `id` and `port` are what the store remembers and where the page goes, never the
  typed text. A 201 with no `id` (no contract answer) reads the list and closes the form: the instance was
  created, so an open form would invite a second one.

### V2d: rename in place, three profile kinds

Files: a new `NameEdit.tsx` extracted from `InstancePage.tsx` `useNameEdit` (the instance page keeps its
tests green unchanged), the three profile pages. Strings: `profile-name-*`,
`model-profile-name-edit-hint`, `-warning`, `-warning-empty`, `-saved-restart`, `-saved-unfit`,
`api-profile-bad-name`, `api-profile-name-taken`.

- **28 V2d.1** A pencil (`ot-add instance-name-edit`, 24 px at least,
  [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)) after the h1 of the three pages, not shown
  while the name is `null` or the page is not found. It has `aria-expanded`, `aria-controls` and the
  name `profile-name-edit` ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- **28 V2d.2** The form: the name selected and focused; Enter or Save sends, Escape or Cancel closes and
  returns the focus to the pencil ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). While it sends,
  both buttons are `aria-disabled`, and the three ways of closing do nothing, as 17f2.
- **28 V2d.3** Trim spaces and tabs at the ends. An empty name shows `field-error-required` under the box
  and sends nothing; an unchanged name closes and sends nothing.
- **28 V2d.4** 204 or 200: the h1, the title and every text from the names store follow; the line
  after the title row says `profile-name-saved` (`role="status"`), and the focus is on the pencil.
- **28 V2d.5** `profile-bad-name`, `comment-markers`, `profile-name-taken`, `invalid-model-profile-id`,
  `model-profile-name-taken`: the text under the box, `aria-invalid`, focus in the box, the form open.
  Any other refusal, the sign-in of a 401 or 403 and the 503 and 504 go to the alert as 17f2.7 does (a 504 re-reads
  the names). A profile that is gone shows the page's `-gone` state.
- **28 V2d.6** A rename leaves the page's unsaved edits, dirty mark and open cards alone, and never asks
  to leave. Where the page holds a `revision`, a fresh read follows and the new `revision` is adopted
  only if that read's values equal the loaded ones; otherwise nothing is adopted and the next save gets
  today's 409.
- **28 V2d.7** Model page only: below the box, while the form is open and the text is a valid change,
  `model-profile-name-warning` (old, new); with an empty or unchanged box
  `model-profile-name-warning-empty`. It is in the box's `aria-describedby` and is not a live region
  (it would speak at each key). It shows even when nothing lists the model: a client may be configured.
- **28 V2d.8** Model 200: with `running` empty, `profile-name-saved`; otherwise
  `model-profile-name-saved-restart` with the instance names (never ids) and the `RestartOffer`. With
  `notConverged` rows, also `model-profile-name-saved-unfit` with the instance names.
- **28 V2d.9** `STATES` gains `model-profile-rename` (the form open, a 64 character name) and
  `server-profile-rename-taken`; 320 px, 200 % text, axe.

### V2f: the server profiles list at 320 px, and the name pencil at 200 % text

Files: `ServerProfiles.tsx`, `index.css`. Strings: none. No new component: the fold of the Instance
profiles list (26.2) used a third time.

- **28 V2f.1** Below 480 px the Tags column folds: its cell and its head keep an emptied box, as the
  Instance profiles list's folded columns do, and the name cell shows the tags as its second line
  (`span.muted` after the link, the words of the Tags cell, joined with ", "). A row with no tags has no
  line. The DOM holds both copies; at 480 px and wider the line is `display: none`, below it the cell is
  `visibility: hidden`, so a screen reader meets the tags once at any width
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- **28 V2f.2** The line breaks between tags first and anywhere inside a tag when one is wider than the
  cell (a 32 character tag at 320 px): `overflow-wrap: anywhere` on the line alone. The Tags cell at
  480 px and wider keeps whole words.
- **28 V2f.3** Below 480 px the Used by cell has no minimum width, so the words "No instance profile"
  and an instance profile's name wrap between words; the name cell keeps its 8rem or less, whichever
  lets the row fit. The minus stays in view.
- **28 V2f.4** At 320 px with the stub's pool (`pool=short` and `pool=long`) the table box does not
  scroll: `.table-scroll` `scrollWidth` equals `clientWidth`
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). At 320 px with 200 % text the box may scroll, the
  page may not.
- **28 V2f.5** At 480 px and wider nothing changes.
- **28 V2f.6** The icon of `.ot-add` stays inside its circle at 200 % text: the button's `width` and
  `min-height` are 2.5rem (40 px at 16 px text, so nothing moves at 100 %), in the one `.ot-add` rule, so
  every round icon button follows ([1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)). Checked on the
  pencil, the list's + and the row's minus at 320 px with 200 % text: no sideways scroll of the page.
- **28 V2f.7** V2d.9's two states land with this slice (below).

The states of V2d.9, and what the stub needs:

- `stub.py`: a new `/__set` key `pname`, `short` by default: `long` makes the own read of the server
  profile `default` and of the model profile page answer `name` as 64 characters (`LONG_POOL_NAME`);
  `short` answers the id as `name`. Today neither read has a `name`, so no pencil shows.
  `PUT /api/profiles/server/{id}/name` answers 409
  `{"key": "profile-name-taken", "args": ["fast"], "field": "name"}` for the name `fast`, and 204
  otherwise; `PUT /api/profiles/model/{id}/name` answers 200 `{"running": [], "notConverged": []}`.
- `check.js`: a `PROFILE_NAME_EDIT` selector as `NAME_EDIT`, on `profile-name-edit`; the reset query of
  `load` gains `pname=short`; and the two states:
  - `model-profile-rename`: `set: 'session=admin&pname=long'`, `hash: '#/profiles/model/' +` the stub's
    model id; `expect`: `#page-heading` with `LONG_POOL_NAME`, and `PROFILE_NAME_EDIT`; `opens`: click
    `PROFILE_NAME_EDIT`, then `main .instance-name-form input`; fill `main .instance-name-form input` with
    a valid changed name of 64 characters, then
    `main .instance-name-form p.field-hint[id$="-warning"]`.
  - `server-profile-rename-taken`: `set: 'session=admin&pname=long'`,
    `hash: '#/profiles/server/default'`; `expect`: the same two; `opens`: click `PROFILE_NAME_EDIT`, then
    `main .instance-name-form input`; fill `main .instance-name-form input` with `fast`; click
    `main .instance-name-form button.primary`, then `main .instance-name-form input[aria-invalid="true"]`.

### V2e: create forms by name

Files: `ServerProfiles.tsx`, `InstanceProfiles.tsx`, `NewModelProfile.tsx` (one coder run each).
Strings: the reworded hints.

- **28 V2e.1** Each form has Name, its Start from or source and nothing of an id. The name field loses
  `className="mono"` and `autoCapitalize="off"` for server and instance profiles (a name is words); the
  model's keeps both (a client types it).
- **28 V2e.2** The body has `name` (trimmed as V2d.3) and no `id`; the "copy from" value is an id shown
  by its name. An empty name is `field-error-required`; no other client check (decision 6, so the checks
  against the listed rows go).
- **28 V2e.3** 201 `{id}`: the names store and list are read, then the page goes to the new id. A 201
  with no `id`, 503 or 504: `create-unknown`, the list read again.
- **28 V2e.4** The name refusals of V2d.5 mark Name, with the focus there; `no-...-named` of the copied
  source marks the source select. The Start from suggestions keep the typed name.

## 4. Out of scope

`pai`'s names (V4), the boot flag (V1d), tags (MT1 to MT3), the docs (UL5, UR7), any redirect of an old
bookmark, the migration itself, and showing an id anywhere for support (the URL has it).
