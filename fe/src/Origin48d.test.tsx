// Brief 48, slice CM7d (fe/briefs/48-downloads-and-file-delete.md, section D,
// 48.34 to 48.37): the origin row of the model profile page's head, the
// `dl.assets` row after Used by. "48.n" names the criterion; the failure
// answers come first. The whole app renders against the fake bff (mocked
// fetch); the read's `origin` is `MODEL_ORIGIN` of src/test/bff.ts.
import {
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
  HF_REPO,
  MODEL_ORIGIN,
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

beforeEach(() => startAt(`#/profiles/model/${MODEL_PROFILE_ID}`))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

const ORIGIN_LABEL = en('model-profile-origin')
const USED_BY_LABEL = en('model-profiles-column-used-by')
const SHORT_COMMIT = 'a1b2c3d4e5f6'

/** The page, its read answering `extra` on top of the document. */
async function page(
  extra: Record<string, unknown> = {},
  options: BffOptions = {},
) {
  const bff = fakeBff({
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {
            embeddings: 'true',
            pooling: 'mean',
            mmproj: '/m/vision.gguf',
            'spec-type': 'ngram-mod',
          },
          { revision: 'r1', usedBy: [], ...extra },
        ),
        enabled: undefined,
      }),
    modelProfileSave: () => reply(200, { revision: 'r2' }),
    ...options,
  })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: MODEL_PROFILE_ID })
  const main = screen.getByRole('main')
  // The read lands: the page has drawn its Assets card from the document.
  await waitFor(() =>
    expect(
      [...main.querySelectorAll('h3')].map((h) => (h.textContent ?? '').trim()),
    ).toContain(en('model-profile-assets')),
  )
  return { bff, main }
}

/** The head's dt labels, in DOM order. */
function headLabels(main: HTMLElement): string[] {
  return [...main.querySelectorAll('dl.assets dt')].map((dt) =>
    (dt.textContent ?? '').trim(),
  )
}

/** The dd of the origin row, or null when the head has none. */
function originRow(main: HTMLElement): HTMLElement | null {
  const dt = [...main.querySelectorAll('dl.assets dt')].find(
    (el) => (el.textContent ?? '').trim() === ORIGIN_LABEL,
  )
  return (dt?.nextElementSibling as HTMLElement | undefined) ?? null
}

/** The origin row's dd; a head without the row fails here, with the reason. */
function requireOriginRow(main: HTMLElement): HTMLElement {
  const dd = originRow(main)
  expect(dd, '48.34: the head has an origin row').not.toBeNull()
  return dd!
}

// ── 48.35: absent ───────────────────────────────────────────────────────

test('48.35: a null origin shows no origin row, and the head still draws its rows', async () => {
  const { main } = await page({ origin: null })
  expect(
    headLabels(main),
    '93.1: the head has no Used by row (its section holds it), and no origin row',
  ).not.toContain(USED_BY_LABEL)
  expect(headLabels(main)).not.toContain(ORIGIN_LABEL)
})

test('48.35: a document with no origin key shows no origin row (a local file has none)', async () => {
  const { main } = await page()
  expect(
    headLabels(main),
    '93.1: the head draws no Used by row, and no origin row',
  ).not.toContain(USED_BY_LABEL)
  expect(headLabels(main)).not.toContain(ORIGIN_LABEL)
})

test('48.35: an origin that is not an object is treated as absent, the page still reads', async () => {
  const { main } = await page({ origin: 'ggml-org/gemma-3-1b-it-GGUF' })
  expect(
    headLabels(main),
    '48.35: the page builds its head from the document: a string origin is no row',
  ).not.toContain(USED_BY_LABEL)
  expect(headLabels(main)).not.toContain(ORIGIN_LABEL)
  expect(
    main.querySelector('[role="alert"]'),
    '48.35: a malformed origin fails no read: no alert',
  ).toBeNull()
})

test('48.35: an origin whose repo is not a string is treated as absent', async () => {
  const { main } = await page({
    origin: { ...MODEL_ORIGIN, repo: 3 },
  })
  expect(headLabels(main)).not.toContain(USED_BY_LABEL)
  expect(headLabels(main)).not.toContain(ORIGIN_LABEL)
})

test('48.35: an origin whose commit is not a string is treated as absent', async () => {
  const { main } = await page({
    origin: { ...MODEL_ORIGIN, commit: null },
  })
  expect(headLabels(main)).not.toContain(USED_BY_LABEL)
  expect(headLabels(main)).not.toContain(ORIGIN_LABEL)
})

// ── 48.34: shown ────────────────────────────────────────────────────────

test('48.34 (93.1): the origin row leads the head, Used by having moved to its section', async () => {
  const { main } = await page({ origin: MODEL_ORIGIN })
  const labels = headLabels(main)
  expect(
    labels,
    '48.34: the origin row is in the head, after Used by',
  ).toContain(ORIGIN_LABEL)
  expect(
    labels.indexOf(ORIGIN_LABEL),
    '48.34 (93.1): Downloaded from is the first row of the head',
  ).toBe(0)
})

test('48.34: the origin dd links the repo on huggingface.co, in a new tab without a referrer', async () => {
  const { main } = await page({ origin: MODEL_ORIGIN })
  const dd = originRow(main)
  expect(dd, '48.34: the origin row has its dd').not.toBeNull()
  const link = dd!.querySelector('a')
  expect(link, '48.34: the dd holds one link').not.toBeNull()
  expect(link!.getAttribute('href'), '48.34: the link is the repo page').toBe(
    `https://huggingface.co/${HF_REPO}`,
  )
  expect(link!.getAttribute('target')).toBe('_blank')
  expect(link!.getAttribute('rel')).toBe('noopener noreferrer')
  expect(
    (link!.textContent ?? '').trim(),
    '48.34: the link text is the repo',
  ).toBe(HF_REPO)
})

test('48.34: the dd reads the tag and the first 12 characters of the commit after the repo', async () => {
  const { main } = await page({ origin: MODEL_ORIGIN })
  const dd = requireOriginRow(main)
  expect(
    (dd.textContent ?? '').replace(/\s+/g, ' ').trim(),
    '48.34: repo, a space, then the muted tag and the 12 characters',
  ).toBe(`${HF_REPO} ${en('model-profile-origin-at', 'Q8_0', SHORT_COMMIT)}`)
  const muted = dd.querySelector('span.muted')
  expect(muted, '48.34: the tag and commit sit in a span.muted').not.toBeNull()
  expect((muted!.textContent ?? '').trim()).toBe(
    en('model-profile-origin-at', 'Q8_0', SHORT_COMMIT),
  )
  expect(
    dd.textContent,
    '48.34: the full 40-character commit is not shown',
  ).not.toContain(MODEL_ORIGIN.commit)
})

test('48.34: with an empty tag the dd reads only the 12 characters of the commit', async () => {
  const { main } = await page({ origin: { ...MODEL_ORIGIN, tag: '' } })
  const dd = requireOriginRow(main)
  expect(
    (dd.querySelector('span.muted')?.textContent ?? '').trim(),
    '48.34: the commit alone, with model-profile-origin-at-commit',
  ).toBe(en('model-profile-origin-at-commit', SHORT_COMMIT))
})

// ── 48.36: read only ────────────────────────────────────────────────────

test('48.36: the origin row has no control: its only interactive element is the link', async () => {
  const { main } = await page({ origin: MODEL_ORIGIN })
  const dd = requireOriginRow(main)
  expect(
    dd.querySelectorAll('button, input, select, textarea, [role="button"]')
      .length,
    '48.36: no button, field or role=button in the origin row',
  ).toBe(0)
})

test('48.36: a save never sends origin', async () => {
  const { bff, main } = await page({ origin: MODEL_ORIGIN })
  const pooling = within(main).getByRole('combobox', {
    name: en('model-profile-pooling'),
  })
  fireEvent.change(pooling, { target: { value: 'rank' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(
      bff.calls.some(
        (c) =>
          c.method === 'PUT' &&
          c.path === `/api/profiles/model/${MODEL_PROFILE_ID}`,
      ),
      '48.36: the page sent its save',
    ).toBe(true),
  )
  const put = bff.calls.find(
    (c) =>
      c.method === 'PUT' &&
      c.path === `/api/profiles/model/${MODEL_PROFILE_ID}`,
  )!
  const body = put.body as Record<string, unknown>
  expect('origin' in body, '48.36: the save body carries no origin key').toBe(
    false,
  )
  expect(
    Object.keys((body.values as Record<string, unknown>) ?? {}),
    '48.36: no value of the save is origin',
  ).not.toContain('origin')
})

// ── 48.37: wrap ─────────────────────────────────────────────────────────

test('48.37: a 96-character repo is shown whole in the link (its wrap is the UX check)', async () => {
  const longRepo = `ggml-org/${'x'.repeat(87)}`
  expect(longRepo.length).toBe(96)
  const { main } = await page({
    origin: { ...MODEL_ORIGIN, repo: longRepo },
  })
  const link = requireOriginRow(main).querySelector('a')!
  expect(
    (link.textContent ?? '').trim(),
    '48.37: the link text is the whole 96-character repo, not cut',
  ).toBe(longRepo)
  expect(link.getAttribute('href')).toBe(`https://huggingface.co/${longRepo}`)
})
