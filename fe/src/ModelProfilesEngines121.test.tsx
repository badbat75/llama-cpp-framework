// Brief 121, slice NB8a (fe/briefs/121-one-model-profile.md, section 2): the Model
// profiles list reads `engines` (api-contract.md "NB7: one model profile for every
// engine"), one row per profile and one fixed chip per form in the Engines column.
// MP121.1 the column and its sort, MP121.2 the chips, MP121.3 (amended) the muted
// text line under the name for the narrow layout (its geometry is the UX check's
// `model-profiles-engines` probe: jsdom draws no boxes), MP121.4 the row's minus
// and its question. MP121.5 (the pickers) is in EnginePickers121.test.tsx.
//
// Each row below carries the old `engine` and `engineAvailable` too, as the deployed
// bff sends them until NB8c: where the two disagree with `engines`, the test shows
// which one the page reads.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  accName,
  en,
  fakeBff,
  startAt,
  stubDialog,
  type BffOptions,
  type ModelProfile,
} from './test/bff.ts'

// ── The sheet, read as text (L2ModelsList.test.tsx's reader) ─────────────────
const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
const RULES = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sel: m[1].trim().replace(/\s+/g, ' '),
  body: m[2],
}))
const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val
}
/** True when some rule sets `color: var(--muted)` on `el` or a parent up to `stop`. */
const muted = (el: Element, stop: Element): boolean => {
  for (
    let node: Element | null = el;
    node !== null;
    node = node.parentElement
  ) {
    const hit = RULES.some((r) => {
      if (prop(r.body, 'color').replace(/\s+/g, '') !== 'var(--muted)')
        return false
      try {
        return node!.matches(r.sel)
      } catch {
        return false
      }
    })
    if (hit) return true
    if (node === stop) return false
  }
  return false
}

// ── The fixture ──────────────────────────────────────────────────────────────
const LLAMA = { id: 'llama.cpp', available: true }
const STRATA = { id: 'strata', available: true }

function row(
  id: string,
  engines: Array<{ id: string; available: boolean }>,
  usedBy: string[] = [],
): ModelProfile {
  // The old fields as the bff fills them: the first form's engine, else llama.cpp.
  const first = engines[0] ?? LLAMA
  return {
    id,
    name: id,
    engine: first.id,
    engineAvailable: first.available,
    usedBy,
    model: '',
    engines,
  }
}

/** One profile on both engines, one on llama.cpp, one on Strata, in that file order. */
const BOTH = 'Swift-Qwen4'
const ONLY_LLAMA = 'Qwen3-27B'
const ONLY_STRATA = 'strata-a'
const LIST: ModelProfile[] = [
  row(BOTH, [LLAMA, STRATA]),
  row(ONLY_LLAMA, [LLAMA]),
  row(ONLY_STRATA, [STRATA]),
]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/model')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

async function open(options: BffOptions = {}) {
  const bff = fakeBff({ modelProfiles: LIST, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  const table = (await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })) as HTMLElement
  return { bff, main, table }
}

/** The data rows, in the order shown. */
const dataRows = (table: HTMLElement): HTMLElement[] =>
  within(table)
    .getAllByRole('row')
    .filter(
      (r) =>
        within(r).queryAllByRole('columnheader').length === 0 &&
        !r.classList.contains('confirm-row'),
    )

/** The row whose name cell links `id`. */
function rowOf(table: HTMLElement, id: string): HTMLElement {
  const found = dataRows(table).find(
    (r) =>
      r.querySelector('td')?.querySelector(`a`)?.textContent?.trim() === id,
  )
  expect(found, `the row of ${id}`).toBeDefined()
  return found!
}

/** The Engines cell: the row's second cell, under the second header. */
const enginesCell = (r: HTMLElement): HTMLElement =>
  r.querySelectorAll('td')[1] as HTMLElement

const words = (el: Element): string =>
  (el.textContent ?? '').replace(/\s+/g, ' ').trim()

// ── MP121.1 The column, one row per profile, the sort ─────────────────────────

test('121 MP121.1: the second column is headed Engines (model-profiles-column-engines), sortable by a button in its th, and no column is headed Engine', async () => {
  const { table } = await open()
  const heads = within(table).getAllByRole('columnheader')
  expect(words(heads[1]!), 'the second header').toBe(
    en('model-profiles-column-engines'),
  )
  expect(
    heads.some((th) => words(th) === 'Engine'),
    'no header reads Engine any more',
  ).toBe(false)
  expect(
    within(heads[1]!).getByRole('button', {
      name: en('model-profiles-column-engines'),
    }),
    'the header keeps its sort button',
  ).toBeTruthy()
})

test('121 MP121.1: a profile on both engines is one row, its Engines cell naming both', async () => {
  const { table } = await open({ modelProfiles: [row(BOTH, [LLAMA, STRATA])] })
  const rows = dataRows(table)
  expect(rows.length, 'one row for the one profile').toBe(1)
  const items = within(enginesCell(rows[0]!)).getAllByRole('listitem')
  expect(items.map(words)).toEqual(['llama.cpp', 'Strata'])
})

test('121 MP121.1: the Engines sort compares the chips’ texts joined by ", ", llama.cpp first: ascending puts llama.cpp before "llama.cpp, Strata" before Strata', async () => {
  // File order: both, Strata, llama.cpp. The old `engine` of the row on both
  // engines is llama.cpp, so a sort by `engine` ties it with the llama.cpp row
  // and keeps the file order (both first): only the joined texts put it second.
  const { table } = await open({
    modelProfiles: [
      row(BOTH, [LLAMA, STRATA]),
      row(ONLY_STRATA, [STRATA]),
      row(ONLY_LLAMA, [LLAMA]),
    ],
  })
  const head = within(table).getByRole('columnheader', {
    name: new RegExp(`^${en('model-profiles-column-engines')}`),
  })
  fireEvent.click(within(head).getByRole('button'))
  await waitFor(() =>
    expect(head.getAttribute('aria-sort'), 'sorted ascending').toBe(
      'ascending',
    ),
  )
  await waitFor(() =>
    expect(
      dataRows(table).map(
        (r) => r.querySelector('td a')?.textContent?.trim() ?? '',
      ),
    ).toEqual([ONLY_LLAMA, BOTH, ONLY_STRATA]),
  )
  expect(
    screen.getByText(
      en('model-profiles-sorted-asc', en('model-profiles-column-engines')),
    ),
    'the status line names the column by its new word',
  ).toBeTruthy()
})

// ── MP121.2 The chips ─────────────────────────────────────────────────────────

test('121 MP121.2: the Engines cell is a ul.chips with role list, named by the Engines header through aria-labelledby, one chip per entry of engines with the engine’s display name, no button in it', async () => {
  const { table } = await open()
  const th = within(table).getAllByRole('columnheader')[1]!
  expect(th.id, 'the Engines th carries an id').not.toBe('')
  const cell = enginesCell(rowOf(table, BOTH))
  const list = within(cell).getByRole('list')
  expect(list.tagName, 'a ul').toBe('UL')
  expect(list.getAttribute('role'), 'role="list" (WebKit)').toBe('list')
  expect(list.classList.contains('chips'), 'the chips list').toBe(true)
  expect(list.getAttribute('aria-labelledby'), 'named by the th').toBe(th.id)
  expect(
    list.hasAttribute('aria-label'),
    'no aria-label: the header alone names it',
  ).toBe(false)
  expect(accName(list), 'its name is the header’s word').toBe(
    en('model-profiles-column-engines'),
  )
  expect(within(list).getAllByRole('listitem').map(words)).toEqual([
    en('engine-name-llama.cpp'),
    en('engine-name-strata'),
  ])
  expect(
    within(list).queryAllByRole('button'),
    'fixed chips: no control',
  ).toEqual([])
})

test('121 MP121.2: an installed Strata form reads Strata, never the id strata (engine-name-strata)', async () => {
  const { table } = await open()
  const cell = enginesCell(rowOf(table, ONLY_STRATA))
  expect(within(cell).getAllByRole('listitem').map(words)).toEqual([
    en('engine-name-strata'),
  ])
})

test('121 MP121.2: an entry with available false reads model-profiles-engine-not-available with the display name, in --muted, beside an available chip that is not muted', async () => {
  const { table } = await open({
    modelProfiles: [row(BOTH, [LLAMA, { id: 'strata', available: false }])],
  })
  const cell = enginesCell(rowOf(table, BOTH))
  const items = within(within(cell).getByRole('list')).getAllByRole('listitem')
  expect(items.map(words)).toEqual([
    'llama.cpp',
    en('model-profiles-engine-not-available', en('engine-name-strata')),
  ])
  expect(muted(items[1]!, cell), 'the not-available chip is muted').toBe(true)
  expect(muted(items[0]!, cell), 'the available chip is not').toBe(false)
})

test('121 MP121.2: a row with engines [] shows model-profiles-no-engine in --muted, and no list', async () => {
  const { table } = await open({
    modelProfiles: [row(ONLY_LLAMA, [LLAMA]), row('orphan', [])],
  })
  const cell = enginesCell(rowOf(table, 'orphan'))
  expect(words(cell)).toBe(en('model-profiles-no-engine'))
  expect(within(cell).queryByRole('list'), 'no list').toBeNull()
  const text = within(cell).getByText(en('model-profiles-no-engine'))
  expect(muted(text, cell), 'the words are muted').toBe(true)
})

// ── MP121.3 The narrow copy under the name ────────────────────────────────────

/** The name cell's second line (MP121.3 as amended): the muted span after the name. */
function nameLine(r: HTMLElement): HTMLElement | null {
  return (r.querySelector('td') as HTMLElement).querySelector('span.muted')
}

test.each([
  ['both engines', [LLAMA, STRATA], 'llama.cpp, Strata'],
  [
    'one engine not available',
    [{ id: 'strata', available: false }],
    'Strata (not available)',
  ],
  ['no engine', [], 'No engine'],
])(
  '121 MP121.3 (amended): with %s the name cell says the forms as a muted text line under the name, the engine words joined by ", ", and holds no chips',
  async (_what, engines, line) => {
    const { table } = await open({ modelProfiles: [row(BOTH, engines)] })
    const r = rowOf(table, BOTH)
    const nameCell = r.querySelector('td') as HTMLElement
    expect(nameCell.querySelector('ul'), 'no list in the name cell').toBeNull()
    const muted = nameLine(r)
    expect(muted, 'a span.muted in the name cell').not.toBeNull()
    expect(words(muted!)).toBe(line)
    const link = within(nameCell).getByRole('link', { name: BOTH })
    expect(
      link.compareDocumentPosition(muted!) & Node.DOCUMENT_POSITION_FOLLOWING,
      'under the name',
    ).not.toBe(0)
    expect(
      link.parentElement?.contains(muted!),
      'outside the element that names the row (22 D4.35 ruling)',
    ).toBe(false)
  },
)

// ── MP121.4 The minus ──────────────────────────────────────────────────────────

test('121 MP121.4: a row on two engines that an instance profile uses keeps its minus aria-disabled with the in-use tip (a day-one guard)', async () => {
  const { table } = await open({
    modelProfiles: [row(BOTH, [LLAMA, STRATA], ['default'])],
  })
  const minus = within(table).getByRole('button', {
    name: en('model-profiles-delete-row', BOTH),
  })
  expect(minus.getAttribute('aria-disabled')).toBe('true')
  expect(
    document.body.textContent,
    'the in-use reason is on the page',
  ).toContain(en('model-profiles-delete-in-use'))
})

test('121 MP121.4: the minus of a row on two engines asks model-profiles-delete-question-both; a row on one engine keeps model-profiles-delete-question', async () => {
  const { main, table } = await open()
  fireEvent.click(
    within(table).getByRole('button', {
      name: en('model-profiles-delete-row', BOTH),
    }),
  )
  await waitFor(() =>
    expect(main.querySelector('tr.confirm-row')).not.toBeNull(),
  )
  const both = words(main.querySelector('tr.confirm-row')!)
  expect(both, 'the question for both forms').toContain(
    en('model-profiles-delete-question-both', BOTH),
  )
  fireEvent.click(
    within(main.querySelector('tr.confirm-row') as HTMLElement).getByRole(
      'button',
      { name: en('confirm-cancel') },
    ),
  )
  await waitFor(() => expect(main.querySelector('tr.confirm-row')).toBeNull())
  fireEvent.click(
    within(table).getByRole('button', {
      name: en('model-profiles-delete-row', ONLY_LLAMA),
    }),
  )
  await waitFor(() =>
    expect(main.querySelector('tr.confirm-row')).not.toBeNull(),
  )
  expect(
    words(main.querySelector('tr.confirm-row')!),
    'one engine: today’s question',
  ).toContain(en('model-profiles-delete-question', ONLY_LLAMA))
})

// ── The NB8a review: rows of a bff from before NB7, malformed engines ─────────

test('121 MP121.2 (NB8a review): a row with no engines, only engine strata and engineAvailable false, reads a muted Strata (not available)', async () => {
  const { table } = await open({
    modelProfilesRaw: true,
    modelProfiles: [
      {
        id: 'old-row',
        name: 'old-row',
        engine: 'strata',
        engineAvailable: false,
        usedBy: [],
        model: '',
      },
    ],
  })
  const cell = enginesCell(rowOf(table, 'old-row'))
  const items = within(within(cell).getByRole('list')).getAllByRole('listitem')
  expect(items.map(words)).toEqual([
    en('model-profiles-engine-not-available', en('engine-name-strata')),
  ])
  expect(muted(items[0]!, cell), 'muted').toBe(true)
})

test.each([
  ['an entry without a string id', [{ available: true }]],
  ['an entry without a boolean available', [{ id: 'llama.cpp' }]],
  ['an entry that is not an object', ['llama.cpp']],
])(
  '121 MP121.1 (NB8a review): a row whose engines holds %s fails the read with model-profiles-load-failed, as a malformed row does',
  async (_what, engines) => {
    fakeBff({
      modelProfiles: [
        { ...row(ONLY_LLAMA, [LLAMA]), engines } as unknown as ModelProfile,
      ],
    })
    render(<App />)
    const main = screen.getByRole('main')
    expect(
      await within(main).findByText(en('model-profiles-load-failed')),
    ).toBeTruthy()
    expect(within(main).queryByRole('table'), 'no table').toBeNull()
  },
)
