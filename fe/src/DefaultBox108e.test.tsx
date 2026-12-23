// Brief 108e (fe/briefs/108-default-box.md, section 108e): the rest of the ticked
// defaults (DB108e.1), the four new words (DB108e.2), words as the disabled
// input's value, never its placeholder (DB108e.3), words that fit and read as
// words (DB108e.4) and the hints the source disagrees with (DB108e.5). The
// shared row renderer draws the model profile's rows on the configuration page
// too: every row is pinned there, the model rows on the model profile page as
// well. 320 px and the real width are the UX check's probe `default-words-fit`
// (pinned here by source). A test never drives a control whose box is ticked:
// it unticks first. Names `DB108e.n:`.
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
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const HINTS_108E: Record<string, string> = {
  'model-sampling-temperature-hint':
    "How adventurous the output is. Lower = more predictable, higher = more creative.\nDefault: llama.cpp takes the model file's own value, else 0.80; Strata the model card's value for the model family.\nStrata takes 0 or more.\nKey: temperature (llama.cpp's flag --temp)",
  'model-sampling-top-k-hint':
    "Considers only the K likeliest next tokens.\nDefault: llama.cpp takes the model file's own value, else 40; Strata the model card's value.\nStrata takes 1 to 64; on llama.cpp 0 = off.\nKey: top-k",
  'model-sampling-top-p-hint':
    "Considers only the smallest set of likely tokens whose probabilities add up to P (such as 0.95).\nDefault: llama.cpp takes the model file's own value, else 0.95; Strata the model card's value.\nStrata takes above 0 to 1.\nKey: top-p",
  'model-sampling-min-p-hint':
    "Drops tokens less likely than this fraction of the likeliest one.\nDefault: llama.cpp takes the model file's own value, else 0.05; Strata the model card's value, else 0.\nStrata takes 0 to 1.\nKey: min-p",
  'model-sampling-repetition-hint':
    "Above 1 discourages repeating recent tokens (such as 1.1).\nDefault: llama.cpp takes the model file's own value, else 1.0, off; Strata the model card's value, else 1.\nStrata takes above 0.\nKey: repetition-penalty (llama.cpp's flag --repeat-penalty)",
  'model-profile-draft-gpu-layers-hint':
    "How many layers of a separate draft model file run on the GPU.\nFor an MTP head file, which has no layers, 99 puts the draft on the GPU and 0 on the CPU.\nPin a device above: MTP heads crash on an automatic multi-GPU split.\nDisabled with built-in MTP heads.\nDefault: auto, llama.cpp chooses (llama.cpp's own).\nFlag: --n-gpu-layers-draft",
  'field-default-words-parallel': 'auto: 4 slots, one shared cache',
  'field-default-words-no-limit': 'no limit',
  'field-default-words-model': 'read from the model',
}

const FILE: Record<string, string> = JSON.parse(
  readFileSync(join(__dirname, 'strings', 'en_US.json'), 'utf8'),
)
const SHEET = readFileSync(join(__dirname, 'index.css'), 'utf8')
const CHECK = readFileSync(join(__dirname, '..', 'ux', 'check.js'), 'utf8')

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const MODEL_PUT = `/api/profiles/model/${MODEL}`

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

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

// ── The rows (DB108e.1) ─────────────────────────────────────────────────

/** One row: the keys it holds (one label may head several keys, the three
 * n-gram types), its label, and what ticked shows: `value` is a plain number,
 * `words` the key of default words, `fill` its `{0}`. `model`: the row is on the
 * model profile page too. */
type Row = {
  keys: string[]
  label: string
  value?: string
  words?: string
  fill?: string
  model: boolean
}

const NGRAM = (n: string) => [
  `spec-ngram-simple-size-${n}`,
  `spec-ngram-map-k-size-${n}`,
  `spec-ngram-map-k4v-size-${n}`,
]

const ROWS: Row[] = [
  {
    keys: ['parallel'],
    label: 'model-profile-parallel-slots',
    words: 'field-default-words-parallel',
    model: false,
  },
  {
    keys: ['n-cpu-moe'],
    label: 'model-profile-moe-cpu-layers',
    value: '0',
    model: false,
  },
  {
    keys: ['moe-cache-mib'],
    label: 'model-profile-moe-cache',
    value: '0',
    model: false,
  },
  {
    keys: ['n-cpu-ffn'],
    label: 'model-profile-dense-ffn-cpu-layers',
    value: '0',
    model: false,
  },
  {
    keys: ['n-gpu-layers-draft'],
    label: 'model-profile-draft-gpu-layers',
    words: 'field-default-words-llama',
    model: false,
  },
  {
    keys: ['kv-unified-per-slot'],
    label: 'model-profile-per-slot-context',
    words: 'field-default-words-no-limit',
    model: false,
  },
  {
    keys: ['spec-draft-n-ubatch'],
    label: 'model-profile-draft-n-ubatch',
    value: '0',
    model: false,
  },
  {
    keys: ['cache-reuse'],
    label: 'model-profile-cache-reuse',
    value: '0',
    model: true,
  },
  {
    keys: ['reasoning-budget'],
    label: 'model-profile-thinking-budget',
    words: 'field-default-words-no-limit',
    model: true,
  },
  {
    keys: ['n-predict'],
    label: 'model-profile-max-output',
    words: 'field-default-words-no-limit',
    model: true,
  },
  {
    keys: ['temp'],
    label: 'model-sampling-temperature',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['top-k'],
    label: 'model-sampling-top-k',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['top-p'],
    label: 'model-sampling-top-p',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['min-p'],
    label: 'model-sampling-min-p',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['repeat-penalty'],
    label: 'model-sampling-repetition',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['presence-penalty'],
    label: 'model-sampling-presence',
    words: 'model-sampling-default',
    model: true,
  },
  {
    keys: ['image-min-tokens'],
    label: 'model-profile-min-image-tokens',
    words: 'field-default-words-model',
    model: true,
  },
  {
    keys: ['image-max-tokens'],
    label: 'model-profile-max-image-tokens',
    words: 'field-default-words-model',
    model: true,
  },
  {
    keys: ['spec-draft-n-max'],
    label: 'model-profile-draft-n-max',
    value: '3',
    model: true,
  },
  {
    keys: ['spec-draft-p-min'],
    label: 'model-profile-draft-p-min',
    value: '0',
    model: true,
  },
  {
    keys: ['spec-draft-n-min'],
    label: 'model-profile-draft-n-min',
    value: '0',
    model: true,
  },
  {
    keys: ['spec-ngram-mod-n-match'],
    label: 'model-profile-match-length',
    value: '24',
    model: true,
  },
  {
    keys: ['spec-ngram-mod-n-min'],
    label: 'model-profile-min-draft',
    value: '48',
    model: true,
  },
  {
    keys: ['spec-ngram-mod-n-max'],
    label: 'model-profile-max-draft',
    value: '64',
    model: true,
  },
  {
    keys: NGRAM('n'),
    label: 'model-profile-lookup-n-gram',
    value: '12',
    model: true,
  },
  {
    keys: NGRAM('m'),
    label: 'model-profile-draft-m-gram',
    value: '48',
    model: true,
  },
  {
    keys: ['spec-ngram-map-k4v-min-hits'],
    label: 'model-profile-min-hits',
    value: '1',
    model: true,
  },
]

const ALL_KEYS = ROWS.flatMap((r) => r.keys)
const WORDED = ROWS.filter((r) => r.words !== undefined)

/** Every default words text the pages draw, `{0}` filled where a row fills it. */
const WORDS_108E_ALL: string[] = [
  ...Object.entries(FILE)
    .filter(
      ([k, v]) => k.startsWith('field-default-words') && !v.includes('{0}'),
    )
    .map(([, v]) => v),
  ...WORDED.map((r) => wordsOf(r)),
]

/** The words a row shows ticked. */
function wordsOf(r: Row): string {
  return r.fill === undefined ? en(r.words!) : en(r.words!, r.fill)
}

/** A label: a key of the strings file, else the English as the row writes it. */
function labelOf(r: Row): string {
  return r.label.includes('-') && !/^[A-Z]/.test(r.label)
    ? en(r.label)
    : r.label
}

// ── The pages ───────────────────────────────────────────────────────────

function openCards(main: HTMLElement) {
  for (const b of main.querySelectorAll<HTMLElement>(
    'h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
}

/** The configuration page: every key of the rows null, Parallel aside. */
async function entryPage(values: Record<string, string | null> = {}) {
  startAt(`#/profiles/instance/${PROFILE}/models/${MODEL}`)
  const rows: Record<string, string | null> = {}
  for (const k of ALL_KEYS) rows[k] = null
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { ...rows, ...values },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    // Draft GPU layers is enabled only while the model file names a draft file.
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp', 'model-draft': '/m/draft.gguf' },
          {
            enabled: undefined,
            usedBy: [PROFILE],
            values: {
              model: '/m/Qwen3-27B.gguf',
              'spec-type': 'draft-mtp',
              'model-draft': '/m/draft.gguf',
            },
          },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({})),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  openCards(main)
  return { bff, main, put: ENTRY }
}

/** The model profile page: the file holds only its model. `live`: a save
 * lands in the file the next read answers. */
async function modelPage(
  values: Record<string, string | null> = {},
  live = false,
  refusal?: Response,
) {
  startAt(`#/profiles/model/${MODEL}`)
  // The n-gram groups are enabled by the speculator names `spec-type` lists.
  // The image token rows are enabled only while the file names a projector.
  const present: Record<string, string> = {
    'spec-type': 'ngram-mod,ngram-simple,ngram-map-k,ngram-map-k4v',
    mmproj: '/m/mmproj.gguf',
  }
  for (const [k, v] of Object.entries(values)) if (v !== null) present[k] = v
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          {
            revision: 'r1',
            values: { model: '/m/Qwen3-27B.gguf', ...present },
          },
        ),
      ),
    ...(refusal !== undefined
      ? { modelProfileSave: () => refusal }
      : live
        ? {
            modelProfileSave: (body: unknown) => {
              const sent = (body as { values: Record<string, string | null> })
                .values
              for (const [k, v] of Object.entries(sent)) {
                if (v === null) delete present[k]
                else present[k] = v
              }
              return reply(200, { revision: 'r2', running: false })
            },
          }
        : {}),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-assets'),
  })
  openCards(main)
  return { bff, main, put: MODEL_PUT }
}

/** The page a row lives on: the model profile's rows on that page, the rest on
 * the configuration page. */
function pageOf(r: Row) {
  return r.model ? modelPage : entryPage
}

const PAGES = [
  { name: 'the configuration', open: entryPage, only: false },
  { name: 'the model profile', open: modelPage, only: true },
] as const

function groupsOf(main: HTMLElement, r: Row): HTMLElement[] {
  const found = within(main).getAllByRole('group', { name: labelOf(r) })
  expect(found, `${r.keys.join()}: one group per key`).toHaveLength(
    r.keys.length,
  )
  return found
}

const boxIn = (g: HTMLElement) =>
  within(g).getByRole('checkbox', {
    name: en('field-default'),
  }) as HTMLInputElement
const inputIn = (g: HTMLElement) =>
  within(g).getByRole('textbox') as HTMLInputElement

function save(main: HTMLElement) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
}

// ── DB108e.2 and .5: the strings ────────────────────────────────────────

test.each(Object.entries(HINTS_108E))(
  'DB108e.2/.5: %s is the brief text',
  (key, text) => {
    expect(FILE[key]).toBe(text)
  },
)

// ── DB108e.1: every boxed row shows its default while ticked ────────────

/** The span that holds a ticked words default in the control's place. */
const spanIn = (g: HTMLElement) =>
  g.querySelector<HTMLElement>('span.default-words')

// The rows of the model profile (`model`) are pinned on its page, the others on
// the configuration page; the shared renderer draws the same box on both.
test.each(ROWS.map((r) => [r.keys.join('+'), r] as const))(
  'DB108e.1: the ticked %s shows its default',
  async (_k, r) => {
    const { main } = await pageOf(r)()
    for (const g of groupsOf(main, r)) {
      expect(boxIn(g).checked, 'ticked').toBe(true)
      if (r.value !== undefined) {
        const input = inputIn(g)
        expect(input.disabled, 'a number: the disabled input').toBe(true)
        expect(input.value).toBe(r.value)
      } else {
        expect(spanIn(g)?.textContent, 'words: the span').toBe(wordsOf(r))
      }
    }
  },
)

// ── DB108e.4b: ticked words are text in the control's place ─────────────

test.each(WORDED.map((r) => [r.keys[0]!, r] as const))(
  'DB108e.4b: the ticked %s draws no input, a span.default-words named to the box',
  async (_k, r) => {
    const { main } = await pageOf(r)()
    const g = groupsOf(main, r)[0]!
    const span = spanIn(g)!
    expect(span, 'the span').not.toBeNull()
    expect(span.id, 'its id is <control id>-default').toMatch(/-default$/)
    expect(
      document.getElementById(span.id.replace(/-default$/, '-control')),
      'no input with the control id',
    ).toBeNull()
    expect(g.querySelector('input[type=text]'), 'no text input').toBeNull()
    expect(
      (boxIn(g).getAttribute('aria-describedby') ?? '').split(/\s+/),
      'the box names the span',
    ).toContain(span.id)
    for (const label of g.querySelectorAll('label[for]'))
      expect(
        document.getElementById(label.getAttribute('for')!),
        'a label for points at an element that exists',
      ).not.toBeNull()
  },
)

test.each(WORDED.map((r) => [r.keys[0]!, r] as const))(
  'DB108e.4b: unticking %s removes the span, draws the input enabled and empty, keeps the focus on the box and marks the field changed',
  async (_k, r) => {
    const { main } = await pageOf(r)()
    const g = groupsOf(main, r)[0]!
    boxIn(g).focus()
    fireEvent.click(boxIn(g))
    expect(spanIn(g), 'span gone').toBeNull()
    const input = inputIn(g)
    expect(input.disabled).toBe(false)
    expect(input.value).toBe('')
    expect(document.activeElement, 'focus stays on the box').toBe(boxIn(g))
    expect(within(g).queryByText(en('field-changed'))).not.toBeNull()
  },
)

test.each(WORDED.map((r) => [r.keys[0]!, r] as const))(
  'DB108e.4b: ticking %s over a file value sends null, never the words',
  async (_k, r) => {
    const key = r.keys[0]!
    const { bff, main, put } = await pageOf(r)({ [key]: '3' })
    const g = groupsOf(main, r)[0]!
    expect(boxIn(g).checked).toBe(false)
    fireEvent.click(boxIn(g))
    expect(spanIn(g)?.textContent).toBe(wordsOf(r))
    save(main)
    await waitFor(() => expect(bff.to('PUT', put)).toHaveLength(1))
    const body = bff.to('PUT', put)[0]!.body as {
      values: Record<string, unknown>
    }
    expect(body.values).toHaveProperty(key, null)
  },
)

// Unticked means the user sets a value: a blank words field is refused with the
// field's own number error and nothing is sent (the page's other number rows).
test.each([
  ['n-predict', null],
  ['temp', 'field-error-decimal'],
] as const)(
  'DB108e.3: on the model profile page, unticking %s and saving it blank gives the number error and sends nothing',
  async (key, errorKey) => {
    const r = ROWS.find((x) => x.keys[0] === key)!
    const { bff, main, put } = await modelPage()
    const g = groupsOf(main, r)[0]!
    fireEvent.click(boxIn(g))
    expect(inputIn(g).value).toBe('')
    save(main)
    await quiet(bff)
    expect(bff.to('PUT', put), 'nothing sent').toHaveLength(0)
    const input = inputIn(groupsOf(main, r)[0]!)
    expect(input.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
    const linked = (input.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' ')
    expect(linked.trim(), 'an error is linked').not.toBe('')
    if (errorKey !== null) expect(linked).toContain(en(errorKey))
  },
)

test('DB108e.4b: Discard puts the span back after an untick', async () => {
  const r = ROWS.find((x) => x.keys[0] === 'n-predict')!
  const { main } = await modelPage()
  const g = groupsOf(main, r)[0]!
  fireEvent.click(boxIn(g))
  expect(spanIn(g)).toBeNull()
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(boxIn(g).checked).toBe(true)
  expect(spanIn(g)?.textContent).toBe(en('field-default-words-no-limit'))
})

test('DB108e.4b: a read again after a save that ticked the box shows the span', async () => {
  const r = ROWS.find((x) => x.keys[0] === 'n-predict')!
  const { main } = await modelPage({ 'n-predict': '512' }, true)
  fireEvent.click(boxIn(groupsOf(main, r)[0]!))
  save(main)
  await within(main).findByText(en('save-saved'))
  await waitFor(() => expect(boxIn(groupsOf(main, r)[0]!).checked).toBe(true))
  expect(spanIn(groupsOf(main, r)[0]!)?.textContent).toBe(
    en('field-default-words-no-limit'),
  )
})

test('DB108e.4b: a refusal on a ticked words row marks and focuses the box, never the span', async () => {
  const r = ROWS.find((x) => x.keys[0] === 'n-predict')!
  const { main } = await modelPage(
    {},
    false,
    reply(422, {
      key: 'not-one-of',
      args: ['n-predict', 'x', 'a, b'],
      field: 'n-predict',
    }),
  )
  // Dirty the page with another row: Top-k unticked and typed (an unticked
  // blank row is refused by the number check before Save, so it takes a value).
  const topK = groupsOf(
    main,
    ROWS.find((x) => x.keys[0] === 'top-k')!,
  )[0]!
  fireEvent.click(boxIn(topK))
  fireEvent.change(inputIn(topK), { target: { value: '7' } })
  save(main)
  const text = en('api-not-one-of', 'n-predict', 'x', 'a, b')
  await within(groupsOf(main, r)[0]!).findByText(text)
  const box = boxIn(groupsOf(main, r)[0]!)
  expect(box.checked, 'still ticked').toBe(true)
  expect(box.getAttribute('aria-invalid'), 'the box is marked').toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(box),
  )
  expect(spanIn(groupsOf(main, r)[0]!)?.hasAttribute('aria-invalid')).toBe(
    false,
  )
})

test('DB108e.4b: no ticked row holds words in a placeholder or in a disabled text input, on either page', async () => {
  const words = WORDS_108E_ALL
  for (const page of PAGES) {
    const { main } = await page.open()
    const bad = [...main.querySelectorAll<HTMLInputElement>('input[type=text]')]
      .filter(
        (i) =>
          (i.getAttribute('placeholder') ?? '') !== '' ||
          (i.disabled && words.some((w) => i.value === w)),
      )
      .map((i) => i.id)
    expect(bad, `${page.name}`).toEqual([])
    cleanup()
    vi.unstubAllGlobals()
  }
})

/** The rule of the sheet for `span.default-words`: muted, wrapping, not mono. */
function rulesOf(cls: string): string {
  let out = ''
  for (const m of SHEET.matchAll(/([^{}]+)\{([^}]*)\}/g))
    if (new RegExp(`\\.${cls}(?![\\w-])`).test(m[1]!)) out += m[2]!
  return out
}

test('DB108e.4b: the span is muted, wraps (flex 1 1 auto, min-width 0, overflow-wrap anywhere) and is not monospace', () => {
  const css = rulesOf('default-words')
  expect(css, 'a rule for .default-words').not.toBe('')
  expect(css).toMatch(/color:\s*var\(--muted\)/)
  expect(css).toMatch(/flex:\s*1 1 auto/)
  expect(css).toMatch(/min-width:\s*0/)
  expect(css).toMatch(/overflow-wrap:\s*anywhere/)
  expect(css, 'the body font: no mono').not.toMatch(/var\(--mono\)/)
})

test('DB108e.4b (designer review): a legend wraps inside its fieldset: .field-label > span:first-child has min-width 0 and overflow-wrap anywhere', () => {
  const m = [...SHEET.matchAll(/([^{}]+)\{([^}]*)\}/g)].filter((r) =>
    /\.field-label\s*>\s*span:first-child\s*$/.test(
      r[1]!.trim().split(',').pop()!,
    ),
  )
  const css = m.map((r) => r[2]).join('')
  expect(css, 'a rule for .field-label > span:first-child').not.toBe('')
  expect(css).toMatch(/min-width:\s*0/)
  expect(css).toMatch(/overflow-wrap:\s*anywhere/)
})

test('DB108e.4b: a ticked number keeps its disabled input and number class', async () => {
  const r = ROWS.find((x) => x.keys[0] === 'n-cpu-moe')!
  const { main } = await entryPage()
  const input = inputIn(groupsOf(main, r)[0]!)
  expect(input.classList.contains('number')).toBe(true)
  expect(input.disabled).toBe(true)
})

// ── The UX check's probe, by source ─────────────────────────────────────

function stateOf(name: string): string {
  const at = CHECK.indexOf(`name: '${name}',`)
  expect(at, `state ${name}`).toBeGreaterThan(-1)
  const end = CHECK.indexOf('\n  },', at)
  return CHECK.slice(at, end)
}

test('DB108e.4b: the probe default-words-fit reads the span, the sideways scroll and a disabled input still holding words, on the three states', () => {
  expect(CHECK).toMatch(/'default-words-fit':\s*defaultWordsFit/)
  const fn = CHECK.slice(CHECK.indexOf('async function defaultWordsFit'))
  const body = fn.slice(0, fn.indexOf('\n}\n'))
  expect(body, 'the span').toMatch(/span\.default-words/)
  expect(body, 'cut: scrollWidth over clientWidth').toMatch(
    /scrollWidth[^]*clientWidth/,
  )
  expect(body, 'out of its row').toMatch(/getBoundingClientRect/)
  expect(body, 'sideways scroll of the page').toMatch(
    /documentElement\.scrollWidth/,
  )
  expect(body, 'a disabled input holding words').toMatch(/disabled/)
  for (const name of [
    'strata-configuration-entry',
    'server-profile-strata-default-box-108',
    'instance-profile-entry',
  ])
    expect(stateOf(name), name).toMatch(/probe:[^\n]*default-words-fit/)
})
