// Brief 99b (S8d8b, fe/briefs/99b-strata-delete-copy.md, 99b.1 to 99b.12): the
// offer on a done Strata prepare row to delete the llama.cpp copy it was made
// from (PrepareDone.tsx), and the llama.cpp model page's kept line (99b.9).
// "99b.n" names the criterion. The fixtures are those of prepare99.tsx; the row
// is the Strata job of GET /api/downloads with its `source` (api-contract.md).
// 99b.10 (the strings) is the `1a strings` check of App.test.tsx; 99b.11's tab
// order and 99b.12's UX states are not in jsdom (the UX check and the designer).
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
import type { Job } from './DownloadPanel.tsx'
import { fileSize } from './ModelSource.tsx'
import { instanceProfileHref } from './route.ts'
import {
  deferred,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import {
  ENGINES_TWO,
  hintOf,
  LLAMA,
  LLAMA_NAME,
  MODEL_POOL,
  modelPage,
  NAMES,
  PROFILE,
} from './test/prepare99.tsx'

const JOB = 'pr00000001'
/** The Strata model profile the prepare made (the done row's name). */
const NAME = 'qwen-pack'
/** The new Strata model profile's id (the done row's profile). */
const PROFILE_NEW = 'ab12cd34'
const GIB2 = 2147483648
/** The confirm group's name since 107.7: the question, then the warning (both ids of its aria-labelledby). */
const COPY_GROUP = `${en('prepare-copy-question', LLAMA_NAME, fileSize(GIB2))} ${en('prepare-copy-undone')}`
const MODEL_PATH = '/var/lib/private-ai/models/qwen.gguf'
const MMPROJ_PATH = '/var/lib/private-ai/models/mmproj.gguf'
const SHARED_PATH = '/var/lib/private-ai/models/shared.gguf'

/** The llama.cpp copy's model file, free: 2 GiB, linked by its profile only. */
const MODEL_ROW = {
  role: 'model',
  path: MODEL_PATH,
  shards: 1,
  size: GIB2,
  usedBy: [],
  deletable: true,
}
/** A vision projector the llama.cpp profile also names: kept on disk (99b.12). */
const MMPROJ_ROW = {
  role: 'mmproj',
  path: MMPROJ_PATH,
  shards: 1,
  size: 899678208,
  usedBy: [],
  deletable: true,
}

/** The 200 body of GET /api/profiles/model/{id}/files. */
function files(rows: object[]): Response {
  return reply(200, { files: rows })
}

/** The 200 body of DELETE ...?files=model that removed `removed`. */
function deleted(
  removed: { path: string; size: number }[],
  strataKept: string[] = [],
): Response {
  return reply(200, {
    running: [],
    notConverged: [],
    removed,
    kept: [],
    failed: [],
    outside: [],
    strataKept,
  })
}

/** A Strata job row of GET /api/downloads, with `source` the llama.cpp id. */
function jobRow(state: string, extra: Record<string, unknown> = {}): Job {
  return {
    job: JOB,
    state,
    name: NAME,
    repo: '',
    done: 1,
    total: 2,
    profile: null,
    error: null,
    engine: 'strata',
    phase: null,
    shadow: null,
    source: LLAMA,
    ...extra,
  }
}

/** The rows GET /api/downloads answers; a test changes them between reads. */
let jobs: Job[] = []

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  jobs = [jobRow('running')]
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** Lets a poll of 2 s run (fake timers) and the reads it starts settle. */
async function tick(ms = 2000) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The Strata panel of the Download panel: the section of its h2. */
async function panelOf(main: HTMLElement): Promise<HTMLElement> {
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('prepare-panel-title'),
  })
  const panel = heading.closest('section')
  expect(panel, 'the h2 sits in a section').not.toBeNull()
  return panel as HTMLElement
}

/**
 * The Models list with the Strata job seen running, then read as done: the
 * panel shows a done row only after a running one (48.17). Returns the page,
 * its panel and the done row's scope (the panel).
 */
async function doneOffer(
  options: BffOptions = {},
  extra: Record<string, unknown> = {},
) {
  startAt('#/profiles/model')
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    downloads: () => reply(200, { jobs }),
    modelProfileFiles: () => files([MODEL_ROW]),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  const panel = await panelOf(main)
  jobs = [jobRow('done', { profile: PROFILE_NEW, ...extra })]
  await tick()
  return { bff, main, panel }
}

/** The paragraph whose whole text is `text`, once it is drawn. */
async function paragraphOf(scope: HTMLElement, text: string) {
  await waitFor(() => {
    const found = [...scope.querySelectorAll('p')].find(
      (p) => p.textContent === text,
    )
    if (found === undefined) throw new Error(`no paragraph reads "${text}"`)
  })
  return [...scope.querySelectorAll('p')].find(
    (p) => p.textContent === text,
  ) as HTMLElement
}

function offerButton(panel: HTMLElement): HTMLElement {
  return within(panel).getByRole('button', { name: en('prepare-copy-delete') })
}

/** The GET answers of the llama.cpp copy's file read, by the bff's own log. */
function readsOf(bff: ReturnType<typeof fakeBff>) {
  return bff.calls.filter(
    (c) =>
      c.method === 'GET' && c.path === `/api/profiles/model/${LLAMA}/files`,
  )
}

function deletesOf(bff: ReturnType<typeof fakeBff>): string[] {
  return bff.calls.filter((c) => c.method === 'DELETE').map((c) => c.path)
}

/** Presses the offer's button and returns the confirm group it opens. */
async function openConfirm(main: HTMLElement, panel: HTMLElement) {
  press(offerButton(panel))
  return within(main).findByRole('group', {
    name: COPY_GROUP,
  })
}

// ── 99b.1: when the offer is drawn at all ───────────────────────────────

test('99b.1: a done Strata row with no source draws no offer and reads no llama.cpp profile', async () => {
  const { bff, panel } = await doneOffer({}, { source: null })
  await tick()
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
  expect(
    bff.calls.filter(
      (c) => c.method === 'GET' && c.path.startsWith('/api/profiles/model/'),
    ),
  ).toEqual([])
})

// ── Brief 121 NB8c: the offer once a prepare adds a form to the same profile ──

test('121 MP121.16: a done row whose profile is its source draws no copy offer and reads no copy', async () => {
  const { bff, panel } = await doneOffer({}, { profile: LLAMA })
  await tick()
  await waitFor(() =>
    expect(panel.textContent).toContain(en('prepare-done', NAME)),
  )
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
  expect(panel.textContent).not.toContain(
    en('prepare-copy-reading', LLAMA_NAME),
  )
  expect(readsOf(bff), 'the files are not read').toHaveLength(0)
  expect(
    bff.documents.map((c) => c.path),
    'nor the document',
  ).toEqual([])
})

test('121 MP121.17: the offer reads the copy by its document, never the retired route', async () => {
  const { bff, panel } = await doneOffer()
  await waitFor(() => expect(offerButton(panel)).toBeTruthy())
  expect(bff.documents.map((c) => c.path)).toEqual([
    `/api/profiles/model/${LLAMA}/document`,
  ])
  expect(
    bff.calls.filter(
      (c) => c.path === `/api/profiles/model/${LLAMA}` && c.via === undefined,
    ),
  ).toEqual([])
})

// ── 99b.2: the reads, and what a failed read draws (failure paths first) ─

test('99b.2: a 404 on the profile read draws no offer and no alert', async () => {
  const { bff, panel } = await doneOffer({
    modelProfile: () => reply(404, { key: 'no-model-profile-named', args: [] }),
  })
  // The read happened (red until the offer reads the profile).
  await waitFor(() =>
    expect(
      bff.calls.some(
        (c) => c.method === 'GET' && c.path === `/api/profiles/model/${LLAMA}`,
      ),
    ).toBe(true),
  )
  await tick()
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
  expect(within(panel).queryByRole('alert')).toBeNull()
})

for (const [label, answer] of [
  ['a files read with no model role', () => files([MMPROJ_ROW])],
  ['a failed files read', () => reply(500)],
] as const) {
  test(`99b.2: ${label} draws no offer and no alert`, async () => {
    const { bff, panel } = await doneOffer({ modelProfileFiles: answer })
    // The read happened (red until the offer reads the files).
    await waitFor(() => expect(readsOf(bff)).toHaveLength(1))
    await tick()
    expect(
      within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
    ).toBeNull()
    expect(within(panel).queryByRole('alert')).toBeNull()
  })
}

test('99b.2: the copy is read once when the row is drawn, a poll does not read it again', async () => {
  const { bff } = await doneOffer()
  await waitFor(() => expect(readsOf(bff)).toHaveLength(1))
  await tick(4000)
  expect(readsOf(bff)).toHaveLength(1)
})

test('99b.2: while the copy is read, a muted line says so, with no live region', async () => {
  const held = deferred()
  const { panel } = await doneOffer({ modelProfileFiles: () => held.promise })
  const line = await paragraphOf(panel, en('prepare-copy-reading', LLAMA_NAME))
  expect(line.className).toContain('muted')
  expect(line.closest('[role="status"],[role="alert"],[aria-live]')).toBeNull()
})

// ── 99b.8: refusals of the delete ───────────────────────────────────────

test('99b.8: a 409 model-profile-assigned on Delete (raced) shows the alert, and the offer turns blocked', async () => {
  let reads = 0
  const { main, panel } = await doneOffer({
    modelProfile: () => {
      reads += 1
      return reply(200, {
        ...modelProfileDoc({}, { id: LLAMA }),
        usedBy: reads === 1 ? [] : [PROFILE],
      })
    },
    modelProfileDeleteWithFiles: () =>
      reply(409, { key: 'model-profile-assigned', args: [LLAMA, 'Strata'] }),
  })
  press(offerButton(panel))
  const group = await within(main).findByRole('group', {
    name: COPY_GROUP,
  })
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toBe(
    en('api-model-profile-assigned', LLAMA, 'Strata'),
  )
  await paragraphOf(panel, en('prepare-copy-blocked', 'Strata', LLAMA_NAME))
  await waitFor(() => expect(offerButton(panel)).toBe(document.activeElement))
  expect(offerButton(panel).getAttribute('aria-disabled')).toBe('true')
})

test('99b.8: a 409 model-profile-file-shared shows its alert, and the copy is read again', async () => {
  const { bff, main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(409, { key: 'model-profile-file-shared', args: [MODEL_PATH] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toBe(
    en('api-model-profile-file-shared', 'qwen.gguf'),
  )
  await waitFor(() => expect(readsOf(bff)).toHaveLength(2))
})

test('99b.8: a 404 no-model-profile-named on Delete draws the muted "already gone" line, with no alert', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(404, { key: 'no-model-profile-named', args: [] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const gone = await paragraphOf(panel, en('prepare-copy-gone', LLAMA_NAME))
  expect(gone.className).toContain('muted')
  expect(within(panel).queryByRole('alert')).toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(gone))
})

test('99b.8: a 5xx on Delete shows the generic alert, closes the confirm and leaves the offer usable', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () => reply(500),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toBe(en('request-failed'))
  await waitFor(() =>
    expect(
      within(main).queryByRole('group', {
        name: COPY_GROUP,
      }),
    ).toBeNull(),
  )
  expect(offerButton(panel).getAttribute('aria-disabled')).not.toBe('true')
  expect(offerButton(panel).hasAttribute('disabled')).toBe(false)
})

test('99b.8: a 422 not-on-this-os on Delete shows the generic alert with the key', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(422, { key: 'not-on-this-os', args: [] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toBe(en('api-other', 'not-on-this-os'))
})

// ── 99b.4 and 99b.5: the offer that is not drawn as a button ────────────

test('99b.4: a copy an instance profile lists draws the button disabled and focusable, the reason as links, and a click sends nothing', async () => {
  const { bff, panel } = await doneOffer({
    modelProfile: () =>
      reply(200, modelProfileDoc({}, { id: LLAMA, usedBy: [PROFILE] })),
  })
  const reason = await paragraphOf(
    panel,
    en('prepare-copy-blocked', 'Strata', LLAMA_NAME),
  )
  expect(
    within(reason).getByRole('link', { name: 'Strata' }).getAttribute('href'),
  ).toBe(instanceProfileHref(PROFILE))
  const button = offerButton(panel)
  expect(button.getAttribute('aria-disabled')).toBe('true')
  expect(button.hasAttribute('disabled')).toBe(false)
  expect(hintOf(button)).toBe(reason.textContent)
  press(button)
  await tick()
  expect(deletesOf(bff)).toEqual([])
  expect(document.activeElement).toBe(button)
})

test('99b.5: a copy another profile keeps draws no button, and the kept line gives the reason', async () => {
  const { panel } = await doneOffer({
    modelProfileFiles: () => files([{ ...MODEL_ROW, usedBy: ['embed-test'] }]),
  })
  await paragraphOf(
    panel,
    en('prepare-copy-kept', en('delete-file-in-use', 'embed-test')),
  )
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
})

test('113 RA113.2: a copy two profiles keep says prepare-copy-kept-many in a p, then a list of the names, one a name with a comma', async () => {
  const { panel } = await doneOffer({
    modelProfileFiles: () =>
      files([{ ...MODEL_ROW, usedBy: ['embed, test', 'coder'] }]),
  })
  const line = await paragraphOf(panel, en('prepare-copy-kept-many'))
  const list = line.nextElementSibling as HTMLElement
  expect(list?.tagName).toBe('UL')
  expect(
    Array.from(list.querySelectorAll('li')).map((li) => li.textContent),
  ).toEqual(['embed, test', 'coder'])
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
})

test('99b.5: a copy outside the models folder draws no button, and the kept line gives the reason', async () => {
  const { panel } = await doneOffer({
    modelProfileFiles: () => files([{ ...MODEL_ROW, deletable: false }]),
  })
  await paragraphOf(panel, en('prepare-copy-kept', en('delete-file-outside')))
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
})

// ── 99b.6: the confirm in place ─────────────────────────────────────────

test('99b.6 (amended by 106.17): the offer opens a labelled confirm in its place, focus on Delete, the offer sentence not drawn while it is open', async () => {
  const { main, panel } = await doneOffer()
  const offerText = en('prepare-copy-offer', LLAMA_NAME, fileSize(GIB2))
  await paragraphOf(panel, offerText)
  const group = await openConfirm(main, panel)
  await waitFor(() =>
    expect(document.activeElement).toBe(
      within(group).getByRole('button', { name: en('confirm-delete') }),
    ),
  )
  expect(
    within(group).getByRole('button', { name: en('confirm-cancel') }),
  ).toBeTruthy()
  expect(
    [...panel.querySelectorAll('p')].some((p) => p.textContent === offerText),
    'the offer sentence is removed, not hidden (106.17)',
  ).toBe(false)
})

test('99b.6: Cancel closes the confirm and returns focus to the offer button', async () => {
  const { main, panel } = await doneOffer()
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-cancel') }))
  await waitFor(() =>
    expect(
      within(main).queryByRole('group', {
        name: COPY_GROUP,
      }),
    ).toBeNull(),
  )
  await waitFor(() => expect(document.activeElement).toBe(offerButton(panel)))
})

test('99b.6: Escape closes the confirm and returns focus to the offer button', async () => {
  const { main, panel } = await doneOffer()
  await openConfirm(main, panel)
  await waitFor(() =>
    expect((document.activeElement as HTMLElement).textContent).toBe(
      en('confirm-delete'),
    ),
  )
  fireEvent.keyDown(document.activeElement as Element, { key: 'Escape' })
  await waitFor(() =>
    expect(
      within(main).queryByRole('group', {
        name: COPY_GROUP,
      }),
    ).toBeNull(),
  )
  await waitFor(() => expect(document.activeElement).toBe(offerButton(panel)))
})

test('99b.6: a poll does not close the confirm', async () => {
  const { main, panel } = await doneOffer()
  const group = await openConfirm(main, panel)
  await tick(4000)
  expect(group.isConnected).toBe(true)
})

// ── 99b.7: the delete and its results ───────────────────────────────────

test('99b.7: Delete sends files=model alone, and the done line names the sum of the removed sizes, focus on it', async () => {
  const { bff, main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      deleted([{ path: MODEL_PATH, size: GIB2 }]),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const done = await paragraphOf(
    panel,
    en('prepare-copy-deleted', LLAMA_NAME, fileSize(GIB2)),
  )
  expect(done.getAttribute('role')).toBe('status')
  await waitFor(() => expect(document.activeElement).toBe(done))
  expect(
    within(panel).queryByRole('button', { name: en('prepare-copy-delete') }),
  ).toBeNull()
  expect(deletesOf(bff)).toEqual([`/api/profiles/model/${LLAMA}?files=model`])
})

test('99b.7: a non-empty strataKept adds the Strata kept line after the done line, its names by base name', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      deleted([{ path: MODEL_PATH, size: GIB2 }], [SHARED_PATH]),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const done = await paragraphOf(
    panel,
    en('prepare-copy-deleted', LLAMA_NAME, fileSize(GIB2)),
  )
  const kept = await paragraphOf(
    panel,
    en('prepare-copy-strata-kept', 'shared.gguf'),
  )
  expect(
    kept.querySelector('span.mono')?.textContent,
    'the names sit in span.mono',
  ).toBe('shared.gguf')
  expect(
    done.compareDocumentPosition(kept) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('99b.7: a non-empty failed list shows the failed-files alert', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(200, {
        running: [],
        notConverged: [],
        removed: [],
        kept: [],
        failed: [{ path: MODEL_PATH }],
        outside: [],
        strataKept: [],
      }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.textContent).toBe(en('delete-files-failed', 'qwen.gguf'))
})

// ── 99b.12: the decided point, the files the delete keeps ───────────────

test('99b.12: the confirm names the other files the copy has as also kept on disk', async () => {
  const { main, panel } = await doneOffer({
    modelProfileFiles: () => files([MODEL_ROW, MMPROJ_ROW]),
  })
  const group = await openConfirm(main, panel)
  const also = await paragraphOf(
    group,
    en('prepare-copy-also-kept', 'mmproj.gguf'),
  )
  expect(also.className).toContain('muted')
})

// ── 99b.3: the offer ready ──────────────────────────────────────────────

test('99b.3: a copy nothing else uses draws the offer with its size, and the button after the links', async () => {
  const { panel } = await doneOffer()
  await paragraphOf(panel, en('prepare-copy-offer', LLAMA_NAME, fileSize(GIB2)))
  const button = offerButton(panel)
  expect(button.getAttribute('aria-disabled')).not.toBe('true')
  const open = within(panel).getByRole('link', {
    name: en('prepare-open-profile', NAME),
  })
  expect(
    open.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

// ── 99b.9: the llama.cpp model page ─────────────────────────────────────

test('99b.9: the llama.cpp page shows the Strata kept line after its done line', async () => {
  const { main } = await modelPage({
    modelProfileFiles: () => files([MODEL_ROW]),
    modelProfileDeleteWithFiles: () =>
      deleted([{ path: MODEL_PATH, size: GIB2 }], [SHARED_PATH]),
  })
  press(
    await within(main).findByRole('button', {
      name: en('model-profile-delete'),
    }),
  )
  const group = await within(main).findByRole('group', {
    name: (n) => n.startsWith('Delete the model profile'),
  })
  fireEvent.click(
    await within(group).findByRole('checkbox', {
      name: (n) => n.includes('qwen.gguf'),
    }),
  )
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const done = await within(main).findByText(
    en('model-profile-deleted-with-files', 'Qwen 27B', '1', fileSize(GIB2)),
  )
  const kept = await paragraphOf(
    main,
    en('model-profile-strata-kept', 'shared.gguf'),
  )
  expect(kept.querySelector('span.mono')?.textContent).toBe('shared.gguf')
  expect(
    done.compareDocumentPosition(kept) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

// ── Reviewer pins (S8d8b review) ────────────────────────────────────────

test('99b.8: a 409 model-profile-file-shared whose re-read turns the copy kept moves focus to the kept line or the alert, never the body', async () => {
  let reads = 0
  const { main, panel } = await doneOffer({
    modelProfileFiles: () => {
      reads += 1
      return files([
        reads === 1 ? MODEL_ROW : { ...MODEL_ROW, usedBy: ['embed-test'] },
      ])
    },
    modelProfileDeleteWithFiles: () =>
      reply(409, { key: 'model-profile-file-shared', args: [MODEL_PATH] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  const kept = await paragraphOf(
    panel,
    en('prepare-copy-kept', en('delete-file-in-use', 'embed-test')),
  )
  await waitFor(() => expect([kept, alert]).toContain(document.activeElement))
})

test('112 SA112.15: the copy delete 409 with the other profiles focuses the alert div, which holds the p and the list', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(409, {
        key: 'model-profile-file-shared',
        args: [MODEL_PATH, 'coder', 'Qwen4, vision'],
      }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  const alert = await within(panel).findByRole('alert')
  expect(alert.tagName).toBe('DIV')
  expect(alert.getAttribute('tabindex')).toBe('-1')
  // 113 RA113.8: the copy delete has no box, so p and ul only.
  expect(Array.from(alert.children).map((c) => c.tagName)).toEqual(['P', 'UL'])
  expect(alert.querySelector('p')?.textContent).toBe(
    en('api-model-profile-file-shared-by', 'qwen.gguf'),
  )
  expect(
    Array.from(alert.querySelectorAll('li')).map((li) => li.textContent),
  ).toEqual(['coder', 'Qwen4, vision'])
  await waitFor(() => expect(document.activeElement).toBe(alert))
})

test('99b.7: after a successful delete the Models list rows and the names are read again', async () => {
  const { bff, main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      deleted([{ path: MODEL_PATH, size: GIB2 }]),
  })
  const rowsBefore = bff.to('GET', '/api/profiles/model').length
  const namesBefore = bff.to('GET', '/api/profiles/names').length
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await paragraphOf(
    panel,
    en('prepare-copy-deleted', LLAMA_NAME, fileSize(GIB2)),
  )
  await waitFor(() => {
    expect(bff.to('GET', '/api/profiles/model').length).toBeGreaterThan(
      rowsBefore,
    )
    expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(
      namesBefore,
    )
  })
})

for (const [label, options] of [
  [
    'the profile read',
    {
      modelProfile: () => reply(401, { key: 'session-required', args: [] }),
    },
  ],
  [
    'the files read',
    {
      modelProfileFiles: () =>
        reply(401, { key: 'session-required', args: [] }),
    },
  ],
] as const) {
  test(`99b.2: a 401 on ${label} shows session-ended-retry with a Sign in in the panel`, async () => {
    const { panel } = await doneOffer(options)
    const alert = await within(panel).findByRole('alert')
    expect(alert.textContent).toContain(en('session-ended-retry'))
    expect(
      within(panel).getByRole('button', { name: en('session-sign-in') }),
    ).toBeTruthy()
  })
}

test('99b.8: a 401 on Delete shows session-ended-retry with a Sign in beside it', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(401, { key: 'session-required', args: [] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await waitFor(() =>
    expect(main.textContent).toContain(en('session-ended-retry')),
  )
  expect(
    within(main).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('99b.8: a 504 client-timeout on Delete reads delete-unknown, not a confirmed delete', async () => {
  const { main, panel } = await doneOffer({
    modelProfileDeleteWithFiles: () =>
      reply(504, { key: 'client-timeout', args: [] }),
  })
  const group = await openConfirm(main, panel)
  press(within(group).getByRole('button', { name: en('confirm-delete') }))
  await waitFor(() => expect(main.textContent).toContain(en('delete-unknown')))
})

test('99b.1: a done row whose engine is llama.cpp draws no offer and reads nothing, after the Strata row with a source read its copy', async () => {
  const OTHER = 'other-llama'
  const LLAMA_JOB = 'dl00000002'
  const llamaRow = (state: string, extra: Record<string, unknown> = {}) =>
    jobRow(state, {
      job: LLAMA_JOB,
      engine: 'llama.cpp',
      source: OTHER,
      name: 'other-dl',
      ...extra,
    })
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    downloads: () => reply(200, { jobs }),
    modelProfileFiles: () => files([MODEL_ROW]),
  })
  startAt('#/profiles/model')
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  await panelOf(main)
  // The Strata row first: its reads are the control (red today).
  jobs = [jobRow('done', { profile: PROFILE_NEW })]
  await tick()
  await waitFor(() => expect(readsOf(bff)).toHaveLength(1))
  // A fresh page with the llama.cpp row alone: seen running, then done.
  cleanup()
  jobs = [llamaRow('running', { profile: null })]
  render(<App />)
  const again = screen.getByRole('main')
  await within(again).findByRole('table', { name: en('model-profiles-title') })
  await within(again).findByRole('heading', {
    level: 2,
    name: en('downloads-title'),
  })
  jobs = [llamaRow('done', { profile: 'other-profile' })]
  await tick()
  expect(
    bff.calls.filter((c) => c.method === 'GET' && c.path.includes(OTHER)),
  ).toEqual([])
  expect(
    within(again).queryAllByRole('button', {
      name: en('prepare-copy-delete'),
    }),
  ).toHaveLength(0)
})
