// Brief 90, slice 90b (fe/briefs/90-instance-page-and-configurations.md, 90.9
// to 90.16): the instance profile page's table reads Configuration | Model |
// Placement | Actions under the heading "Configurations"; the Configuration cell
// is the link to the entry and no longer carries a "Shadow of" line; the Model
// cell links the original model profile by its name, and never shows an id
// (28 V2b.1); below 640 px the Model and Placement cells fold into the first
// cell as "Model: {link}" and the placement copy (the CSS half is read as text
// in InstanceProfileTable90bCss.test.ts). The words are the brief's, written as
// literals where a test pins the English; one test per behaviour, the name cites
// the criterion.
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
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
} from './route.ts'
import {
  accName,
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'coder'
const OTHER_PROFILE = 'edge'
/** The model profiles: SOURCE is served by two configurations, OTHER by one. */
const SOURCE = '1ffa699d' // named Qwen3-27B
const OTHER = '3c8d52be' // named Gemma3-4B
const THIRD = 'a0b1c2d3' // named Coder-30B
/** The configurations of PROFILE, in the record's order. */
const SHADOW_A = '5e6f7a8b' // a configuration of SOURCE, named Qwen3-27B
const SHADOW_B = '9c0d1e2f' // a configuration of SOURCE, named Qwen3-27B_cp01
const SHADOW_OTHER = '4a5b6c7d' // a configuration of OTHER, named Gemma3-4B

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder', [OTHER_PROFILE]: 'Edge' },
  model: { [SOURCE]: 'Qwen3-27B', [OTHER]: 'Gemma3-4B', [THIRD]: 'Coder-30B' },
}

/** The names store without SOURCE: its name is unread (90.11). */
const NAMES_NO_SOURCE: ProfileNamesBody = {
  ...NAMES,
  model: { [OTHER]: 'Gemma3-4B', [THIRD]: 'Coder-30B' },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
  { id: OTHER_PROFILE, server: 'default', models: [THIRD], usedBy: [] },
]

function poolRow(id: string): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: `/m/${id}.gguf`,
  }
}

const MODEL_POOL: ModelProfile[] = [
  poolRow(SOURCE),
  poolRow(OTHER),
  poolRow(THIRD),
]

/** A row of the record: a configuration with its original's name, or none. */
type Row = {
  id: string
  name: string
  shadowOf?: { id: string; name: string | null }
  keys: number
}

function row(id: string, name: string, original: string): Row {
  return {
    id,
    name,
    shadowOf: { id: original, name: NAMES.model[original] ?? null },
    keys: 0,
  }
}

const BASE_ROWS: Row[] = [
  row(SHADOW_A, 'Qwen3-27B', SOURCE),
  row(SHADOW_B, 'Qwen3-27B_cp01', SOURCE),
  row(SHADOW_OTHER, 'Gemma3-4B', OTHER),
]

function doc(rows: unknown[]): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: rows,
    usedBy: [],
    revision: 'r1',
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page on PROFILE, quiet, with the record and names the test gives. */
async function loaded(rows: unknown[] = BASE_ROWS, options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: NAMES,
    instanceProfile: () => reply(200, doc(rows)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The section that holds the Models table, found by the table (the heading's
 *  words are the subject of 90.9 and are read by their own test). */
async function section(main: HTMLElement): Promise<HTMLElement> {
  await waitFor(() =>
    expect(main.querySelector('table.instance-profile-models')).not.toBeNull(),
  )
  const s = main
    .querySelector('table.instance-profile-models')!
    .closest('section')
  expect(s, 'the table sits in a section').not.toBeNull()
  return s as HTMLElement
}

/** The table's body rows, in order. */
function bodyRows(s: HTMLElement): HTMLTableRowElement[] {
  const table = s.querySelector('table')
  expect(table, 'the section holds its table').not.toBeNull()
  return [...table!.tBodies[0].rows]
}

/** The body row whose configuration link reads `name`. */
function rowNamed(s: HTMLElement, name: string): HTMLTableRowElement {
  const tr = bodyRows(s).find(
    (r) =>
      r.querySelector('a') !== null && accName(r.querySelector('a')!) === name,
  )
  expect(tr, `a row named ${name}`).toBeDefined()
  return tr!
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

// ── 90.9: the heads and the heading ─────────────────────────────────────

test('90.9: the section is headed Configurations, the word for what its rows are', async () => {
  const { main } = await loaded()
  const s = await section(main)
  expect(text(s.querySelector('h2')), 'the heading in the brief’s words').toBe(
    'Configurations',
  )
  expect(
    within(main).getByRole('heading', { level: 2, name: 'Configurations' }),
  ).toBe(s.querySelector('h2'))
})

test('90.9: the heads read Configuration, Model, Placement, then the actions column, each a column head', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const heads = within(s.querySelector('table') as HTMLElement).getAllByRole(
    'columnheader',
  )
  expect(heads.map((h) => accName(h))).toEqual([
    en('instance-profile-models-column-name'),
    en('instance-profile-models-column-model'),
    en('instance-profile-models-column-placement'),
    en('profiles-column-actions'),
  ])
  expect(
    heads.slice(0, 3).map((h) => h.getAttribute('scope')),
    'the three named heads are column heads',
  ).toEqual(['col', 'col', 'col'])
})

test('90.9: the first head is Configuration, not Model (the word moves to the second column)', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const first = within(s.querySelector('table') as HTMLElement).getAllByRole(
    'columnheader',
  )[0]
  expect(text(first)).toBe('Configuration')
  expect(text(first)).not.toBe('Model')
})

// ── 90.10: the Configuration cell ───────────────────────────────────────

test('90.10: no cell of the table holds a "Shadow of" line (the configuration has no line under its name)', async () => {
  const { main } = await loaded()
  const s = await section(main)
  expect(
    s.querySelector('.shadow-of'),
    'no .shadow-of element in the section',
  ).toBeNull()
})

test("90.10: the first cell links the configuration by its name, to its entry page (green guard: the link is 88a's)", async () => {
  const { main } = await loaded()
  const s = await section(main)
  const link = document.getElementById(`model-${SHADOW_B}-link`)
  expect(link, 'the link keeps its row id').not.toBeNull()
  expect(link!.closest('td'), 'the link is in the first cell').toBe(
    bodyRows(s)[1].cells[0],
  )
  expect(text(link)).toBe('Qwen3-27B_cp01')
  expect(link!.getAttribute('href')).toBe(
    instanceProfileModelHref(PROFILE, SHADOW_B),
  )
})

test('90.10: a remove confirm row spans all four columns', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const minus = document.getElementById(`model-${SHADOW_B}-minus`)
  expect(minus, 'the row has its minus').not.toBeNull()
  fireEvent.click(minus!)
  await waitFor(() => expect(s.querySelector('tr.confirm-row')).not.toBeNull())
  const cell = s.querySelector('tr.confirm-row td') as HTMLTableCellElement
  expect(cell.colSpan, 'the confirm cell spans the four columns').toBe(4)
})

// ── 90.11: the Model cell ───────────────────────────────────────────────

test('90.11: the Model cell links the original model profile, by its name, to its model profile page', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const cell = rowNamed(s, 'Qwen3-27B_cp01').cells[1]
  const link = cell.querySelector('a')
  expect(link, 'the Model cell holds one link').not.toBeNull()
  expect(text(link), 'the link text is the original name').toBe('Qwen3-27B')
  expect(link!.getAttribute('href'), 'the link goes to the model profile').toBe(
    modelProfileHref(SOURCE),
  )
})

test('90.11: the Model link is the original name even when the reply gives the name empty and the names store holds it', async () => {
  const rows = [{ ...BASE_ROWS[0], shadowOf: { id: SOURCE, name: '' } }]
  const { main } = await loaded(rows)
  const s = await section(main)
  const link = rowNamed(s, 'Qwen3-27B').cells[1].querySelector('a')
  expect(text(link)).toBe('Qwen3-27B')
})

test('90.11 (defect pin): with the original unread (no name in the reply or the store) the Model link says Name not read and never shows the id', async () => {
  const rows = [{ ...BASE_ROWS[0], shadowOf: { id: SOURCE, name: null } }]
  const { main } = await loaded(rows, { profileNames: NAMES_NO_SOURCE })
  const s = await section(main)
  const cell = rowNamed(s, 'Qwen3-27B').cells[1]
  const link = cell.querySelector('a')
  expect(link, 'the link is kept').not.toBeNull()
  expect(text(link), 'the honest answer, not the id').toBe(en('name-unread'))
  expect(text(cell), 'the id is never shown').not.toContain(SOURCE)
  expect(link!.getAttribute('href')).toBe(modelProfileHref(SOURCE))
})

test('90.11: an entry with no shadowOf is keyed by its model id, and its Model link shows the model name', async () => {
  const rows = [{ id: SOURCE, name: 'Qwen3-27B', keys: 0 }]
  const { main } = await loaded(rows)
  const s = await section(main)
  const cell = rowNamed(s, 'Qwen3-27B').cells[1]
  expect(text(cell.querySelector('a'))).toBe('Qwen3-27B')
  expect(cell.querySelector('a')!.getAttribute('href')).toBe(
    modelProfileHref(SOURCE),
  )
})

test('90.11 (the same fix): the Add another button is named by the original name, and an unread original gives Name not read, not the id', async () => {
  const rows = [{ ...BASE_ROWS[0], shadowOf: { id: SOURCE, name: null } }]
  const { main } = await loaded(rows, { profileNames: NAMES_NO_SOURCE })
  await section(main)
  const another = document.getElementById(`model-${SHADOW_A}-another`)
  expect(another, 'the row has its Add another button').not.toBeNull()
  expect(another!.getAttribute('title')).toBe(
    en('instance-profile-shadow-another-row', en('name-unread')),
  )
  expect(another!.getAttribute('title')).not.toContain(SOURCE)
})

test('90.11 (review D1): with the names read failed and the reply naming no original, the Model cell, its inline link and the Add another name read Name not read, none empty', async () => {
  const rows = [{ ...BASE_ROWS[0], shadowOf: { id: SOURCE, name: '' } }]
  const { main } = await loaded(rows, {
    profileNames: () => reply(500, { key: 'client-other', args: [] }),
  })
  const s = await section(main)
  const r = rowNamed(s, 'Qwen3-27B')
  const cellLink = r.cells[1].querySelector('a')
  const inlineLink = r.cells[0].querySelector('.model-inline a')
  const another = document.getElementById(`model-${SHADOW_A}-another`)!
  expect(text(cellLink), 'the Model cell link').toBe(en('name-unread'))
  expect(text(inlineLink), 'the in-cell Model link').toBe(en('name-unread'))
  expect(accName(another), 'the Add another button name').toBe(
    en('instance-profile-shadow-another-row', en('name-unread')),
  )
  expect(text(cellLink), 'the Model cell link is not empty').not.toBe('')
  expect(text(inlineLink), 'the in-cell link is not empty').not.toBe('')
  expect(accName(another), 'the button name is not empty').not.toBe(
    en('instance-profile-shadow-another-row', ''),
  )
})

// ── 90.14: the words of the table ───────────────────────────────────────

/** The brief's English of the table's changed values (90.14), as literals. */
const TABLE_WORDS: Array<[string, string]> = [
  ['instance-profile-models-title', 'Configurations'],
  [
    'instance-profile-models-intro',
    'The configurations every instance running this profile serves, in this order. A configuration is a model with its own context, GPUs, layers, batch and cache here: open one to set them, or use Add another configuration to serve the same model again with other settings.',
  ],
  ['instance-profile-models-column-name', 'Configuration'],
  ['instance-profile-models-column-model', 'Model'],
  ['instance-profile-model-inline', 'Model: {0}'],
  [
    'instance-profile-shadow-add-unknown',
    'The manager did not answer in time, so the configuration may or may not have been added. Read the list below.',
  ],
  ['instance-profile-shadow-another-row', 'Add another configuration of {0}'],
  ['instance-profile-shadow-another-title', 'Add another configuration of {0}'],
  [
    'instance-profile-shadow-another-note',
    '{1} keeps its own settings. The new configuration starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to {0} reaches both.',
  ],
  ['instance-profile-shadow-another-button', 'Add configuration'],
  ['instance-profile-models-copy-from', 'Configuration to copy'],
  [
    'instance-profile-entry-summary',
    'A configuration of {0} in the instance profile {1}, on the server profile {2}.',
  ],
  [
    'instance-profile-entry-name-locked',
    'Clients select it by the name {0}. The name is fixed when a configuration is added.',
  ],
  [
    'instance-profile-entry-split',
    "This page sets this configuration's context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the model profile {0}, shared by every configuration of it.",
  ],
  [
    'instance-profile-entry-duplicate-hint',
    'To serve this model again here with other hardware settings, use Add another configuration in the list of {0}.',
  ],
  [
    'api-model-profile-assigned',
    '{0} has configurations in {1}, so it cannot be deleted. Remove each configuration from its instance profile first.',
  ],
  [
    'model-profile-placement-elsewhere',
    'Context, GPUs, layers, batch and cache are set for each configuration of this model, in the instance profile that holds it:',
  ],
  [
    'model-profile-delete-blocked',
    'Cannot be deleted while it has configurations: remove each from its instance profile first, listed above.',
  ],
]

test.each(TABLE_WORDS)(
  '90.14: the English of %s is the brief’s words (through en())',
  (key, words) => {
    // The placeholders are filled the same way on both sides, by position.
    const args = ['Qwen3-27B', 'Coder', 'Default']
    const filled = words.replace(
      /\{(\d)\}/g,
      (_, n: string) => args[Number(n)]!,
    )
    expect(en(key, ...args)).toBe(filled)
  },
)

test.each(
  TABLE_WORDS.filter(([key]) => key !== 'instance-profile-model-inline'),
)('90.14: the English of %s no longer says Shadow', (key) => {
  expect(en(key, 'x', 'y', 'z')).not.toMatch(/shadow/i)
})

test('90.14: the Model column words are the brief’s: Model for the head, Model: {0} for the inline line', () => {
  expect(en('instance-profile-models-column-model')).toBe('Model')
  expect(en('instance-profile-model-inline', 'Qwen3-27B')).toBe(
    'Model: Qwen3-27B',
  )
})

test('90.14: the table shows the configuration words on the page (the heading, the head and the Add another name)', async () => {
  const { main } = await loaded()
  const s = await section(main)
  expect(text(s.querySelector('h2'))).toBe('Configurations')
  expect(text(s.querySelector('th')), 'the first head').toBe('Configuration')
  expect(accName(bodyRows(s)[0].cells[0].querySelector('a')!)).toBe('Qwen3-27B')
  expect(accName(document.getElementById(`model-${SHADOW_A}-another`)!)).toBe(
    'Add another configuration of Qwen3-27B',
  )
})

// ── 90.12: the in-cell lines, in the first cell ─────────────────────────

test('90.12: the first cell holds the configuration link, then the Model line, then the placement line, in that order', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const first = bodyRows(s)[0].cells[0]
  const model = first.querySelector('.model-inline')
  const placement = first.querySelector('.placement-inline')
  expect(model, 'the first cell holds .model-inline').not.toBeNull()
  expect(placement, 'the first cell holds .placement-inline').not.toBeNull()
  const link = first.querySelector('a')!
  expect(
    link.compareDocumentPosition(model!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the Model line follows the configuration link',
  ).toBeTruthy()
  expect(
    model!.compareDocumentPosition(placement!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the placement line follows the Model line',
  ).toBeTruthy()
})

test('90.12: the Model line reads "Model: " and the link to the original, the link inside the line', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const line = rowNamed(s, 'Qwen3-27B_cp01').cells[0].querySelector(
    '.model-inline',
  ) as HTMLElement
  expect(text(line), 'the line in the brief’s words').toBe('Model: Qwen3-27B')
  const link = line.querySelector('a')
  expect(link, 'the original is a link inside the line').not.toBeNull()
  expect(link!.getAttribute('href')).toBe(modelProfileHref(SOURCE))
})

test('90.12: the in-cell Model line gives the same link as the Model cell (one link, one target)', async () => {
  const { main } = await loaded()
  const s = await section(main)
  const r = rowNamed(s, 'Gemma3-4B')
  const inline = r.cells[0].querySelector('.model-inline a')
  const cell = r.cells[1].querySelector('a')
  expect(inline, 'the Model line holds a link').not.toBeNull()
  expect(cell, 'the Model cell holds a link').not.toBeNull()
  expect(inline!.getAttribute('href')).toBe(cell!.getAttribute('href'))
  expect(text(inline)).toBe(text(cell))
})

// ── 90.15: the names a screen reader hears ──────────────────────────────

test('90.15: the Add another button is named Add another configuration of Qwen3-27B, and its title is the same name', async () => {
  const { main } = await loaded()
  await section(main)
  const another = document.getElementById(`model-${SHADOW_A}-another`)!
  expect(accName(another)).toBe('Add another configuration of Qwen3-27B')
  expect(another.getAttribute('title')).toBe(accName(another))
})

test('90.15: the remove button is named for the configuration (green guard: the name is unchanged)', async () => {
  const { main } = await loaded()
  await section(main)
  const minus = document.getElementById(`model-${SHADOW_B}-minus`)!
  expect(accName(minus)).toBe(
    'Remove Qwen3-27B_cp01 from this instance profile',
  )
})
