// Brief 48, slice CM7c (fe/briefs/48-downloads-and-file-delete.md, section C,
// 48.22 to 48.33): the delete of a model profile also deletes its linked files.
// Both confirms gain the same block between the question and the buttons: the
// Models list row's − (`tr.confirm-row`) and the page's Save bar Delete
// (`ConfirmDelete`). One read of `GET /api/profiles/model/{id}/files` fills it,
// `DELETE /api/profiles/model/{id}?files=<roles>` sends the ticked roles.
//
// Each criterion is one test (the title cites it), run on both surfaces where
// the brief says "both confirms". Not provable in jsdom, so not tested here:
// 48.25's "own line" is a layout fact (display: block, asserted as the element
// being a separate child of the label only), and 48.33's measurements (the bar's
// height at 320 by 568 px, the row's confirm inside the table's scroll box) go
// to the UX check's `model-profile-delete-files` and `model-profiles-delete-files`
// states. The CSS pins of 48.33 read index.css as text.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  type BffOptions,
  deferred,
  en,
  fakeBff,
  MODEL_PROFILE_ID,
  type ModelProfile,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'
import { beats, declOf, parts, rulesOf } from './test/css.ts'

// ── The rows the file list answers (brief 48 section 4) ─────────────────

const MODEL_PATH = '/m/qwen/Qwen3-27B-Q8_0-00001-of-00003.gguf'
const VISION_PATH = '/m/vision/mmproj-Qwen4.gguf'
const DRAFT_PATH = '/m/draft/draft-0.5b.gguf'
const MODEL_BASE = 'Qwen3-27B-Q8_0-00001-of-00003.gguf'
const VISION_BASE = 'mmproj-Qwen4.gguf'
const DRAFT_BASE = 'draft-0.5b.gguf'

/** A model of three shards, free: its size is 49.0 GiB. */
const MODEL_ROW = {
  role: 'model',
  path: MODEL_PATH,
  shards: 3,
  size: 52613349376,
  usedBy: [],
  deletable: true,
}
/** A vision projector, free: 0.8 GiB. */
const VISION_ROW = {
  role: 'mmproj',
  path: VISION_PATH,
  shards: 1,
  size: 899678208,
  usedBy: [],
  deletable: true,
}
/** A draft model, free: 1.8 GiB. */
const DRAFT_ROW = {
  role: 'draft',
  path: DRAFT_PATH,
  shards: 1,
  size: 1932735283,
  usedBy: [],
  deletable: true,
}
/** The projector another profile links too: in use, its box disabled. */
const VISION_IN_USE = {
  ...VISION_ROW,
  usedBy: ['qwen4-35b-vision', 'embed-test'],
}
/** A file outside the models folder: kept, its box disabled. */
const DRAFT_OUTSIDE = { ...DRAFT_ROW, deletable: false }
/** Both at once: the in-use line only (48.26). */
const VISION_IN_USE_OUTSIDE = {
  ...VISION_ROW,
  usedBy: ['embed-test'],
  deletable: false,
}

/** `{files: rows}` as the 200 of the file list answers it. */
function files(rows: object[]): Response {
  return reply(200, { files: rows })
}

// ── The two surfaces ────────────────────────────────────────────────────

const OLD = 'Old-Coder'
/** Not listed by an instance profile, so the list's − acts. */
const OLD_LIST: ModelProfile[] = [
  {
    id: OLD,
    engine: 'llama.cpp',
    engineAvailable: true,
    model: '/m/old/Old-Coder.gguf',
    usedBy: [],
  },
]

type Bff = ReturnType<typeof fakeBff>

interface Surface {
  name: 'list' | 'page'
  /** The profile the confirm names. */
  id: string
  hash: string
  /** The DELETE route, without its query. */
  route: string
  /** The question the group is named by, with the id. */
  question: string
  /** The start both wordings of the question share: the groups are found by it,
   *  so a test of another criterion does not fail on 48.22's words. */
  prefix: string
  /** The question as the brief words it (48.22), literal. */
  literalQuestion: string
  /** The done key of the plain delete (204), unchanged by 48.30. */
  plainDone: string
  base: BffOptions
  ready(main: HTMLElement): Promise<void>
  opener(main: HTMLElement): HTMLElement
}

const LIST: Surface = {
  name: 'list',
  id: OLD,
  hash: '#/profiles/model',
  route: `/api/profiles/model/${OLD}`,
  question: en('model-profiles-delete-question', OLD),
  prefix: 'Delete the model profile Old-Coder?',
  literalQuestion:
    'Delete the model profile Old-Coder? Its settings are removed. This cannot be undone.',
  plainDone: en('model-profiles-deleted', OLD),
  base: { modelProfiles: OLD_LIST },
  async ready(main) {
    await within(main).findByRole('table', {
      name: en('model-profiles-title'),
    })
  },
  opener(main) {
    const table = within(main).getByRole('table', {
      name: en('model-profiles-title'),
    })
    return within(table).getByRole('button', {
      name: en('model-profiles-delete-row', OLD),
    })
  },
}

const PAGE: Surface = {
  name: 'page',
  id: MODEL_PROFILE_ID,
  hash: `#/profiles/model/${MODEL_PROFILE_ID}`,
  route: `/api/profiles/model/${MODEL_PROFILE_ID}`,
  question: en('model-profile-delete-question', MODEL_PROFILE_ID),
  prefix: 'Delete the model profile Qwen3-27B?',
  literalQuestion:
    'Delete the model profile Qwen3-27B? Its settings are removed, with any unsaved changes on this page. This cannot be undone.',
  plainDone: en('model-profile-deleted', MODEL_PROFILE_ID),
  base: {},
  async ready(main) {
    await within(main).findByRole('button', {
      name: en('model-profile-delete'),
    })
  },
  opener(main) {
    return within(main).getByRole('button', {
      name: en('model-profile-delete'),
    })
  },
}

const SURFACES = [LIST, PAGE]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app at the surface's address, its table or Save bar drawn. */
async function start(s: Surface, options: BffOptions = {}) {
  const bff = fakeBff({ ...s.base, ...options })
  startAt(s.hash)
  render(<App />)
  const main = screen.getByRole('main')
  await s.ready(main)
  return { bff, main }
}

/** Presses the opener and returns the confirm group the question names. */
async function confirm(s: Surface, main: HTMLElement): Promise<HTMLElement> {
  const opener = s.opener(main)
  opener.focus()
  fireEvent.click(opener)
  return within(main).findByRole('group', {
    name: (n) => n.startsWith(s.prefix),
  })
}

function confirmIn(group: HTMLElement, key: string): HTMLElement {
  return within(group).getByRole('button', { name: en(key) })
}

/** The group's status line: the group holds exactly one (22 D.3). */
function groupStatus(group: HTMLElement): HTMLElement {
  const all = [...group.querySelectorAll<HTMLElement>('[role="status"]')]
  expect(all, 'the group has one status line').toHaveLength(1)
  return all[0]!
}

/** The words a node shows, whitespace folded. */
function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The fieldset of the file list, once the read has answered it. */
async function fileList(group: HTMLElement): Promise<HTMLElement> {
  return within(group).findByRole('group', {
    name: en('delete-files-legend'),
  })
}

/** The checkbox of the file whose base name is `base`, by its name. */
async function fileBox(group: HTMLElement, base: string): Promise<HTMLElement> {
  return within(group).findByRole('checkbox', {
    name: (name) => name.includes(base),
  })
}

/** The DELETE requests the fake has seen, by path. */
function deletes(bff: Bff): string[] {
  return bff.calls.filter((c) => c.method === 'DELETE').map((c) => c.path)
}

const LEGEND = en('delete-files-legend')

// ── 48.22: the questions ────────────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.22 (${s.name}): the confirm asks the amended question, which no longer says the model file is kept`, async () => {
    const { main } = await start(s, { modelProfileFiles: files([MODEL_ROW]) })
    await confirm(s, main)
    const group = await within(main).findByRole('group', {
      name: s.literalQuestion,
    })
    expect(group.textContent ?? '').not.toContain('not deleted')
  })
}

// ── 48.23: the read is in flight ────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.23 (${s.name}): while the read runs the status reads delete-files-reading, and Delete deletes the profile alone`, async () => {
    const gate = deferred()
    const { bff, main } = await start(s, {
      modelProfileFiles: () => gate.promise,
    })
    const group = await confirm(s, main)
    expect(text(groupStatus(group))).toBe(en('delete-files-reading'))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await waitFor(() => expect(deletes(bff)).toEqual([s.route]))
  })
}

// ── 48.24: the list of files ────────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.24 (${s.name}): a 200 with files draws a fieldset of one unticked checkbox per file, in the reply's order, each named by its role, base name, parts and size`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    expect(fs.tagName).toBe('FIELDSET')
    expect(fs.classList.contains('check-list')).toBe(true)
    expect(fs.classList.contains('delete-files')).toBe(true)
    const boxes = within(fs).getAllByRole('checkbox')
    expect(boxes).toHaveLength(3)
    expect(boxes.map((b) => (b as HTMLInputElement).checked)).toEqual([
      false,
      false,
      false,
    ])
    expect(boxes.map((b) => (b as HTMLInputElement).disabled)).toEqual([
      false,
      false,
      false,
    ])
    expect(
      [...fs.querySelectorAll('span.mono')].map((m) => m.textContent),
    ).toEqual([MODEL_BASE, VISION_BASE, DRAFT_BASE])
    expect(boxes[0]).toBe(
      within(fs).getByRole('checkbox', {
        name: `${en('delete-file-model', MODEL_BASE)}, ${en('model-file-parts', '3')}, 49.0 GiB`,
      }),
    )
    expect(boxes[1]).toBe(
      within(fs).getByRole('checkbox', {
        name: `${en('delete-file-mmproj', VISION_BASE)}, 0.8 GiB`,
      }),
    )
    expect(boxes[2]).toBe(
      within(fs).getByRole('checkbox', {
        name: `${en('delete-file-draft', DRAFT_BASE)}, 1.8 GiB`,
      }),
    )
  })
}

// ── 48.25: a file in use ────────────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.25 (${s.name}): a file another profile links is disabled, and its names join its reason, which is part of the checkbox's name`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_IN_USE, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const reason = en('delete-file-in-use-many')
    const vision = await fileBox(group, VISION_BASE)
    expect((vision as HTMLInputElement).disabled).toBe(true)
    const line = within(fs).getByText(reason)
    expect(line.closest('label')).toBe(vision.closest('label'))
    expect(
      within(fs).getByRole('checkbox', { name: (n) => n.includes(reason) }),
    ).toBe(vision)
    // 113 RA113.1: the names are a list right after the label, the box's description.
    const list = vision.closest('label')!.nextElementSibling as HTMLElement
    expect(list?.tagName, 'a ul right after the label').toBe('UL')
    expect(list.id).not.toBe('')
    expect(vision.getAttribute('aria-describedby')).toContain(list.id)
    expect(
      Array.from(list.querySelectorAll('li')).map((li) => li.textContent),
    ).toEqual(['qwen4-35b-vision', 'embed-test'])
    expect(within(list).queryByText(/qwen4-35b-vision, embed-test/)).toBeNull()
    expect(
      (
        within(fs).getByRole('checkbox', {
          name: (n) => n.includes(MODEL_BASE),
        }) as HTMLInputElement
      ).disabled,
    ).toBe(false)
  })
}

// ── 48.26: a file outside the models folder ─────────────────────────────

for (const s of SURFACES) {
  test(`48.26 (${s.name}): a file outside the models folder is disabled with delete-file-outside as its reason`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([DRAFT_OUTSIDE]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const draft = await fileBox(group, DRAFT_BASE)
    expect((draft as HTMLInputElement).disabled).toBe(true)
    expect(
      within(fs).getByRole('checkbox', {
        name: (n) => n.includes(en('delete-file-outside')),
      }),
    ).toBe(draft)
    expect(within(fs).queryByText(/^In use by/)).toBeNull()
  })

  test(`48.26 (${s.name}): when a file is both in use and outside, only the in-use line shows`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([VISION_IN_USE_OUTSIDE]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const vision = await fileBox(group, VISION_BASE)
    expect((vision as HTMLInputElement).disabled).toBe(true)
    expect(
      within(fs).getByText(en('delete-file-in-use', 'embed-test')),
    ).toBeTruthy()
    expect(within(fs).queryByText(en('delete-file-outside'))).toBeNull()
  })
}

// ── 48.27: no files, not here, unread ───────────────────────────────────

for (const s of SURFACES) {
  test(`48.27 (${s.name}): an empty list reads delete-files-none as a plain paragraph, with no fieldset, and Delete deletes the profile alone`, async () => {
    const { bff, main } = await start(s, { modelProfileFiles: files([]) })
    const group = await confirm(s, main)
    const none = await within(group).findByText(en('delete-files-none'))
    expect(none.tagName).toBe('P')
    expect(none.classList.contains('muted')).toBe(true)
    expect(within(group).queryByRole('group', { name: LEGEND })).toBeNull()
    expect(text(groupStatus(group))).toBe('')
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await waitFor(() => expect(deletes(bff)).toEqual([s.route]))
  })

  test(`48.27 (${s.name}): a 422 not-on-this-os reads delete-files-not-here, with no fieldset, and Delete deletes the profile alone`, async () => {
    const { bff, main } = await start(s, {
      modelProfileFiles: reply(422, { key: 'not-on-this-os', args: [] }),
    })
    const group = await confirm(s, main)
    await within(group).findByText(en('delete-files-not-here'))
    expect(within(group).queryByRole('group', { name: LEGEND })).toBeNull()
    expect(text(groupStatus(group))).toBe('')
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await waitFor(() => expect(deletes(bff)).toEqual([s.route]))
  })

  const unread: [string, () => Promise<Response>][] = [
    ['a 401', async () => reply(401, { key: 'session-required', args: [] })],
    [
      'a 404',
      async () => reply(404, { key: 'no-model-profile-named', args: [s.id] }),
    ],
    ['a 503', async () => reply(503, { key: 'client-unavailable', args: [] })],
    [
      'a network failure',
      () => Promise.reject(new TypeError('Failed to fetch')),
    ],
  ]
  for (const [label, answer] of unread) {
    test(`48.27 (${s.name}): ${label} on the read reads delete-files-unread, with no fieldset, and Delete deletes the profile alone`, async () => {
      const { bff, main } = await start(s, { modelProfileFiles: answer })
      const group = await confirm(s, main)
      await within(group).findByText(en('delete-files-unread'))
      expect(within(group).queryByRole('group', { name: LEGEND })).toBeNull()
      expect(text(groupStatus(group))).toBe('')
      fireEvent.click(confirmIn(group, 'confirm-delete'))
      await waitFor(() => expect(deletes(bff)).toEqual([s.route]))
    })
  }
}

// ── 48.28: keyboard and focus ───────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.28 (${s.name}): the focus opens on Cancel, and Tab reaches each enabled box in order, then Delete, then Cancel`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_IN_USE, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const cancel = confirmIn(group, 'confirm-cancel')
    expect(document.activeElement).toBe(cancel)
    const boxModel = within(fs).getByRole('checkbox', {
      name: (n) => n.includes(MODEL_BASE),
    })
    const boxDraft = within(fs).getByRole('checkbox', {
      name: (n) => n.includes(DRAFT_BASE),
    })
    const order = [
      ...group.querySelectorAll<HTMLElement>('input[type="checkbox"], button'),
    ].filter((el) => !(el as HTMLButtonElement | HTMLInputElement).disabled)
    expect(order).toHaveLength(4)
    expect(order[0]).toBe(boxModel)
    expect(order[1]).toBe(boxDraft)
    expect(order[2]).toBe(confirmIn(group, 'confirm-delete'))
    expect(order[3]).toBe(cancel)
  })

  test(`48.28 (${s.name}): a box is a native checkbox, so Space ticks it, and Escape closes the confirm from the box`, async () => {
    const { bff, main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const box = within(fs).getByRole('checkbox', {
      name: (n) => n.includes(MODEL_BASE),
    }) as HTMLInputElement
    expect(box.type).toBe('checkbox')
    fireEvent.click(box)
    expect(box.checked).toBe(true)
    fireEvent.keyDown(box, { key: 'Escape' })
    await waitFor(() =>
      expect(
        within(main).queryByRole('group', {
          name: (n) => n.startsWith(s.prefix),
        }),
      ).toBeNull(),
    )
    expect(deletes(bff)).toEqual([])
  })
}

// ── 48.29: the request ──────────────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.29 (${s.name}): Delete with boxes ticked sends the ticked roles joined by a comma, in the order model, mmproj, draft`, async () => {
    const { bff, main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    // The draft is ticked first: the order of the query is the roles', not the clicks'.
    fireEvent.click(await fileBox(group, DRAFT_BASE))
    fireEvent.click(
      within(fs).getByRole('checkbox', { name: (n) => n.includes(MODEL_BASE) }),
    )
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await waitFor(() =>
      expect(deletes(bff)).toEqual([`${s.route}?files=model,draft`]),
    )
  })

  test(`48.29 (${s.name}): Delete with no box ticked sends today's request, with no query`, async () => {
    const { bff, main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW, DRAFT_ROW]),
    })
    const group = await confirm(s, main)
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await waitFor(() => expect(deletes(bff)).toEqual([s.route]))
  })
}

// ── 48.30: the done line ────────────────────────────────────────────────

for (const s of SURFACES) {
  test(`48.30 (${s.name}): a 200 with removed files reads model-profile-deleted-with-files, with the name, the count and the sum of the sizes`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW]),
      modelProfileDeleteWithFiles: () =>
        reply(200, {
          running: [],
          notConverged: [],
          removed: [
            { path: MODEL_PATH, size: MODEL_ROW.size },
            { path: VISION_PATH, size: VISION_ROW.size },
          ],
          kept: [],
          failed: [],
          outside: [],
        }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, MODEL_BASE))
    fireEvent.click(await fileBox(group, VISION_BASE))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await within(main).findByText(
      en('model-profile-deleted-with-files', s.id, '2', '49.8 GiB'),
    )
  })

  test(`48.30 (${s.name}): a 204 without files keeps the plain done line of the surface`, async () => {
    const { main } = await start(s, { modelProfileFiles: files([MODEL_ROW]) })
    const group = await confirm(s, main)
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await within(main).findByText(s.plainDone)
  })

  test(`48.30 (${s.name}): failed files read delete-files-failed in a paragraph with role alert, the base names joined by a comma`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW]),
      modelProfileDeleteWithFiles: () =>
        reply(200, {
          running: [],
          notConverged: [],
          removed: [],
          kept: [],
          failed: [{ path: MODEL_PATH }, { path: VISION_PATH }],
          outside: [],
        }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, MODEL_BASE))
    fireEvent.click(await fileBox(group, VISION_BASE))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    const alert = await within(main).findByText(
      en('delete-files-failed', `${MODEL_BASE}, ${VISION_BASE}`),
    )
    expect(alert.tagName).toBe('P')
    expect(alert.getAttribute('role')).toBe('alert')
  })
}

test('48.30 (list): the row goes once its profile is deleted with its files', async () => {
  const { main } = await start(LIST, {
    modelProfileFiles: files([MODEL_ROW]),
    modelProfileDeleteWithFiles: () =>
      reply(200, {
        running: [],
        notConverged: [],
        removed: [{ path: MODEL_PATH, size: MODEL_ROW.size }],
        kept: [],
        failed: [],
        outside: [],
      }),
  })
  const group = await confirm(LIST, main)
  fireEvent.click(await fileBox(group, MODEL_BASE))
  fireEvent.click(confirmIn(group, 'confirm-delete'))
  await within(main).findByText(
    en('model-profile-deleted-with-files', OLD, '1', '49.0 GiB'),
  )
  await waitFor(() =>
    expect(
      within(main).queryByRole('button', {
        name: en('model-profiles-delete-row', OLD),
      }),
    ).toBeNull(),
  )
})

// ── 48.31: a file shared meanwhile ──────────────────────────────────────

for (const s of SURFACES) {
  test(`48.31 (${s.name}): a 409 model-profile-file-shared names the file in the group's alert, keeps the group open, reads the files again and leaves the focus on Delete`, async () => {
    let reads = 0
    const { bff, main } = await start(s, {
      modelProfileFiles: () => {
        reads += 1
        return files(
          reads === 1 ? [MODEL_ROW, VISION_ROW] : [MODEL_ROW, VISION_IN_USE],
        )
      },
      modelProfileDeleteWithFiles: () =>
        reply(409, { key: 'model-profile-file-shared', args: [VISION_PATH] }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, VISION_BASE))
    const del = confirmIn(group, 'confirm-delete')
    del.focus()
    fireEvent.click(del)
    const alert = await within(group).findByText(
      en('api-model-profile-file-shared', VISION_BASE),
    )
    expect(alert.getAttribute('role')).toBe('alert')
    expect(
      within(main).getByRole('group', { name: (n) => n.startsWith(s.prefix) }),
    ).toBe(group)
    await waitFor(() => expect(reads).toBe(2))
    await waitFor(() =>
      expect(
        (
          within(group).getByRole('checkbox', {
            name: (n) => n.includes(VISION_BASE),
          }) as HTMLInputElement
        ).disabled,
      ).toBe(true),
    )
    expect(document.activeElement).toBe(del)
    expect(bff.to('DELETE', `${s.route}?files=mmproj`)).toHaveLength(1)
  })
}

// ── 112 SA112.14, SA112.15: the refusal lists the profiles ──────────────

for (const s of SURFACES) {
  test(`112 SA112.15 (${s.name}): a 409 with the other profiles one per value draws a p and a list of one li per profile, a name with a comma whole, an empty value skipped`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW]),
      modelProfileDeleteWithFiles: () =>
        reply(409, {
          key: 'model-profile-file-shared',
          args: [VISION_PATH, 'coder', '', 'c-three, d'],
        }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, VISION_BASE))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    const alert = await within(group).findByRole('alert')
    expect(alert.tagName).toBe('DIV')
    const p = alert.querySelector('p')
    expect(p?.textContent).toBe(
      en('api-model-profile-file-shared-by', VISION_BASE),
    )
    expect(p?.nextElementSibling?.tagName).toBe('UL')
    expect(
      Array.from(alert.querySelectorAll('li')).map((li) => li.textContent),
    ).toEqual(['coder', 'c-three, d'])
    // 113 RA113.8: p, ul, then a second p with the next step (a confirm with boxes).
    expect(Array.from(alert.children).map((c) => c.tagName)).toEqual([
      'P',
      'UL',
      'P',
    ])
    expect(alert.lastElementChild?.textContent).toBe(
      en('api-model-profile-file-shared-next'),
    )
  })

  test(`112 SA112.14 (${s.name}): one other profile is a list of one`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW]),
      modelProfileDeleteWithFiles: () =>
        reply(409, {
          key: 'model-profile-file-shared',
          args: [VISION_PATH, 'coder'],
        }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, VISION_BASE))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    const alert = await within(group).findByRole('alert')
    expect(alert.querySelectorAll('li')).toHaveLength(1)
    expect(alert.querySelector('li')?.textContent).toBe('coder')
  })
}

// ── 48.32: the other answers are unchanged ──────────────────────────────

for (const s of SURFACES) {
  test(`48.32 (${s.name}): a 409 model-profile-assigned with files shows its own refusal, as the plain delete does`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW, VISION_ROW]),
      modelProfileDeleteWithFiles: () =>
        reply(409, {
          key: 'model-profile-assigned',
          args: [s.id, 'coder'],
        }),
    })
    const group = await confirm(s, main)
    fireEvent.click(await fileBox(group, VISION_BASE))
    fireEvent.click(confirmIn(group, 'confirm-delete'))
    await within(group).findByText(
      en('api-model-profile-assigned', s.id, 'coder'),
    )
    expect(
      within(group).queryByText(
        en('api-model-profile-file-shared', VISION_BASE),
      ),
    ).toBeNull()
  })
}

// ── 48.33: layout (the measurable parts) ────────────────────────────────

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

/** The declarations of every rule whose selector names `.delete-files`. */
function deleteFilesDeclarations(): string[] {
  const css = CSS.replace(/\/\*[\s\S]*?\*\//g, '')
  const blocks = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  return blocks.filter((m) => m[1]!.includes('.delete-files')).map((m) => m[2]!)
}

test('48.33: the fieldset sits --space-3 under the question and --space-3 above the buttons', () => {
  const decls = deleteFilesDeclarations().join(';')
  const above =
    /(?:^|[;\s])(?:margin-top|margin-block-start|margin-block|margin)\s*:[^;]*var\(--space-3\)/
  const below =
    /(?:^|[;\s])(?:margin-bottom|margin-block-end|margin-block|margin)\s*:[^;]*var\(--space-3\)/
  expect(decls).toMatch(above)
  expect(decls).toMatch(below)
})

test('48.33: a long base name wraps, the label text breaking anywhere (overflow-wrap: anywhere on the label span)', () => {
  expect(deleteFilesDeclarations().join(';')).toMatch(
    /overflow-wrap\s*:\s*anywhere/,
  )
})

for (const s of SURFACES) {
  test(`48.33 (${s.name}): the fieldset comes after the question and before the buttons`, async () => {
    const { main } = await start(s, {
      modelProfileFiles: files([MODEL_ROW]),
    })
    const group = await confirm(s, main)
    const fs = await fileList(group)
    const question = within(group).getByText(s.literalQuestion)
    const del = confirmIn(group, 'confirm-delete')
    // DOCUMENT_POSITION_FOLLOWING = 4
    expect(question.compareDocumentPosition(fs) & 4).toBe(4)
    expect(fs.compareDocumentPosition(del) & 4).toBe(4)
  })
}

// ── Brief 48 designer review D1, D3, D4 ─────────────────────────────────

/** The top-level rules of index.css (outside every at-rule: they apply at
 *  every width and height). */
const TOP = rulesOf(CSS).filter((r) => !r.inAt)

test('48.27 (list): a top-level rule shows the muted lines of a confirm row, and wins over the rule that hides the Engine line (brief 48 designer review D1)', () => {
  const HIDE = '.model-profiles td:first-child .muted'
  const hide = TOP.find((r) => parts(r.selector).includes(HIDE))
  expect(hide, 'the rule that hides the line').toBeDefined()
  expect(declOf(hide!.body, 'display')).toBe('none')
  const shows = TOP.flatMap((r) =>
    parts(r.selector)
      .filter((p) => p.includes('confirm-row') && p.includes('.muted'))
      .filter(() => (declOf(r.body, 'display') ?? 'none') !== 'none')
      .map((p) => p),
  )
  expect(shows, 'a rule shows the muted lines of a confirm row').not.toEqual([])
  expect(
    shows.some((p) => beats(p, HIDE)),
    'the show rule has the higher specificity',
  ).toBe(true)
})

test('48.25 (list): the in-use reason is part of the checkbox name in the list, and is the label text of the row (brief 48 designer review D1)', async () => {
  const { main } = await start(LIST, {
    modelProfileFiles: files([VISION_IN_USE]),
  })
  const group = await confirm(LIST, main)
  const reason = en('delete-file-in-use-many')
  const vision = await fileBox(group, VISION_BASE)
  expect(
    within(group).getByRole('checkbox', { name: (n) => n.includes(reason) }),
  ).toBe(vision)
  expect(vision.closest('label')?.textContent ?? '').toContain(reason)
})

test('113 RA113.1 (list): one user keeps the line in the label with no list; a name holding a comma is one item of the list', async () => {
  const one = await start(LIST, {
    modelProfileFiles: files([VISION_IN_USE_OUTSIDE]),
  })
  const g1 = await confirm(LIST, one.main)
  await fileBox(g1, VISION_BASE)
  expect(g1.querySelector('fieldset ul'), 'one user: no list').toBeNull()
  cleanup()
  const many = await start(LIST, {
    modelProfileFiles: files([
      { ...VISION_ROW, usedBy: ['embed, test', 'coder'] },
    ]),
  })
  const g2 = await confirm(LIST, many.main)
  const box = await fileBox(g2, VISION_BASE)
  const list = box.closest('label')!.nextElementSibling as HTMLElement
  expect(
    Array.from(list.querySelectorAll('li')).map((li) => li.textContent),
  ).toEqual(['embed, test', 'coder'])
})

test('48.33 (page): while the Save bar holds the file list, the bar carries save-bar-files (brief 48 designer review D3)', async () => {
  const { main } = await start(PAGE, { modelProfileFiles: files([MODEL_ROW]) })
  const group = await confirm(PAGE, main)
  const fs = await fileList(group)
  const bar = fs.closest<HTMLElement>('.save-bar')
  expect(bar, 'the list sits in the Save bar').not.toBeNull()
  expect(bar!.classList.contains('save-bar-files')).toBe(true)
})

test('48.33 (page): with no file list the Save bar does not carry save-bar-files (brief 48 designer review D3)', async () => {
  const { main } = await start(PAGE, { modelProfileFiles: files([]) })
  const group = await confirm(PAGE, main)
  await within(group).findByText(en('delete-files-none'))
  const bar = main.querySelector<HTMLElement>('.save-bar')
  expect(bar, 'the Save bar').not.toBeNull()
  expect(bar!.classList.contains('save-bar-files')).toBe(false)
})

test('48.33 (page): a top-level rule makes the Save bar static while it carries save-bar-files, and it outranks the sticky .save-bar rule (brief 48 designer review D3)', () => {
  const rule = TOP.find((r) =>
    parts(r.selector).some((p) => p.includes('.save-bar-files')),
  )
  expect(rule, 'a rule for save-bar-files').toBeDefined()
  expect(declOf(rule!.body, 'position')).toBe('static')
  const sel = parts(rule!.selector).find((p) => p.includes('.save-bar-files'))!
  expect(beats(sel, '.save-bar'), 'more specific than .save-bar').toBe(true)
})

test('48.33 (page): when the file list arrives the focused Cancel is scrolled into view with block nearest (brief 48 designer review D3)', async () => {
  const gate = deferred()
  const { main } = await start(PAGE, { modelProfileFiles: () => gate.promise })
  const group = await confirm(PAGE, main)
  const cancel = confirmIn(group, 'confirm-cancel')
  cancel.focus()
  const scroll = vi.fn()
  cancel.scrollIntoView = scroll
  await act(async () => {
    gate.resolve(files([MODEL_ROW]))
  })
  await fileList(group)
  expect(document.activeElement, 'Cancel keeps the focus').toBe(cancel)
  expect(scroll).toHaveBeenCalledWith({ block: 'nearest' })
})

const FILE_ROW = 'fieldset.delete-files label.check'

test('48.33 (brief 48 designer review D4): a file row is a grid of an auto box column and a text column, aligned to the start', () => {
  const rule = TOP.find((r) => parts(r.selector).includes(FILE_ROW))
  expect(rule, 'the file row rule').toBeDefined()
  expect(declOf(rule!.body, 'display')).toBe('grid')
  expect(
    (declOf(rule!.body, 'grid-template-columns') ?? '').replace(/\s/g, ''),
  ).toBe('autominmax(0,1fr)')
  expect(declOf(rule!.body, 'column-gap')).toBe('var(--space-2)')
  expect(declOf(rule!.body, 'align-items')).toBe('start')
})

test('48.33 (brief 48 designer review D4): the file row box has a 3px top margin', () => {
  const box = TOP.find((r) => parts(r.selector).includes(`${FILE_ROW} > input`))
  expect(box, 'the box rule').toBeDefined()
  expect(declOf(box!.body, 'margin-top')).toBe('3px')
})

test('48.33 (brief 48 designer review D4): the reason of a file row sits in the second column', () => {
  const reason = TOP.find((r) =>
    parts(r.selector).includes(`${FILE_ROW} > span + span`),
  )
  expect(reason, 'the reason rule').toBeDefined()
  expect(declOf(reason!.body, 'grid-column')).toBe('2')
})

test('48.33 (brief 48 designer review D4): no rule of the file rows keeps flex-wrap', () => {
  const rows = TOP.filter((r) =>
    parts(r.selector).some(
      (p) => p.includes('delete-files') && p.includes('check'),
    ),
  )
  expect(rows.length, 'the file row rules are in the sheet').toBeGreaterThan(0)
  for (const r of rows)
    expect(declOf(r.body, 'flex-wrap'), r.selector).toBeUndefined()
})
