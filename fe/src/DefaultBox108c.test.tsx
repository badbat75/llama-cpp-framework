// Brief 108c (fe/briefs/108-default-box.md): the Strata configuration page
// (`StrataEntryCards.tsx`) and the Strata model profile's Shape. Criteria
// DB108c.1 to DB108c.4 and DB108c.6; DB108c.5 (gpu, layer-split) and the
// expert cache are brief 109's (StrataGpuSplit109.test.tsx). Names `DB108c.n:`.
// The checked-and-enabled probe and the 320 px lines are the UX check's.
// A test never drives a control whose box is ticked: it unticks first.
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
import { instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const PROFILE = 'strata-ip'
const SERVER = 'strata-edge'
const ORIGINAL = 'strata-a'
const ENTRY = 'a1b2c3d4'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`
const MODEL_HASH = '#/profiles/model/strata-a'
const MODEL_PATH = '/api/profiles/model/strata-a'
const NAMES = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [ORIGINAL]: 'strata-a' },
}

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

function strataEntry(values: Record<string, string | null> = {}) {
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  return instanceProfileModelEntryDoc(
    { ...none, ...values },
    {
      profile: PROFILE,
      server: SERVER,
      model: ENTRY,
      name: 'Qwen-fast',
      shadowOf: { id: ORIGINAL, name: 'strata-a' },
      engine: 'strata',
      engineAvailable: true,
      enabled: true,
      revision: 'r-108c-1',
    },
  )
}

/** The configuration page, once its name field is drawn, with the Context and
 * memory card open. `entryOf` answers a reread after a save. */
async function page(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
  mmproj = false,
) {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  let current = values
  const bff = fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        engine: 'strata',
        engineAvailable: true,
        server: SERVER,
        models: [ORIGINAL],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: SERVER, engine: 'strata', engineAvailable: true, tags: [] },
    ],
    modelProfiles: [
      {
        id: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '',
      },
    ],
    profileNames: NAMES,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [
          {
            id: ENTRY,
            name: 'Qwen-fast',
            keys: 3,
            enabled: true,
            shadowOf: null,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, strataEntry(current)),
    instanceProfileModelSave: (body: unknown) => {
      const sent = (body as { values: Record<string, string | null> }).values
      current = { ...current, ...sent }
      return reply(200, { revision: 'r-108c-2', running: [], notConverged: [] })
    },
    serverProfile: () => reply(200, { ...serverDoc0(), backends: ['hip'] }),
    modelProfile: () =>
      reply(200, {
        id: ORIGINAL,
        name: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        values: {
          pack: '/var/lib/private-ai/strata/packs/qwen',
          native: '/var/lib/private-ai/strata/models/qwen.gguf',
          ...(mmproj ? { mmproj: '/m/mmproj.gguf' } : {}),
        },
        projectUrl: null,
        revision: 'r-strata-m1',
        usedBy: [],
        tags: [],
        shadows: [],
      }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  const toggle = within(main).getByRole('button', {
    name: en('strata-entry-memory'),
  })
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
  return { bff, main }
}

function serverDoc0() {
  return {
    id: SERVER,
    engine: 'strata',
    engineAvailable: true,
    values: { Backend: 'hip' },
    revision: 'r-s1',
    usedBy: [],
    tags: [],
  }
}

const group = (main: HTMLElement, key: string) =>
  within(main).getByRole('group', { name: en(key) })
const boxOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
const selectOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('combobox', {
    name: en(key),
  }) as HTMLSelectElement
const textOf = (main: HTMLElement, key: string) =>
  within(group(main, key)).getByRole('textbox', {
    name: en(key),
  }) as HTMLInputElement

function texts(select: HTMLSelectElement): string[] {
  return [...select.options].map((o) => o.textContent ?? '')
}

function shown(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

function save(main: HTMLElement) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
}

function changedMark(main: HTMLElement, key: string) {
  return within(group(main, key)).queryByText(en('field-changed'))
}

function putsOf(
  bff: { to: (m: string, p: string) => { body: unknown }[] },
  path: string,
) {
  return bff
    .to('PUT', path)
    .map((p) => (p.body as { values: Record<string, unknown> }).values)
}

const KV = 'strata-entry-kv'
const MMAP = 'strata-entry-mmap'
const PREFILL = 'strata-entry-prefill'
const VISION = 'strata-entry-vision-label'

// ── DB108c.1: the KV cache format ───────────────────────────────────────

test('DB108c.1: the KV cache format lists no default option and shows its box', async () => {
  const { main } = await page({})
  expect(texts(selectOf(main, KV))).not.toContain(en('option-default'))
  for (const o of ['int8', 'q4_0', 'k8v4', 'fp16'])
    expect(texts(selectOf(main, KV))).toContain(o)
  expect(boxOf(main, KV)).toBeDefined()
})

test('DB108c.1: no kv key: the box is ticked and the select is disabled, showing fp16 (never int8)', async () => {
  const { main } = await page({})
  expect(boxOf(main, KV).checked).toBe(true)
  expect(selectOf(main, KV).disabled).toBe(true)
  expect(shown(selectOf(main, KV))).toBe('fp16')
})

test('DB108c.1: kv = int8 in the file: the box is unticked and the select is enabled at int8', async () => {
  const { main } = await page({ kv: 'int8' })
  expect(boxOf(main, KV).checked).toBe(false)
  expect(selectOf(main, KV).disabled).toBe(false)
  expect(shown(selectOf(main, KV))).toBe('int8')
})

test('DB108c.1: from an explicit int8, ticking and saving sends kv null, and the reread shows the box ticked at fp16', async () => {
  const { bff, main } = await page({ kv: 'int8' })
  fireEvent.click(boxOf(main, KV))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ kv: null }])
  await waitFor(() => expect(boxOf(main, KV).checked).toBe(true))
  expect(selectOf(main, KV).disabled).toBe(true)
  expect(shown(selectOf(main, KV))).toBe('fp16')
})

test('DB108c.1: from no key, unticking leaves the select at fp16, marks the field changed, and Save sends fp16', async () => {
  const { bff, main } = await page({})
  expect(changedMark(main, KV)).toBeNull()
  fireEvent.click(boxOf(main, KV))
  expect(selectOf(main, KV).disabled).toBe(false)
  expect(shown(selectOf(main, KV))).toBe('fp16')
  expect(changedMark(main, KV)).not.toBeNull()
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ kv: 'fp16' }])
})

test('DB108c.1: no kv key and an untouched page sends nothing for kv, and ticking again clears the mark', async () => {
  const { bff, main } = await page({})
  fireEvent.click(boxOf(main, KV))
  fireEvent.click(boxOf(main, KV))
  expect(changedMark(main, KV)).toBeNull()
  save(main)
  await quiet(bff)
  expect(bff.to('PUT', ENTRY_PATH)).toHaveLength(0)
})

test('DB108c.1: a kv value the select does not list is its extra last option, selected as written', async () => {
  const { main } = await page({ kv: 'fp8' })
  expect(boxOf(main, KV).checked).toBe(false)
  const select = selectOf(main, KV)
  expect(texts(select).at(-1)).toBe('fp8')
  expect(shown(select)).toBe('fp8')
})

test('DB108c.1: a chosen kv survives ticking and unticking', async () => {
  const { main } = await page({ kv: 'q4_0' })
  fireEvent.click(boxOf(main, KV))
  fireEvent.click(boxOf(main, KV))
  expect(shown(selectOf(main, KV))).toBe('q4_0')
})

test('DB108c.1: a kv key from the file, unticked and a new format chosen, sends it', async () => {
  const { bff, main } = await page({ kv: 'int8' })
  const select = selectOf(main, KV)
  const q4 = [...select.options].find((o) => o.textContent === 'q4_0')!
  fireEvent.change(select, { target: { value: q4.value } })
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ kv: 'q4_0' }])
})

// ── DB108c.2: Read experts from the file ────────────────────────────────

test('DB108c.2: Read experts lists no default option; no key: box ticked, select disabled showing off', async () => {
  const { main } = await page({})
  expect(texts(selectOf(main, MMAP))).not.toContain(en('option-default'))
  expect(boxOf(main, MMAP).checked).toBe(true)
  expect(selectOf(main, MMAP).disabled).toBe(true)
  expect(shown(selectOf(main, MMAP))).toBe(en('option-off'))
  expect(texts(selectOf(main, MMAP))).toContain(en('option-on'))
})

test('DB108c.2: unticking from no key shows off, marks the field changed and Save sends off', async () => {
  const { bff, main } = await page({})
  fireEvent.click(boxOf(main, MMAP))
  expect(selectOf(main, MMAP).disabled).toBe(false)
  expect(shown(selectOf(main, MMAP))).toBe(en('option-off'))
  expect(changedMark(main, MMAP)).not.toBeNull()
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ 'mmap-experts': 'false' }])
})

test('DB108c.2: a file with mmap-experts on shows the box unticked at on; ticking sends null', async () => {
  const { bff, main } = await page({ 'mmap-experts': 'true' })
  expect(boxOf(main, MMAP).checked).toBe(false)
  expect(shown(selectOf(main, MMAP))).toBe(en('option-on'))
  fireEvent.click(boxOf(main, MMAP))
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ 'mmap-experts': null }])
})

// ── DB108c.3: Prompt chunk (prefill) ────────────────────────────────────

const spanOf = (main: HTMLElement, label: string) =>
  boxOf(main, label)
    .closest('fieldset')!
    .querySelector<HTMLElement>('span.default-words')

test('DB108c.3: Prompt chunk takes the box; ticked, a span holds the default words in place of the input, not auto (108e.4b)', async () => {
  const { main } = await page({})
  expect(boxOf(main, PREFILL).checked).toBe(true)
  expect(spanOf(main, PREFILL)?.textContent).toBe(
    en('field-default-words-engine'),
  )
  expect(
    boxOf(main, PREFILL).closest('fieldset')!.querySelector('input[type=text]'),
  ).toBeNull()
})

test('DB108c.3: a file prefill shows the box unticked and the value; ticking shows the default words and Save sends null', async () => {
  const { bff, main } = await page({ prefill: '1024' })
  expect(boxOf(main, PREFILL).checked).toBe(false)
  expect(textOf(main, PREFILL).value).toBe('1024')
  fireEvent.click(boxOf(main, PREFILL))
  expect(spanOf(main, PREFILL)?.textContent).toBe(
    en('field-default-words-engine'),
  )
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ prefill: null }])
})

test('DB108c.3 (DB108a.9): unticking prefill with no text marks the field changed, and Discard restores the ticked box', async () => {
  const { main } = await page({})
  fireEvent.click(boxOf(main, PREFILL))
  expect(changedMark(main, PREFILL), 'marked').not.toBeNull()
  expect(group(main, PREFILL).className).toMatch(/\bchanged\b/)
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(boxOf(main, PREFILL).checked, 'the box is back').toBe(true)
  expect(changedMark(main, PREFILL)).toBeNull()
})

test('DB108c.3 (amended by DB108e.4b): ticked, the prompt chunk draws a span and no input; unticked the input keeps the narrow number width', async () => {
  const { main } = await page({})
  expect(spanOf(main, PREFILL), 'ticked: span').not.toBeNull()
  fireEvent.click(boxOf(main, PREFILL))
  const input = textOf(main, PREFILL)
  expect(input.classList.contains('number'), 'unticked: narrow').toBe(true)
  expect(input.classList.contains('words'), 'no words class').toBe(false)
  expect(spanOf(main, PREFILL), 'unticked: no span').toBeNull()
})

test('DB108c.3: auto may still be typed: unticked from no key, typing auto sends auto', async () => {
  const { bff, main } = await page({})
  fireEvent.click(boxOf(main, PREFILL))
  expect(textOf(main, PREFILL).disabled).toBe(false)
  fireEvent.change(textOf(main, PREFILL), { target: { value: 'auto' } })
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ prefill: 'auto' }])
})

test('DB108c.3: a file prefill of auto stays unticked, showing auto', async () => {
  const { main } = await page({ prefill: 'auto' })
  expect(boxOf(main, PREFILL).checked).toBe(false)
  expect(textOf(main, PREFILL).value).toBe('auto')
})

test('DB108c.3: unticked and left empty, the field is changed and Save sends prefill null', async () => {
  const { bff, main } = await page({})
  fireEvent.click(boxOf(main, PREFILL))
  expect(textOf(main, PREFILL).disabled).toBe(false)
  expect(changedMark(main, PREFILL)).not.toBeNull()
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ prefill: null }])
})

test('DB108c.3: the prompt chunk input takes the word auto, so it has no numeric keyboard hint', async () => {
  const { main } = await page({})
  fireEvent.click(boxOf(main, PREFILL))
  expect(textOf(main, PREFILL).getAttribute('inputmode')).toBeNull()
})

// ── DB108c.4: the Picture reader keeps no box ───────────────────────────

test('DB108c.4: the Picture reader has no Default box; no key and vision = off both show off, enabled', async () => {
  const files: Record<string, string>[] = [{}, { vision: 'off' }]
  for (const values of files) {
    const { main } = await page(values, {}, true)
    const g = group(main, VISION)
    expect(within(g).queryByRole('checkbox')).toBeNull()
    expect(shown(selectOf(main, VISION))).toBe(en('strata-vision-off'))
    expect(selectOf(main, VISION).disabled).toBe(false)
    cleanup()
  }
})

test('DB108c.4: Save never writes off: a file without vision, choosing off after gpu and back sends nothing for it', async () => {
  const { bff, main } = await page({ vision: 'gpu' }, {}, true)
  const select = selectOf(main, VISION)
  const off = [...select.options].find(
    (o) => o.textContent === en('strata-vision-off'),
  )!
  fireEvent.change(select, { target: { value: off.value } })
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, ENTRY_PATH)).toEqual([{ vision: null }])
})

// ── DB108c.6: the Strata model's Shape ──────────────────────────────────

function modelDoc(values: Record<string, string> = {}) {
  return {
    id: 'strata-a',
    name: 'strata-a',
    engine: 'strata',
    engineAvailable: true,
    values: {
      pack: '/var/lib/private-ai/strata/packs/qwen',
      native: '/var/lib/private-ai/strata/models/qwen.gguf',
      ...values,
    },
    projectUrl: null,
    revision: 'r-strata-m1',
    usedBy: [],
    tags: [],
    shadows: [],
  }
}

async function modelPage(values: Record<string, string> = {}) {
  startAt(MODEL_HASH)
  const bff = fakeBff({
    profileNames: {
      server: {},
      instance: {},
      model: { 'strata-a': 'strata-a' },
    },
    modelProfile: () => reply(200, modelDoc(values)),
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

const SHAPE = 'strata-model-shape'

test('DB108c.6: Shape lists no default option; no key: box ticked, select disabled on the empty option', async () => {
  const { main } = await modelPage()
  const select = selectOf(main, SHAPE)
  expect(texts(select)).not.toContain(en('option-default'))
  for (const o of ['q4_lite', 'hy4', 'inkling2'])
    expect(texts(select)).toContain(o)
  expect(boxOf(main, SHAPE).checked).toBe(true)
  expect(select.disabled).toBe(true)
  expect(shown(select)).toBe(en('strata-model-shape-general'))
})

test('DB108c.6: a Shape the file names shows the box unticked and the select enabled at it', async () => {
  const { main } = await modelPage({ shape: 'hy4' })
  expect(boxOf(main, SHAPE).checked).toBe(false)
  expect(selectOf(main, SHAPE).disabled).toBe(false)
  expect(shown(selectOf(main, SHAPE))).toBe('hy4')
})

test('DB108c.6: ticking the box on a named Shape sends null for shape', async () => {
  const { bff, main } = await modelPage({ shape: 'q4_lite' })
  fireEvent.click(boxOf(main, SHAPE))
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, MODEL_PATH)).toEqual([{ shape: null }])
})

test('DB108c.6: unticking from no key drops the empty option, shows a real shape and marks the field changed', async () => {
  const { main } = await modelPage()
  fireEvent.click(boxOf(main, SHAPE))
  const select = selectOf(main, SHAPE)
  expect(select.disabled).toBe(false)
  expect(texts(select)).not.toContain('')
  expect(['q4_lite', 'hy4', 'inkling2']).toContain(shown(select))
  expect(changedMark(main, SHAPE)).not.toBeNull()
})

test('DB108c.6: unticking from no key and saving sends q4_lite', async () => {
  const { bff, main } = await modelPage()
  fireEvent.click(boxOf(main, SHAPE))
  expect(shown(selectOf(main, SHAPE))).toBe('q4_lite')
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, MODEL_PATH)).toEqual([{ shape: 'q4_lite' }])
})

test('DB108c.6: a shape keeps its text across ticking and unticking', async () => {
  const { main } = await modelPage({ shape: 'hy4' })
  fireEvent.click(boxOf(main, SHAPE))
  fireEvent.click(boxOf(main, SHAPE))
  expect(shown(selectOf(main, SHAPE))).toBe('hy4')
})

test('DB108c.6: a shape the select does not list is its extra last option, selected as written', async () => {
  const { main } = await modelPage({ shape: 'foo' })
  expect(boxOf(main, SHAPE).checked).toBe(false)
  const select = selectOf(main, SHAPE)
  expect(texts(select).at(-1)).toBe('foo')
  expect(shown(select)).toBe('foo')
})

test('DB108c.6: ticked, Shape shows the display-only option general, never listed unticked, and ticked still sends null', async () => {
  const { bff, main } = await modelPage({ shape: 'hy4' })
  fireEvent.click(boxOf(main, SHAPE))
  const select = selectOf(main, SHAPE)
  expect(shown(select)).toBe(en('strata-model-shape-general'))
  fireEvent.click(boxOf(main, SHAPE))
  expect(texts(selectOf(main, SHAPE))).not.toContain(
    en('strata-model-shape-general'),
  )
  fireEvent.click(boxOf(main, SHAPE))
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(en('save-saved'))
  expect(putsOf(bff, MODEL_PATH)).toEqual([{ shape: null }])
})

test('DB108c.6: an engine not installed freezes the box too', async () => {
  startAt(MODEL_HASH)
  fakeBff({
    profileNames: {
      server: {},
      instance: {},
      model: { 'strata-a': 'strata-a' },
    },
    modelProfile: () => reply(200, { ...modelDoc(), engineAvailable: false }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { name: en('strata-model-files') })
  expect(boxOf(main, SHAPE).disabled).toBe(true)
})

// ── Source pins ─────────────────────────────────────────────────────────

test('DB108c.1: StrataEntryCards offers no default option and no kv shown default', () => {
  const src = readFileSync(join(__dirname, 'StrataEntryCards.tsx'), 'utf8')
  expect(src).not.toMatch(/value: '', text: t\('option-default'\)/)
  expect(src).not.toMatch(/kv: 'int8'/)
  expect(src).toMatch(/vision: 'off'/)
})
