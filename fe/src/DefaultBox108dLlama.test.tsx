// Brief 108d, the llama.cpp side (fe/briefs/108-default-box.md, DB108d.3 and the
// llama.cpp part of DB108d.4) on the configuration page
// (`EntryCards.tsx` over `ModelProfileCards.tsx`): a ticked select shows the
// engine's known default and unticking lands on it; a ticked number field shows
// its default number, never blank; a default that is a behaviour shows words.
// The Strata part is DefaultBox108d.test.tsx. Names `DB108d.n:`.
// Not pinned here: load-mode's ROCm rule (the brief leaves how the page knows the
// OS and the card open), the Threads and Allowed hosts words (other pages), and
// how muted words are drawn (the value or the placeholder: either is read).
// A test never drives a control whose box is ticked: it unticks first.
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
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`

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

// ── Helpers ─────────────────────────────────────────────────────────────

/** Every key the page's rows read, null: the file holds none of them (Parallel
 * is set so that Unified KV is enabled). */
const KEYS = [
  'cache-type-k',
  'cache-type-v',
  'spec-draft-type-k',
  'spec-draft-type-v',
  'flash-attn',
  'op-offload',
  'repack',
  'lazy-mode',
  'kv-unified',
  'load-mode',
  'n-gpu-layers',
  'ctx-size',
  'batch-size',
  'ubatch-size',
  'ctx-checkpoints',
  'checkpoint-min-step',
  'fit-ctx',
  'fit-target',
  'cache-ram',
  'moe-cache-cpu-share',
]

async function entry(values: Record<string, string | null> = {}) {
  startAt(`#/profiles/instance/${PROFILE}/models/${MODEL}`)
  const rows: Record<string, string | null> = { parallel: '2' }
  for (const k of KEYS) rows[k] = null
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
    serverProfile: () => reply(200, serverDoc({})),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

const group = (main: HTMLElement, label: string) =>
  within(main).getByRole('group', { name: label })
const boxIn = (main: HTMLElement, label: string) =>
  within(group(main, label)).getByRole('checkbox', {
    name: en('field-default'),
  }) as HTMLInputElement
const selectIn = (main: HTMLElement, label: string) =>
  within(group(main, label)).getByRole('combobox', {
    name: label,
  }) as HTMLSelectElement
const textIn = (main: HTMLElement, label: string) =>
  within(group(main, label)).getByRole('textbox', {
    name: label,
  }) as HTMLInputElement

function shown(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

function shownIn(input: HTMLInputElement): string {
  return input.value !== '' ? input.value : input.placeholder
}

function changedMark(main: HTMLElement, label: string) {
  return within(group(main, label)).queryByText(en('field-changed'))
}

// ── DB108d.3: a ticked select shows the engine's default ────────────────

const ON = en('option-on')
const OFF = en('option-off')
const AUTO = en('option-auto')

/** The select rows with a known default: the label, the option the default is
 * (its text) and what Save writes for it. */
const SELECTS = [
  ['cache-type-k', 'model-profile-k-cache-type', 'f16', 'f16'],
  ['cache-type-v', 'model-profile-v-cache-type', 'f16', 'f16'],
  ['spec-draft-type-k', 'model-profile-draft-k-cache-type', 'f16', 'f16'],
  ['spec-draft-type-v', 'model-profile-draft-v-cache-type', 'f16', 'f16'],
  ['flash-attn', 'model-profile-flash-attention', AUTO, 'auto'],
  ['op-offload', 'model-profile-op-offload', ON, 'true'],
  ['repack', 'model-profile-repack', ON, 'true'],
  ['lazy-mode', 'model-profile-lazy-tensors', AUTO, 'auto'],
  ['kv-unified', 'model-profile-unified-kv', OFF, 'false'],
] as const

test.each(SELECTS)(
  'DB108d.3: a ticked %s shows the engine default, disabled',
  async (_key, labelKey, option) => {
    const { main } = await entry()
    const label = en(labelKey)
    expect(boxIn(main, label).checked).toBe(true)
    const select = selectIn(main, label)
    expect(select.disabled).toBe(true)
    expect(shown(select)).toBe(option)
  },
)

test.each(SELECTS)(
  'DB108d.3: unticking %s from unset lands on the engine default, marks it changed and Save writes it',
  async (key, labelKey, option, sent) => {
    const { bff, main } = await entry()
    const label = en(labelKey)
    fireEvent.click(boxIn(main, label))
    const select = selectIn(main, label)
    expect(select.disabled).toBe(false)
    expect(shown(select)).toBe(option)
    expect(changedMark(main, label)).not.toBeNull()
    fireEvent.click(
      within(main).getByRole('button', { name: en('save-button') }),
    )
    await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
    const body = bff.to('PUT', ENTRY)[0]!.body as {
      values: Record<string, unknown>
    }
    expect(body.values[key]).toBe(sent)
  },
)

test('DB108d.3: a cache type already in the file keeps it when ticked and unticked again', async () => {
  const { main } = await entry({ 'cache-type-k': 'q8_0' })
  const label = en('model-profile-k-cache-type')
  fireEvent.click(boxIn(main, label))
  fireEvent.click(boxIn(main, label))
  expect(shown(selectIn(main, label))).toBe('q8_0')
})

// ── DB108d.4: a ticked field never reads blank when its default is known ─

const NUMBERS = [
  ['batch-size', 'model-profile-batch-size', '2048'],
  ['ubatch-size', 'model-profile-u-batch-size', '512'],
  ['ctx-checkpoints', 'model-profile-context-checkpoints', '32'],
  ['checkpoint-min-step', 'model-profile-checkpoint-step', '8192'],
  ['fit-ctx', 'model-profile-fit-min-context', '4096'],
  ['fit-target', 'model-profile-fit-free-vram', '1024'],
  ['cache-ram', 'model-profile-cache-ram', '8192'],
  ['moe-cache-cpu-share', 'model-profile-moe-cache-share', '0'],
] as const

test.each(NUMBERS)(
  'DB108d.4: a ticked %s shows its default number in the disabled input',
  async (_key, labelKey, value) => {
    const { main } = await entry()
    const label = en(labelKey)
    expect(boxIn(main, label).checked).toBe(true)
    const input = textIn(main, label)
    expect(input.disabled).toBe(true)
    expect(input.value).toBe(value)
  },
)

test.each(NUMBERS)(
  'DB108d.4: ticking %s over a file value sends null, never the default number',
  async (key, labelKey) => {
    const other = key === 'cache-ram' ? '4096' : '7'
    const { bff, main } = await entry({ [key]: other })
    const label = en(labelKey)
    expect(boxIn(main, label).checked).toBe(false)
    fireEvent.click(boxIn(main, label))
    fireEvent.click(
      within(main).getByRole('button', { name: en('save-button') }),
    )
    await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
    const body = bff.to('PUT', ENTRY)[0]!.body as {
      values: Record<string, unknown>
    }
    expect(body.values).toHaveProperty(key, null)
  },
)

test.each([
  ['n-gpu-layers', 'model-profile-gpu-layers'],
  ['ctx-size', 'model-profile-context-size'],
] as const)(
  'DB108d.4: a ticked %s, whose default is a behaviour, shows default words in its disabled input',
  async (_key, labelKey) => {
    const { main } = await entry()
    const label = en(labelKey)
    expect(boxIn(main, label).checked).toBe(true)
    const input = textIn(main, label)
    expect(input.disabled).toBe(true)
    expect(shownIn(input)).toBe(en('field-default-words-llama'))
  },
)
