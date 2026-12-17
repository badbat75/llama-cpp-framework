// Brief 67 Part E (DV2c): the outside rows' names, one label span, the cpu note.
// Criteria `67 DC.1` to `67 DC.7`; DC.8 is the UX check's state (fe/ux/check.js).
// DC.6 and DC.7 amend DB.4 and DB.12 in InstanceProfileEntryDevices67.test.tsx.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  DEVICES,
  MODEL_PROFILE_ID,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'
import { declOf, parts, rulesOf } from './test/css.ts'

const ID = MODEL_PROFILE_ID
const PROFILE = 'default'
const SERVER = 'default'
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [ID], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [{ id: SERVER, tags: [], port: 8080 }]
const MODEL_POOL: ModelProfile[] = [
  {
    id: ID,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]
const OUTSIDE = en('instance-profile-entry-gpu-outside')
const CUDA_NAME = 'NVIDIA GeForce RTX 5080'

beforeEach(() => {
  localStorage.clear()
})
afterEach(() => {
  cleanup()
  startAt('')
})

async function entryPage(device: string | null, server: string | null) {
  startAt(instanceProfileModelHref(PROFILE, ID))
  localStorage.setItem('pai-cards:instance-profile-entry', '[]')
  const bff = fakeBff({
    devices: DEVICES,
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: ID, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { device },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: server })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    modelProfile: () => reply(200, modelProfileDoc({}, { usedBy: [PROFILE] })),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  const gpus = await within(main).findByRole('group', {
    name: en('model-profile-gpus'),
  })
  await quiet(bff)
  // The rows come with the server profile read.
  await waitFor(() =>
    expect(gpus.querySelector('ul.gpu-rows li')).not.toBeNull(),
  )
  return { gpus }
}

function box(id: string): HTMLInputElement {
  const el = document.getElementById(`model-profile-gpu-box-${id}`)
  if (!(el instanceof HTMLInputElement)) throw new Error(`no box ${id}`)
  return el
}
function label(id: string): HTMLLabelElement {
  const l = box(id).closest('label')
  if (!l) throw new Error(`no label ${id}`)
  return l
}
/** The memory line a box is described by, or null. */
function memoryLine(id: string): string | null {
  const ids = (box(id).getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter(Boolean)
  for (const d of ids) {
    const el = document.getElementById(d)
    if (el?.matches('p') && /GiB/.test(el.textContent ?? ''))
      return el.textContent
  }
  return null
}

test('67 DC.1: a set, entry device CUDA0,ROCm0, set ROCm0,ROCm1: the outside CUDA0 row reads the probe name and the suffix and has its memory line; no Vulkan0 row', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  expect(label('CUDA0').textContent).toBe(`CUDA0 ${CUDA_NAME} ${OUTSIDE}`)
  expect(memoryLine('CUDA0'), 'the memory line describes the box').toContain(
    'GiB',
  )
  expect(gpus.querySelector('#model-profile-gpu-box-Vulkan0')).toBeNull()
})

test('67 DC.2: a set ROCm0, entry device Gone9 (in no probe): the row reads the id and the outside words, no memory line, no not-detected', async () => {
  await entryPage('Gone9', 'ROCm0')
  expect(label('Gone9').textContent).toBe(`Gone9 ${OUTSIDE}`)
  expect(memoryLine('Gone9')).toBeNull()
  expect(label('Gone9').textContent).not.toContain(
    en('model-profile-gpu-not-detected'),
  )
})

test('67 DC.3: a set ROCm0,ROCm1 with ROCm1 not in the probe, entry ROCm1: the row reads not detected (a guard, green before the change)', async () => {
  await entryPage('ROCm1', 'ROCm0,ROCm1')
  expect(label('ROCm1').textContent).toBe(
    `ROCm1 ${en('model-profile-gpu-not-detected')}`,
  )
})

const CASES: [string, string | null, string | null][] = [
  ['cpu', 'CUDA0,ROCm0', 'none'],
  ['set', 'CUDA0,ROCm0', 'ROCm0,ROCm1'],
  ['all', 'CUDA0,ROCm0', null],
]
for (const [name, device, server] of CASES) {
  test(`67 DC.4: ${name}: every row's label holds exactly the input and one span.gpu-label holding span.gpu-id; its text is joined by single spaces, none at the ends`, async () => {
    const { gpus } = await entryPage(device, server)
    const rows = [...gpus.querySelectorAll('ul.gpu-rows li')]
    expect(rows.length).toBeGreaterThan(0)
    for (const li of rows) {
      const l = li.querySelector('label')!
      expect(
        [...l.children].map((c) => c.tagName + '.' + c.className),
        li.id || li.textContent!,
      ).toEqual(['INPUT.', 'SPAN.gpu-label'])
      const span = l.querySelector('span.gpu-label')!
      expect(span.firstElementChild?.matches('span.gpu-id')).toBe(true)
      expect(span.querySelectorAll('.gpu-id')).toHaveLength(1)
      const text = span.textContent!
      expect(text, 'single spaces, none at the ends').toBe(
        text.trim().replace(/ {2,}/g, ' '),
      )
      expect(l.textContent!.trim(), 'the label is the span').toBe(text)
    }
  })
}

test('67 DC.5: the sheet holds the label rules: flex-start, nowrap, the box font and margin, the span flex and min-width', () => {
  const rules = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  ).filter((r) => !r.inAt)
  const decls = (sel: string): string[] =>
    rules
      .filter((r) =>
        parts(r.selector).some((p) => p.replace(/\s+/g, ' ') === sel),
      )
      .map((r) => r.body)
  const has = (sel: string, prop: string, value: string) =>
    expect(
      decls(sel).map((b) => declOf(b, prop)),
      `${sel} ${prop}`,
    ).toContain(value)
  const row = '.check-list.gpu-rows > li > .check'
  has(row, 'align-items', 'flex-start')
  has(row, 'flex-wrap', 'nowrap')
  has(`${row} input`, 'font', 'inherit')
  // Amended by 108b DB108b.7: the checkbox is 1.5rem.
  has(`${row} input`, 'margin-top', 'calc((1lh - 1.5rem) / 2)')
  has('.gpu-label', 'flex', '1 1 0')
  has('.gpu-label', 'min-width', '0')
})

test('67 DC.6: cpu, entry device CUDA0,ROCm0: the Notice reads the new cpu note with CUDA0, ROCm0 and starts "The server profile runs on the CPU only"', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none')
  const text = gpus.querySelector('p.notice')?.textContent?.trim()
  expect(text).toBe(
    en('instance-profile-entry-gpu-outside-note-cpu', 'CUDA0, ROCm0'),
  )
  expect(text!.startsWith('The server profile runs on the CPU only')).toBe(true)
})

test('67 DC.7: the cpu note reads the E3 words in en_US.json, no new key', () => {
  const s = strings as Record<string, string>
  expect(s['instance-profile-entry-gpu-outside-note-cpu']).toBe(
    'The server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck {0} so this list matches what runs.',
  )
  // 87c (87.23) adds the intro link and the summary keys.
  expect(
    Object.keys(s)
      .filter((k) => k.startsWith('instance-profile-entry-gpu-'))
      .sort(),
  ).toEqual([
    'instance-profile-entry-gpu-default-all',
    'instance-profile-entry-gpu-default-cpu',
    'instance-profile-entry-gpu-default-set',
    'instance-profile-entry-gpu-intro',
    'instance-profile-entry-gpu-intro-link',
    'instance-profile-entry-gpu-outside',
    'instance-profile-entry-gpu-outside-note',
    'instance-profile-entry-gpu-outside-note-cpu',
    'instance-profile-entry-gpu-summary',
  ])
})
