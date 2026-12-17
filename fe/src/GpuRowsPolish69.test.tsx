// Brief 69 (DV2d, FG1), Part A: the entry's GPU rows under the CPU server
// profile. Criteria `69 DV.1` to `69 DV.7`; DV.8 amends
// InstanceProfileEntryDevices67.test.tsx, DV.10 and FG.4 are the UX check's
// (fe/ux/check.js), FG.1 to FG.3 are in Reflow.test.ts.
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
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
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
import { declOf, rulesOf } from './test/css.ts'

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

async function entryPage(
  device: string | null,
  server: string | null | 'unreadable',
  options: Parameters<typeof fakeBff>[0] = {},
) {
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
    serverProfile: () =>
      server === 'unreadable'
        ? reply(503, { key: 'session-unavailable', args: [] })
        : reply(200, serverDoc({ Devices: server })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    modelProfile: () => reply(200, modelProfileDoc({}, { usedBy: [PROFILE] })),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  const gpus = await within(main).findByRole('group', {
    name: en('model-profile-gpus'),
  })
  await quiet(bff)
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
function labelSpan(id: string): string {
  return box(id).closest('label')!.querySelector('span.gpu-label')!.textContent!
}
function before(a: Element, b: Element): boolean {
  return !!(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
}

const CASES: [string, string | null, string | null][] = [
  ['cpu', 'CUDA0,ROCm0', 'none'],
  ['set', 'CUDA0,ROCm0', 'ROCm0,ROCm1'],
  ['all', 'CUDA0,ROCm0', null],
  ['unknown', 'CUDA0,ROCm0', 'unreadable'],
]

test('69 DV.1: cpu (any case), entry CUDA0,ROCm0: the fieldset shows the as-of line once, with the node probe moment, after the Notice and before the list', async () => {
  for (const server of ['none', 'NONE']) {
    const { gpus } = await entryPage('CUDA0,ROCm0', server)
    const times = gpus.querySelectorAll('time')
    expect(times, `${server}: one as-of line`).toHaveLength(1)
    expect(times[0]!.getAttribute('datetime')).toBe(DEVICES.probedAt)
    const notice = gpus.querySelector('p.notice')!
    const list = gpus.querySelector('ul.gpu-rows')!
    expect(before(notice, times[0]!), 'after the Notice').toBe(true)
    expect(before(times[0]!, list), 'before the list').toBe(true)
    cleanup()
  }
})

test('69 DV.1: cpu, both rows unchecked (the rows stay): the as-of line follows the default line and precedes the list', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none')
  fireEvent.click(box('CUDA0'))
  fireEvent.click(box('ROCm0'))
  const line = gpus.querySelector('#model-profile-gpu-default')
  expect(line, 'the default line shows').not.toBeNull()
  const time = gpus.querySelector('time')
  expect(time, 'the as-of line shows').not.toBeNull()
  expect(before(line!, time!), 'after the default line').toBe(true)
  expect(before(time!, gpus.querySelector('ul.gpu-rows')!)).toBe(true)
})

for (const [name, device, server] of CASES) {
  test(`69 DV.2: ${name}: a row shows a memory line, so the fieldset shows the as-of line with the node probe's moment`, async () => {
    const { gpus } = await entryPage(device, server)
    const memory = gpus.querySelector("p[id^='model-profile-gpu-memory-']")
    expect(memory, 'a row shows memory').not.toBeNull()
    const times = gpus.querySelectorAll('time')
    expect(times).toHaveLength(1)
    expect(times[0]!.getAttribute('datetime')).toBe(DEVICES.probedAt)
  })
}

test('69 DV.3: cpu: the detecting, failed, none-found and no-probe lines stay hidden', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none')
  for (const key of [
    'model-profile-gpu-detecting',
    'model-profile-gpu-failed',
    'model-profile-gpu-none-found',
    'model-profile-gpu-no-probe',
  ]) {
    expect(within(gpus).queryByText(en(key)), key).toBeNull()
  }
})

test('69 DV.3: cpu, the probe answered with zero devices: no none-found line and no as-of line', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none', {
    devices: { probedAt: DEVICES.probedAt, devices: [] },
  })
  expect(
    within(gpus).queryByText(en('model-profile-gpu-none-found')),
  ).toBeNull()
  expect(gpus.querySelector('time'), 'no as-of line').toBeNull()
})

test('69 DV.3: cpu, the node probe failed: no row shows memory and there is no as-of line', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none', {
    devices: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  expect(gpus.querySelector("p[id^='model-profile-gpu-memory-']")).toBeNull()
  expect(gpus.querySelector('time'), 'no as-of line').toBeNull()
  expect(within(gpus).queryByText(en('model-profile-gpu-failed'))).toBeNull()
})

test('69 DV.4: cpu: no row label carries the outside words; its text is the id, a space and the product name, checked and unchecked', async () => {
  await entryPage('CUDA0,ROCm0', 'none')
  expect(labelSpan('CUDA0')).toBe(`CUDA0 ${CUDA_NAME}`)
  expect(labelSpan('ROCm0')).not.toContain(OUTSIDE)
  fireEvent.click(box('CUDA0'))
  expect(box('CUDA0').checked).toBe(false)
  expect(labelSpan('CUDA0')).toBe(`CUDA0 ${CUDA_NAME}`)
})

test('69 DV.5: cpu, entry ROCm0,Gone0: the id the probe answered without reads (not detected)', async () => {
  await entryPage('ROCm0,Gone0', 'none')
  expect(labelSpan('Gone0')).toBe(
    `Gone0 ${en('model-profile-gpu-not-detected')}`,
  )
  expect(labelSpan('ROCm0')).not.toContain(OUTSIDE)
})

test('69 DV.5: cpu, the node probe failed: no row is marked not detected', async () => {
  await entryPage('ROCm0,Gone0', 'none', {
    devices: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  expect(labelSpan('Gone0')).not.toContain(en('model-profile-gpu-not-detected'))
})

test('69 DV.6: a set: an outside row still ends with the outside words, checked or not', async () => {
  await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  expect(labelSpan('CUDA0').endsWith(OUTSIDE)).toBe(true)
  fireEvent.click(box('CUDA0'))
  expect(labelSpan('CUDA0').endsWith(OUTSIDE)).toBe(true)
})

test('69 DV.7: one top-level rule right after .gpu-label indents the memory line by the checkbox and the gap', () => {
  const rules = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  const norm = (s: string) => s.replace(/\s+/g, ' ').replace(/"/g, "'")
  const sel = ".check-list.gpu-rows > li > p[id^='model-profile-gpu-memory-']"
  const at = rules.findIndex((r) => norm(r.selector) === sel)
  expect(at, 'the rule exists').toBeGreaterThanOrEqual(0)
  expect(rules[at]!.inAt, 'top level, not in an @media').toBe(false)
  expect(
    // Amended by 108b DB108b.7: the checkbox is 1.5rem.
    declOf(rules[at]!.body, 'padding-inline-start')?.replace(/\s+/g, ' '),
  ).toBe('calc(1.5rem + var(--space-2))')
  const label = rules.findIndex((r) => r.selector === '.gpu-label')
  expect(at, 'right after .gpu-label').toBe(label + 1)
  expect(declOf(rules[at]!.body, 'min-height')).toBeUndefined()
  expect(declOf(rules[at]!.body, 'min-width')).toBeUndefined()
})
