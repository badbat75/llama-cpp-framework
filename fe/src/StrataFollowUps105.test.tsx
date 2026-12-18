// Brief 105 (fe/briefs/105-strata-follow-ups.md) criteria 105.1 to 105.14: the
// Strata follow-ups. 105.15 is out of this file by the coordinator's decision
// (no web side, no stub row, no UX state). The texts are the brief's English,
// written as literals (not en()), so a red names the text that is missing.
// Names: `105 105.n:`. Green guards are marked `(guard)`.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref, modelProfileHref } from './route.ts'
import {
  build,
  ENGINES_TWO,
  MODEL_POOL as PREP_MODELS,
  scanBody,
} from './test/prepare99.tsx'
import {
  accName,
  en,
  fakeBff,
  modelProfileDoc,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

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

// ── Shared helpers ──────────────────────────────────────────────────────

/** The text of a node as a sighted reader gets it: screen-reader-only text
 *  left out, no-break spaces read as spaces. */
function visibleText(cell: HTMLElement): string {
  const copy = cell.cloneNode(true) as HTMLElement
  copy.querySelectorAll('.visually-hidden').forEach((el) => el.remove())
  return (copy.textContent ?? '')
    .replace(/\u00a0/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The text a screen reader speaks: the aria-hidden dots left out. */
function spokenText(cell: HTMLElement): string {
  const copy = cell.cloneNode(true) as HTMLElement
  copy.querySelectorAll('[aria-hidden="true"]').forEach((el) => el.remove())
  return (copy.textContent ?? '')
    .replace(/\u00a0/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

// ── 105.1 to 105.3: the Placement cell of a Strata row ──────────────────

const STRATA_IP = 'strata-ip'
const STRATA_EDGE = 'strata-edge'
const STRATA_A = 'strata-a'

const STRATA_SERVERS: ServerProfile[] = [
  {
    id: STRATA_EDGE,
    engine: 'strata',
    engineAvailable: true,
    tags: [],
    port: 8081,
  },
]
const STRATA_POOL: InstanceProfile[] = [
  {
    id: STRATA_IP,
    engine: 'strata',
    engineAvailable: true,
    server: STRATA_EDGE,
    models: [STRATA_A],
    usedBy: [],
  },
]
const STRATA_MODELS: ModelProfile[] = [
  {
    id: STRATA_A,
    engine: 'strata',
    engineAvailable: true,
    usedBy: [STRATA_IP],
    model: '',
  },
]
const STRATA_NAMES: ProfileNamesBody = {
  server: { [STRATA_EDGE]: 'Edge' },
  instance: { [STRATA_IP]: 'Strata' },
  model: { [STRATA_A]: 'strata-a' },
}

/** One configuration row of the Strata instance profile, as GET answers it. */
function entry(id: string, name: string, values: Record<string, string>) {
  return {
    id,
    name,
    shadowOf: { id: STRATA_A, name: 'strata-a' },
    keys: Object.keys(values).length,
    enabled: false,
    values,
  }
}

/** The Strata instance profile page with its Configurations table drawn. */
async function strataPage(rows: ReturnType<typeof entry>[]) {
  startAt(instanceProfileHref(STRATA_IP))
  const bff = fakeBff({
    instanceProfiles: STRATA_POOL,
    serverProfiles: STRATA_SERVERS,
    modelProfiles: STRATA_MODELS,
    profileNames: STRATA_NAMES,
    instanceProfile: () =>
      reply(200, {
        id: STRATA_IP,
        server: STRATA_EDGE,
        models: rows,
        usedBy: [],
        revision: 'r1',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: STRATA_IP })
  await waitFor(() =>
    expect(main.querySelector('table.instance-profile-models')).not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main }
}

/** The Placement cell (the third column) of the row whose configuration link reads `name`. */
function placementOf(main: HTMLElement, name: string): HTMLElement {
  const table = main.querySelector('table.instance-profile-models')!
  const tr = [...table.querySelectorAll<HTMLTableRowElement>('tbody tr')].find(
    (r) => {
      const a = r.querySelector('a')
      return a !== null && accName(a) === name
    },
  )
  expect(tr, `a row named ${name}`).toBeDefined()
  return tr!.querySelectorAll('td')[2] as HTMLElement
}

// 105.1: an entry with no keys on a Strata profile

test('105 105.1: a Strata entry with no keys reads, muted, "Strata\'s choice"', async () => {
  const { main } = await strataPage([entry('a1b2c3d4', 'Qwen-fast', {})])
  const cell = placementOf(main, 'Qwen-fast')
  expect(visibleText(cell)).toBe("Strata's choice")
  expect(cell.querySelector('.muted'), 'the line is muted').not.toBeNull()
})

test('105 105.1: the llama.cpp defaults text is never shown on a Strata profile page', async () => {
  const { main } = await strataPage([entry('a1b2c3d4', 'Qwen-fast', {})])
  expect(main.textContent ?? '').not.toContain("llama.cpp's defaults")
})

test('105 105.1: the Start from line of a Strata profile reads "Strata\'s defaults", not llama.cpp\'s', async () => {
  const { main } = await strataPage([entry('a1b2c3d4', 'Qwen-fast', {})])
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  expect(
    await within(main).findByRole('radio', { name: "Strata's defaults" }),
  ).toBeDefined()
  expect(
    within(main).queryByRole('radio', { name: "llama.cpp's defaults" }),
    'no llama.cpp line on a Strata page',
  ).toBeNull()
})

// 105.2: the Strata parts, in the order and with the separators of 86.6

test('105 105.2: a Strata entry with max-context and gpu reads "ctx 8192 · GPU 0, 1 · 2 more"', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', {
      'max-context': '8192',
      gpu: '0,1',
      kv: 'q4_0',
      vision: 'cpu',
    }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe(
    'ctx 8192 · GPU 0, 1 · 2 more',
  )
})

test('105 105.2: a Strata entry with only gpu reads "GPU 0"', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', { gpu: '0' }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe('GPU 0')
})

test('105 105.2: a Strata entry with max-context and one other key reads "ctx 8192 · 1 more"', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', { 'max-context': '8192', kv: 'q4_0' }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe('ctx 8192 · 1 more')
})

test('105 105.2: a Strata entry is spoken as "ctx 8192, GPU 0, 1, 2 more" (the dots aria-hidden)', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', {
      'max-context': '8192',
      gpu: '0,1',
      kv: 'q4_0',
      vision: 'cpu',
    }),
  ])
  expect(spokenText(placementOf(main, 'Qwen-fast'))).toBe(
    'ctx 8192, GPU 0, 1, 2 more',
  )
})

// 105.3: keys Strata does not place fall to the count; no claim about GPUs

test('105 105.3 (guard): a Strata entry with kv only reads "1 setting", with no GPU claim', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', { kv: 'q4_0' }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe('1 setting')
})

test('105 105.3: a Strata entry with two keys and no gpu or max-context reads "2 settings"', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', { kv: 'q4_0', vision: 'cpu' }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe('2 settings')
})

test('105 105.3: device is not a Strata placed key, so a Strata entry with only device reads "1 setting"', async () => {
  const { main } = await strataPage([
    entry('a1b2c3d4', 'Qwen-fast', { device: 'CUDA0' }),
  ])
  expect(visibleText(placementOf(main, 'Qwen-fast'))).toBe('1 setting')
})

// ── 105.4 to 105.6: the Strata model profile's summary line ─────────────

/** A Strata model profile's document (98c section 1): `values` holds its keys. */
function strataModelDoc(values: Record<string, string>) {
  return {
    id: STRATA_A,
    name: STRATA_A,
    engine: 'strata',
    engineAvailable: true,
    values,
    projectUrl: null,
    revision: 'r-strata-m1',
    usedBy: [],
    tags: [],
    shadows: [],
  }
}

/** The Strata model profile page, its first card drawn. */
async function strataModel(values: Record<string, string>) {
  startAt(modelProfileHref(STRATA_A))
  const bff = fakeBff({
    profileNames: { server: {}, instance: {}, model: { [STRATA_A]: STRATA_A } },
    modelProfile: () => reply(200, strataModelDoc(values)),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en('strata-model-files') },
    { timeout: 1500 },
  )
  return { bff, main }
}

/** The page's summary line: the plain paragraph under the h1. */
function summaryOf(main: HTMLElement): HTMLElement {
  const summary = main.querySelector<HTMLElement>('.model-profile-summary')
  expect(summary, 'the summary line').not.toBeNull()
  return summary!
}

// 105.4: the first line, by the first that applies

test('105 105.4: with a pack folder the summary reads "Engine Strata, pack qwen", the last segment of the path', async () => {
  const { main } = await strataModel({
    pack: '/var/lib/private-ai/strata/packs/qwen',
    native: '/var/lib/private-ai/strata/models/qwen.gguf',
  })
  expect(summaryOf(main).textContent).toBe('Engine Strata, pack qwen')
})

test('105 105.4: a pack folder written with backslashes names its last segment', async () => {
  const { main } = await strataModel({ pack: 'C:\\strata\\packs\\qwen-pack' })
  expect(summaryOf(main).textContent).toBe('Engine Strata, pack qwen-pack')
})

test('105 105.4: a pack wins over a native file: the summary names the pack', async () => {
  const { main } = await strataModel({
    pack: '/var/lib/private-ai/strata/packs/qwen',
    native: '/var/lib/private-ai/strata/models/other.gguf',
  })
  expect(summaryOf(main).textContent).toBe('Engine Strata, pack qwen')
})

test('105 105.4: with no pack and a native model file the summary reads "Engine Strata, model file qwen.gguf"', async () => {
  const { main } = await strataModel({
    native: '/var/lib/private-ai/strata/models/qwen.gguf',
  })
  expect(summaryOf(main).textContent).toBe(
    'Engine Strata, model file qwen.gguf',
  )
})

test('105 105.4: with neither a pack nor a native file the summary says what to set', async () => {
  const { main } = await strataModel({})
  expect(summaryOf(main).textContent).toBe(
    'Engine Strata: set a pack folder or a native model file to serve it',
  )
})

// 105.5: a plain paragraph that follows the saved values

test('105 105.5: the Strata summary is a plain paragraph in none of the live regions', async () => {
  const { main } = await strataModel({ pack: '/var/lib/packs/qwen' })
  const summary = summaryOf(main)
  expect(summary.tagName).toBe('P')
  expect(summary.getAttribute('role'), 'no role').toBeNull()
  expect(summary.getAttribute('aria-live'), 'no aria-live').toBeNull()
  expect(
    summary.closest('[role="status"], [aria-live]'),
    'no live ancestor',
  ).toBeNull()
})

test('105 105.5: typing in the pack field does not change the summary, which follows the saved values', async () => {
  const { main } = await strataModel({ pack: '/var/lib/packs/qwen' })
  expect(summaryOf(main).textContent).toBe('Engine Strata, pack qwen')
  const pack = within(
    within(main).getByRole('group', { name: en('strata-model-pack') }),
  ).getByRole('textbox', { name: en('strata-model-pack') }) as HTMLInputElement
  fireEvent.change(pack, { target: { value: '/var/lib/packs/typed-now' } })
  expect(summaryOf(main).textContent).toBe('Engine Strata, pack qwen')
})

// 105.6: the llama.cpp line is unchanged

test('105 105.6 (guard): the llama.cpp summary line keeps its words', async () => {
  startAt(modelProfileHref('Qwen3-27B'))
  fakeBff({
    modelProfile: () => reply(200, modelProfileDoc({ model: '/m/Qwen.gguf' })),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(main.querySelector('.model-profile-summary')).not.toBeNull(),
  )
  expect(summaryOf(main).textContent).toBe('Engine llama.cpp, model Qwen.gguf')
})

// ── 105.7 and 105.8: the prepare's done row names the configuration ─────

const PREP_PROFILE = 'strata-ip'
const PREP_MODEL = 'strata-a'
const PREP_NEW = 'ab12cd34'
const PREP_JOB = 'pr00000001'

/** Names of the done row: the instance profile's name, the model profile's. */
const DONE_NAMES: ProfileNamesBody = {
  server: { [STRATA_EDGE]: 'Edge' },
  instance: { [PREP_PROFILE]: 'Strata' },
  model: { [PREP_MODEL]: 'Qwen strata' },
}

/** The rows GET /api/downloads answers for the list page. */
let jobs: Record<string, unknown>[] = []

/** A done Strata row whose configuration is `shadow` ("profile/model"). */
function doneRow(
  shadow: string | null,
  state = 'done',
): Record<string, unknown> {
  return {
    job: PREP_JOB,
    state,
    name: 'qwen-pack',
    repo: '',
    done: 1,
    total: 1,
    profile: PREP_NEW,
    error: null,
    engine: 'strata',
    phase: null,
    shadow,
  }
}

/** The list page with the Download panel; `names` answers GET /api/profiles/names. */
async function donePage(names: BffOptions['profileNames']) {
  startAt('#/profiles/model')
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfiles: PREP_MODELS,
    profileNames: names,
    downloads: () => reply(200, { jobs }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  const panel = await waitForPanel(main)
  return { bff, main, panel }
}

/** The Download panel of the page (its section), once drawn. */
async function waitForPanel(main: HTMLElement): Promise<HTMLElement> {
  await waitFor(() =>
    expect(main.querySelector('section.download-panel')).not.toBeNull(),
  )
  return main.querySelector('section.download-panel') as HTMLElement
}

/** The paragraph of the done row that starts with "Added to". */
function shadowLine(panel: HTMLElement): HTMLElement {
  return within(panel).getByText(
    (_, el) =>
      el?.tagName === 'P' && (el.textContent ?? '').startsWith('Added to '),
  )
}

test('105 105.7: a done row with a shadow names the instance profile and the configuration, by name', async () => {
  jobs = [doneRow(null, 'running')]
  const { panel } = await donePage(DONE_NAMES)
  jobs = [doneRow(`${PREP_PROFILE}/${PREP_MODEL}`)]
  await waitFor(
    () =>
      expect(shadowLine(panel).textContent).toBe(
        'Added to Strata as Qwen strata.',
      ),
    { timeout: 6000 },
  )
  const line = shadowLine(panel)
  const link = within(line).getByRole('link', { name: 'Qwen strata' })
  expect(link.getAttribute('href')).toBe(
    `#/profiles/instance/${PREP_PROFILE}/models/${PREP_MODEL}`,
  )
})

test('105 105.8: a done row whose instance profile has no name shows the id, and the model line its id too', async () => {
  jobs = [doneRow(null, 'running')]
  const { panel } = await donePage({
    server: { [STRATA_EDGE]: 'Edge' },
    instance: {},
    model: { [PREP_MODEL]: 'Qwen strata' },
  })
  jobs = [doneRow(`${PREP_PROFILE}/${PREP_MODEL}`)]
  await waitFor(
    () =>
      expect(shadowLine(panel).textContent).toBe(
        'Added to strata-ip as Qwen strata.',
      ),
    { timeout: 6000 },
  )
})

// ── 105.9 and 105.10: a discard on the model page says it ───────────────

const DISCARD_NAME = 'qwen-pack'
const DISCARDED = `The partial files of ${DISCARD_NAME} were discarded.`

/** A cancelled Strata prepare, the row a Discard acts on. */
function cancelledRow(): Record<string, unknown> {
  return {
    job: PREP_JOB,
    state: 'cancelled',
    name: DISCARD_NAME,
    repo: '',
    done: 1,
    total: 2,
    profile: null,
    error: null,
    engine: 'strata',
    phase: 'Converting the weights',
    shadow: null,
  }
}

/** The llama.cpp model page, whose Download panel holds the Strata prepare. */
async function discardPage(options: BffOptions = {}) {
  startAt(modelProfileHref('Qwen3-27B'))
  const bff = fakeBff({
    engines: ENGINES_TWO,
    modelProfile: () => reply(200, modelProfileDoc({}, { name: 'Qwen 27B' })),
    profileNames: {
      server: {},
      instance: {},
      model: { 'Qwen3-27B': 'Qwen 27B' },
    },
    downloads: () => reply(200, { jobs }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  const panel = await waitForPanel(main)
  return { bff, main, panel }
}

/** Rules whose selector holds :empty and takes no space (page level). */
function emptyCollapseRules(): string[] {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
    .filter(
      ([, sel, body]) =>
        sel.includes(':empty') &&
        !sel.trim().startsWith('.assets-card') &&
        /status/.test(sel) &&
        /display:\s*none|margin(-block)?:\s*0/.test(body),
    )
    .map(([, sel]) => sel.trim())
}

test('105 105.10: the status paragraph is in the page from load, empty, and takes no visible space', async () => {
  jobs = [cancelledRow()]
  const { main } = await discardPage({ downloadDiscard: () => reply(204) })
  // 116 CL116.4: an always-mounted status wrapper sits right after the summary, so the discard status is the one after it.
  const next = summaryOf(main).nextElementSibling
    ?.nextElementSibling as HTMLElement | null
  expect(
    next?.getAttribute('role'),
    'a status paragraph under the summary',
  ).toBe('status')
  expect(next?.textContent).toBe('')
  expect(
    next?.hasAttribute('hidden') || emptyCollapseRules().length > 0,
    'hidden while empty: the hidden attribute or a page-level :empty rule',
  ).toBe(true)
})

test('105 105.9: a 204 on Discard says the discard in the status paragraph under the summary line', async () => {
  jobs = [cancelledRow()]
  const { main, panel } = await discardPage({
    downloadDiscard: () => reply(204),
  })
  fireEvent.click(
    within(panel).getByRole('button', { name: en('prepare-discard') }),
  )
  jobs = []
  await waitFor(() =>
    expect(
      summaryOf(main).nextElementSibling?.nextElementSibling?.textContent,
    ).toBe(DISCARDED),
  )
  expect(
    summaryOf(main).nextElementSibling?.nextElementSibling?.getAttribute(
      'role',
    ),
  ).toBe('status')
})

/** The status elements that carry the discard sentence. */
function discardLines(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[role="status"]')].filter(
    (el) => el.textContent === DISCARDED,
  )
}

test('105 105.10: a new prepare after the discard takes the discard line away', async () => {
  jobs = [cancelledRow()]
  const { main, panel } = await discardPage({
    downloadDiscard: () => reply(204),
    strataScan: () => scanBody([build()]),
  })
  fireEvent.click(
    within(panel).getByRole('button', { name: en('prepare-discard') }),
  )
  jobs = []
  await waitFor(() => expect(discardLines(main)).toHaveLength(1))
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-open') }),
  )
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-start') }),
  )
  await waitFor(() => expect(discardLines(main)).toHaveLength(0))
  // emptied, not unmounted
  expect(
    summaryOf(main).nextElementSibling?.nextElementSibling?.getAttribute(
      'role',
    ),
  ).toBe('status')
  expect(
    summaryOf(main).nextElementSibling?.nextElementSibling?.textContent,
  ).toBe('')
})

test('105 105.10: after the discard the sentence lives in exactly one element', async () => {
  jobs = [cancelledRow()]
  const { main, panel } = await discardPage({
    downloadDiscard: () => reply(204),
  })
  fireEvent.click(
    within(panel).getByRole('button', { name: en('prepare-discard') }),
  )
  jobs = []
  await waitFor(() =>
    expect(
      [...main.querySelectorAll<HTMLElement>('[role="status"]')].filter(
        (el) => el.textContent === DISCARDED,
      ),
    ).toHaveLength(1),
  )
})

// ── 105.12 to 105.14: the delete's shared-file refusal names the others ─

const OLD = 'Old-Coder'
const OLD_LIST: ModelProfile[] = [
  {
    id: OLD,
    engine: 'llama.cpp',
    engineAvailable: true,
    model: '/m/old/Old-Coder.gguf',
    usedBy: [],
  },
]
const MODEL_ROW = {
  role: 'model',
  path: '/m/old/Old-Coder.gguf',
  shards: 1,
  size: 1073741824,
  usedBy: [],
  deletable: true,
}
const VISION_PATH = '/m/vision/mmproj-Qwen4.gguf'
const VISION_BASE = 'mmproj-Qwen4.gguf'
const VISION_ROW = {
  role: 'mmproj',
  path: VISION_PATH,
  shards: 1,
  size: 899678208,
  usedBy: [],
  deletable: true,
}
const VISION_IN_USE = { ...VISION_ROW, usedBy: ['coder', 'Qwen4 vision'] }
const DELETE_PREFIX = 'Delete the model profile Old-Coder?'

/** The list page, the delete of Old-Coder answered 409 with `args`. The file
 *  list is read once before the 409 and again after it (the 48.31 flow). */
async function sharedDelete(args: unknown[]) {
  let reads = 0
  startAt('#/profiles/model')
  const bff = fakeBff({
    modelProfiles: OLD_LIST,
    modelProfileFiles: () => {
      reads += 1
      return reply(200, {
        files:
          reads === 1 ? [MODEL_ROW, VISION_ROW] : [MODEL_ROW, VISION_IN_USE],
      })
    },
    modelProfileDeleteWithFiles: () =>
      reply(409, { key: 'model-profile-file-shared', args }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  const table = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  fireEvent.click(
    within(table).getByRole('button', {
      name: en('model-profiles-delete-row', OLD),
    }),
  )
  const group = await within(main).findByRole('group', {
    name: (n) => n.startsWith(DELETE_PREFIX),
  })
  fireEvent.click(
    await within(group).findByRole('checkbox', {
      name: (n) => n.includes(VISION_BASE),
    }),
  )
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  return { bff, main, group, reads: () => reads }
}

test('105 105.12 (112 SA112.16): a 409 with the other profiles shows a p and a list of exactly those profiles, a name with a comma one item', async () => {
  const { group } = await sharedDelete([VISION_PATH, 'coder', 'Qwen4, vision'])
  const alert = await within(group).findByRole('alert')
  expect(alert.tagName).toBe('DIV')
  const p = alert.querySelector('p')
  expect(p?.textContent).toBe(
    'Nothing was removed. mmproj-Qwen4.gguf is also used by these model profiles:',
  )
  expect(Array.from(alert.children).map((c) => c.tagName)).toEqual([
    'P',
    'UL',
    'P',
  ])
  expect(alert.lastElementChild?.textContent).toBe(
    'Its box is now unavailable: delete again without it.',
  )
  const ul = alert.querySelector('ul')
  expect(ul, 'a ul right after the p').not.toBeNull()
  expect(p?.nextElementSibling).toBe(ul)
  expect(
    Array.from(ul!.querySelectorAll('li')).map((li) => li.textContent),
  ).toEqual(['coder', 'Qwen4, vision'])
})

test('105 105.12 (guard): a 409 with one argument (an older manager) keeps the old alert text', async () => {
  const { group } = await sharedDelete([VISION_PATH])
  expect(
    await within(group).findByText(
      en('api-model-profile-file-shared', VISION_BASE),
    ),
  ).toBeDefined()
})

test("105 105.13 (guard): the alert is the group's, the files are read again and that file's box is disabled", async () => {
  const { group, reads } = await sharedDelete([
    VISION_PATH,
    'coder, Qwen4 vision',
  ])
  expect(await within(group).findByRole('alert')).toBeDefined()
  await waitFor(() => expect(reads()).toBe(2))
  await waitFor(() =>
    expect(
      (
        within(group).getByRole('checkbox', {
          name: (n) => n.includes(VISION_BASE),
        }) as HTMLInputElement
      ).disabled,
    ).toBe(true),
  )
})

test('105 105.14: a list of six other profiles is shown whole in the alert, with no name cut', async () => {
  const { group } = await sharedDelete([
    VISION_PATH,
    'a-one, b-two, c-three, d-four, e-five, f-six',
  ])
  const alert = await within(group).findByRole('alert')
  expect(alert.textContent).toContain(
    'a-one, b-two, c-three, d-four, e-five, f-six',
  )
})
