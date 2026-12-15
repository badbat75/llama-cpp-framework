// Brief 87, slice 87e (fe/briefs/87-instance-profile-polish.md, section 87e,
// criteria 87.32 and 87.33): the K-cache and V-cache type hints say what the
// choices cost in memory. The hints are shared rows, so the entry page shows
// them too (its KV cache card holds cache-type-k and cache-type-v). The words
// are read from strings/en_US.json, as the other entry suites do.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'

/** The sentence 87.32 adds to both hints, the same words in each. */
const SENTENCE =
  'q8_0 takes about half the memory of f16, q4_0 about a quarter.'

const K_HINT = 'model-profile-k-cache-type-hint'
const V_HINT = 'model-profile-v-cache-type-hint'

function words(key: string): string {
  return (strings as Record<string, string>)[key] ?? `[${key}]`
}

// ── The strings (87.32, 87.33) ──────────────────────────────────────────

test.each([K_HINT, V_HINT])(
  '87.32: %s says q8_0 takes about half the memory of f16 and q4_0 about a quarter, before its Default line',
  (key) => {
    const hint = words(key)
    expect(hint.startsWith('['), `${key} is in en_US.json`).toBe(false)
    const at = hint.indexOf(SENTENCE)
    const defaultAt = hint.indexOf('\nDefault:')
    expect(defaultAt, `${key} has its Default line`).toBeGreaterThan(-1)
    expect(at, `${key} carries the sentence`).toBeGreaterThan(-1)
    expect(at, `${key} says it before the Default line`).toBeLessThan(defaultAt)
  },
)

test('87.32: the K-cache hint keeps its description and its Default and Flag lines', () => {
  const hint = words(K_HINT)
  expect(hint).toContain(
    'Compresses the K half of the KV cache. Lower types use less VRAM but reduce quality.',
  )
  expect(
    hint.endsWith("\nDefault: f16 (llama.cpp's own).\nFlag: --cache-type-k"),
  ).toBe(true)
})

test('87.32: the V-cache hint keeps its description, its flash attention line and its Default and Flag lines', () => {
  const hint = words(V_HINT)
  expect(hint).toContain(
    'Compresses the V half of the KV cache. Lower types use less VRAM but reduce quality; usually set to match K.',
  )
  expect(hint).toContain(
    'A quantized V needs flash attention: with Flash attention off, the model does not load.',
  )
  expect(
    hint.endsWith("\nDefault: f16 (llama.cpp's own).\nFlag: --cache-type-v"),
  ).toBe(true)
})

// ── The entry page shows the hint (87.32, 87.33) ───────────────────────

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

beforeEach(() => {
  localStorage.clear()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
})

afterEach(() => {
  cleanup()
})

/** The entry page with its reads in and the bff quiet. */
async function loaded() {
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
          { device: 'CUDA0,ROCm0' },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { main }
}

test.each([
  ['K-cache type', K_HINT],
  ['V-cache type', V_HINT],
])(
  '87.32: the entry page shows the hint of its %s field, one paragraph per line, with the sentence before the Default line',
  async (label, key) => {
    const { main } = await loaded()
    const about = within(main).getByRole('button', {
      name: `${words('field-about')} ${label}`,
      hidden: true,
    }) as HTMLButtonElement
    fireEvent.click(about)
    const hint = document.getElementById(about.getAttribute('aria-controls')!)
    expect(hint, `${key}: the hint is in the page`).not.toBeNull()
    const paragraphs = [...hint!.querySelectorAll('p')].map((p) =>
      (p.textContent ?? '').trim(),
    )
    expect(paragraphs, `${key}: one paragraph per line of en_US.json`).toEqual(
      words(key)
        .split('\n')
        .map((line) => line.trim()),
    )
    expect(
      paragraphs.some((line) => line.includes(SENTENCE)),
      `${key}: the sentence shows`,
    ).toBe(true)
  },
)
