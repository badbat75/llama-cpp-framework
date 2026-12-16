// Brief 87, slice 87a (fe/briefs/87-instance-profile-polish.md, 87.4, 87.7,
// 87.10): the Models table of an instance profile shows the Placement text
// twice in the DOM, once in its own cell and once under the model name in the
// first cell (`span.placement-inline`), and the CSS picks the copy by width.
// This file pins the DOM half: the copy's place and words, the parts, the
// separators and the screen reader's reading. The CSS half (the media switch,
// the part's rule) is read as text in Reflow87a.test.ts, since jsdom applies no
// stylesheet and draws no boxes; the wrapping at 320 px is the UX check's.
//
// The words are the brief's, written here as literals.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref } from './route.ts'
import {
  fakeBff,
  instanceProfileReadBody,
  quiet,
  reply,
  startAt,
  stubDialog,
  type InstanceProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
const SERVER = 'default'
const MODEL = 'Qwen3-27B'
/** A 64-character model name (the longest a user can give, 87.7's fixture). */
const LONG = `Long-model-name-${'x'.repeat(48)}`

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL, LONG], usedBy: ['default'] },
]

/** Ctx 4096, two GPUs, one tensor split (placed, not counted) and two other keys:
 *  the row 87.10 reads as "ctx 4096, CUDA0, ROCm0, 2 more". */
const FULL: Record<string, string> = {
  'ctx-size': '4096',
  device: 'CUDA0,ROCm0',
  'tensor-split': '3,1',
  parallel: '2',
  'batch-size': '2048',
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileHref(PROFILE))
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** A model row the way the bff gives it, from its values. */
function modelRow(id: string, values: Record<string, string>) {
  return instanceProfileReadBody([{ id, values }]).models
}

/** Opens the page with the given model rows and returns the table row of `name`. */
async function rowFor(
  models: unknown[],
  name: string = MODEL,
): Promise<HTMLTableRowElement> {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models,
        usedBy: ['default'],
        revision: 'r1',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const table = await within(main).findByRole('table')
  const row = [...table.querySelectorAll<HTMLTableRowElement>('tbody tr')].find(
    (r) => [...r.querySelectorAll('a')].some((a) => a.textContent === name),
  )
  expect(row, `the row of ${name}`).toBeDefined()
  return row!
}

/** The first cell's in-cell copy (87.4). */
function inlineOf(row: HTMLTableRowElement): HTMLElement {
  const copy = row
    .querySelectorAll('td')[0]
    .querySelector<HTMLElement>('.placement-inline')
  expect(copy, 'the first cell holds a span.placement-inline').not.toBeNull()
  return copy!
}

/** The Placement cell, the third column (90.9: Configuration, Model, Placement). */
function cellOf(row: HTMLTableRowElement): HTMLElement {
  return row.querySelectorAll('td')[2] as HTMLElement
}

/** The text as a sighted reader gets it: the screen-reader-only words left out. */
function visibleText(el: HTMLElement): string {
  const copy = el.cloneNode(true) as HTMLElement
  copy.querySelectorAll('.visually-hidden').forEach((n) => n.remove())
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The text as a sighted reader sees it, the no-break spaces of the separators kept (87.7). */
function rawVisibleText(el: HTMLElement): string {
  const copy = el.cloneNode(true) as HTMLElement
  copy.querySelectorAll('.visually-hidden').forEach((n) => n.remove())
  return copy.textContent ?? ''
}

/** The text as a screen reader speaks it: the aria-hidden dots left out. */
function spokenText(el: HTMLElement): string {
  const copy = el.cloneNode(true) as HTMLElement
  copy.querySelectorAll('[aria-hidden="true"]').forEach((n) => n.remove())
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The text of each placement part of a copy, in order: the part's own words, without
 *  the dot a part ends with (87.7) or the screen-reader list words. */
function partsOf(el: HTMLElement): string[] {
  return [...el.querySelectorAll<HTMLElement>('.placement-part')].map((p) => {
    const copy = p.cloneNode(true) as HTMLElement
    copy
      .querySelectorAll('[aria-hidden="true"], .visually-hidden')
      .forEach((n) => n.remove())
    return (copy.textContent ?? '').trim()
  })
}

// ── 87.4: the in-cell copy ──────────────────────────────────────────────

test('87.4: the in-cell copy sits in the first cell after the model name link', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  const first = row.querySelectorAll('td')[0]
  const link = first.querySelector('a')
  const copy = inlineOf(row)
  expect(copy.parentElement, 'the copy is a child of the first cell').toBe(
    first,
  )
  expect(
    link!.compareDocumentPosition(copy) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the copy follows the name link, so it sits under it',
  ).toBeTruthy()
})

test('87.4: the in-cell copy opens with a visually hidden "Placement: " (the column word, the colon, a space)', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  const lead = inlineOf(row).firstElementChild as HTMLElement
  expect(
    lead.classList.contains('visually-hidden'),
    'a visually hidden lead',
  ).toBe(true)
  expect(lead.textContent).toBe('Placement: ')
})

test.each([
  ['a row with ctx, GPUs and other keys', FULL],
  ['a row with ctx only', { 'ctx-size': '4096' }],
  ['a row with GPUs only', { device: 'CUDA0' }],
  ['a row with one other key', { parallel: '2' }],
  ['a row with no keys', {}],
])(
  '87.4: the in-cell copy repeats the Placement cell words (%s)',
  async (_label, values) => {
    const row = await rowFor(modelRow(MODEL, values))
    expect(visibleText(inlineOf(row))).toBe(visibleText(cellOf(row)))
  },
)

test('87.4: a row with no keys shows the muted llama.cpp defaults line in the in-cell copy', async () => {
  const row = await rowFor(modelRow(MODEL, {}))
  const muted = inlineOf(row).querySelector('.muted')
  expect(muted, 'the defaults line is muted').not.toBeNull()
  expect(muted!.textContent).toBe("llama.cpp's defaults")
})

test('87.4: an older reply with no values shows the count in words in the in-cell copy too', async () => {
  const row = await rowFor([{ id: MODEL, keys: 3 }])
  expect(visibleText(inlineOf(row))).toBe('3 settings')
})

// ── 87.7: the parts ─────────────────────────────────────────────────────

test('87.7: each part of the Placement cell is one placement-part span, in order', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  expect(partsOf(cellOf(row))).toEqual(['ctx 4096', 'CUDA0, ROCm0', '2 more'])
})

test('87.7: each part of the in-cell copy is one placement-part span, the same as the cell', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  expect(partsOf(inlineOf(row))).toEqual(['ctx 4096', 'CUDA0, ROCm0', '2 more'])
})

test('87.7: a device list of six ids is one placement-part, not one part per id', async () => {
  const row = await rowFor(
    modelRow(LONG, {
      'ctx-size': '4096',
      device: 'CUDA0,CUDA1,CUDA2,ROCm0,ROCm1,ROCm2',
      parallel: '2',
    }),
    LONG,
  )
  expect(partsOf(cellOf(row))).toEqual([
    'ctx 4096',
    'CUDA0, CUDA1, CUDA2, ROCm0, ROCm1, ROCm2',
    '1 more',
  ])
  expect(partsOf(inlineOf(row))).toEqual([
    'ctx 4096',
    'CUDA0, CUDA1, CUDA2, ROCm0, ROCm1, ROCm2',
    '1 more',
  ])
})

test('87.7: the separator before each dot is a no-break space, a middle dot and a no-break space, hidden from a screen reader, in both copies', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  for (const copy of [cellOf(row), inlineOf(row)]) {
    const dots = [...copy.querySelectorAll('[aria-hidden="true"]')].map(
      (d) => d.textContent,
    )
    expect(dots).toEqual([' · ', ' · '])
  }
})

test('87.7: each separator is preceded by a visually hidden ", " (the words of the list), in both copies', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  for (const copy of [cellOf(row), inlineOf(row)]) {
    const commas = [...copy.querySelectorAll('.visually-hidden')].filter(
      (n) => n.textContent === ', ',
    )
    expect(commas).toHaveLength(2)
  }
})

test('87.7: every part but the last ends with its separator inside it, in both copies', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  for (const copy of [cellOf(row), inlineOf(row)]) {
    const parts = [...copy.querySelectorAll<HTMLElement>('.placement-part')]
    expect(parts).toHaveLength(3)
    for (const part of parts.slice(0, -1)) {
      const last = part.lastElementChild as HTMLElement | null
      expect(
        last,
        `the part "${part.textContent}" ends with a child`,
      ).not.toBeNull()
      expect(
        last!.getAttribute('aria-hidden'),
        `the last child of "${part.textContent}" is the dot`,
      ).toBe('true')
      expect(last!.textContent).toBe(' · ')
    }
    expect(
      parts[parts.length - 1].querySelector('[aria-hidden="true"]'),
      'the last part holds no dot',
    ).toBeNull()
  }
})

test('87.7: no separator is a direct child of the cell or of the in-cell copy, in both copies', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  for (const copy of [cellOf(row), inlineOf(row)]) {
    const direct = [...copy.children].filter(
      (c) => c.getAttribute('aria-hidden') === 'true',
    )
    expect(
      direct,
      `a direct dot child of ${copy.tagName}.${copy.className}`,
    ).toHaveLength(0)
  }
})

test('87.7: the cell reads "ctx 4096 · CUDA0, ROCm0 · 2 more" to a sighted reader, and "ctx 4096, CUDA0, ROCm0, 2 more" to a screen reader', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  expect(rawVisibleText(cellOf(row))).toBe(
    'ctx 4096\u00a0·\u00a0CUDA0, ROCm0\u00a0·\u00a02 more',
  )
  expect(spokenText(cellOf(row))).toBe('ctx 4096, CUDA0, ROCm0, 2 more')
})

// ── 87.10: the screen reader ────────────────────────────────────────────

test('87.10: the in-cell copy is read "Placement: ctx 4096, CUDA0, ROCm0, 2 more"', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  expect(spokenText(inlineOf(row))).toBe(
    'Placement: ctx 4096, CUDA0, ROCm0, 2 more',
  )
})

test('87.10: the row keeps its buttons in the Actions cell, after the Placement cell', async () => {
  const row = await rowFor(modelRow(MODEL, FULL))
  const cells = row.querySelectorAll('td')
  expect(
    cells,
    'the row keeps its five cells (90.9, Enabled from brief 96.1)',
  ).toHaveLength(5)
  expect(
    cells[4].querySelectorAll('button'),
    'the Actions cell holds the row buttons',
  ).toHaveLength(2)
})
