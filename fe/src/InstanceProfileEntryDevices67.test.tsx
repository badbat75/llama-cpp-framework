// Brief 67 (fe/briefs/67-start-failure-and-devices.md, Part B, slice DV2): the
// GPUs fieldset of an instance profile's model entry reads the server profile's
// set. B1 is what the page reads: the server profile's `Devices` (a string, or
// `null` for every GPU, or `none` for the CPU; a failed read is no answer). The
// criteria are `67 DV.1` to `67 DV.8` here; DV.9 is the UX check's state
// (fe/ux/check.js), not a vitest.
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
import { instanceProfileModelHref, serverProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  DEVICES,
  MODEL_PROFILE_ID,
  before,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const ID = MODEL_PROFILE_ID
const PROFILE = 'default'
const SERVER = 'default'
const ENTRY_HASH = instanceProfileModelHref(PROFILE, ID)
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

beforeEach(() => {
  localStorage.clear()
})

afterEach(() => {
  cleanup()
  startAt('')
})

/** The entry page with `device` in the entry and the server profile's `Devices`
 * answered as `server`: a string list, `null` (every GPU), `'none'` (the CPU),
 * or `'unreadable'` (the server profile read answers 503, B1's "unknown"). */
async function entryPage(
  device: string | null,
  server: string | null | 'unreadable',
  options: BffOptions = {},
) {
  startAt(ENTRY_HASH)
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
  return { bff, main, gpus }
}

/** A GPU row's checkbox, by its id (GpuSplit.tsx `model-profile-gpu-box-<id>`). */
function box(id: string): HTMLInputElement {
  const el = document.getElementById(`model-profile-gpu-box-${id}`)
  if (!(el instanceof HTMLInputElement)) throw new Error(`no box ${id}`)
  return el
}

/** The text a row's label reads, with the spaces at its ends trimmed. */
function labelText(id: string): string {
  return box(id).closest('label')?.textContent?.trim() ?? ''
}

/** The default line of the fieldset, the muted paragraph that holds `text`. */
function defaultLine(gpus: HTMLElement, text: string): HTMLElement | null {
  return within(gpus).queryByText(text)
}

// ── 67 DV.1: the set, no GPU checked ─────────────────────────────────────

test('67 DV.1: a server profile set and no GPU checked: one muted line names its GPUs before the rows, and checking one removes it', async () => {
  const { gpus } = await entryPage(null, 'ROCm0,ROCm1')
  const text = en('instance-profile-entry-gpu-default-set', 'ROCm0, ROCm1')
  const line = within(gpus).getByText(text)
  expect(line.tagName, 'the line is a paragraph').toBe('P')
  expect(line.classList.contains('muted'), 'the line is muted').toBe(true)
  const rows = gpus.querySelector('ul.gpu-rows')!
  expect(before(line, rows), 'the line comes before the rows').toBe(true)

  fireEvent.click(box('ROCm0'))
  expect(defaultLine(gpus, text), 'a checked GPU removes the line').toBeNull()

  fireEvent.click(box('ROCm0'))
  expect(
    defaultLine(gpus, text),
    'unchecking every row brings the line back',
  ).not.toBeNull()
})

// ── 67 DV.2: the other three answers of B1 ───────────────────────────────

test('67 DV.2: an unset server profile Devices (every GPU): the line reads the all sentence', async () => {
  const { gpus } = await entryPage(null, null)
  expect(
    within(gpus).getByText(en('instance-profile-entry-gpu-default-all')),
  ).toBeDefined()
})

test('67 DV.2: a server profile Devices of none (the CPU): the line reads the cpu sentence', async () => {
  const { gpus } = await entryPage(null, 'none')
  expect(
    within(gpus).getByText(en('instance-profile-entry-gpu-default-cpu')),
  ).toBeDefined()
})

test('67 DV.2: a server profile Devices of NONE in capitals is the CPU too: the line reads the cpu sentence', async () => {
  const { gpus } = await entryPage(null, 'NONE')
  expect(
    within(gpus).getByText(en('instance-profile-entry-gpu-default-cpu')),
  ).toBeDefined()
  expect(
    within(gpus).queryByText(
      en('instance-profile-entry-gpu-default-set', 'NONE'),
    ),
    'NONE is not a GPU id',
  ).toBeNull()
})

test('67 DV.2: a server profile read that fails (unknown): no default line of the three', async () => {
  const { gpus } = await entryPage(null, 'unreadable')
  for (const key of [
    'instance-profile-entry-gpu-default-set',
    'instance-profile-entry-gpu-default-all',
    'instance-profile-entry-gpu-default-cpu',
  ]) {
    expect(
      within(gpus).queryByText(
        key.endsWith('-set') ? en(key, 'ROCm0') : en(key),
      ),
      key,
    ).toBeNull()
  }
})

// ── 67 DV.3: the line is described, not announced ────────────────────────

test('67 DV.3: the default line id is in the fieldset aria-describedby, and the line has no role and no live region', async () => {
  const { gpus } = await entryPage(null, null)
  const line = within(gpus).getByText(
    en('instance-profile-entry-gpu-default-all'),
  )
  expect(line.id, 'the line has an id').not.toBe('')
  const described = (gpus.getAttribute('aria-describedby') ?? '').split(/\s+/)
  expect(described, 'the fieldset describes itself by the line').toContain(
    line.id,
  )
  expect(line.getAttribute('role'), 'no role').toBeNull()
  expect(line.getAttribute('aria-live'), 'no live region').toBeNull()
})

// ── 67 DV.4: a checked GPU outside the set ───────────────────────────────

test('67 DV.4: a checked GPU outside the set is labelled as outside, not as not detected; the GPU in the set has neither', async () => {
  await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  expect(
    labelText('CUDA0').endsWith(en('instance-profile-entry-gpu-outside')),
    'CUDA0 ends with the outside words',
  ).toBe(true)
  expect(labelText('CUDA0')).not.toContain(en('model-profile-gpu-not-detected'))
  expect(labelText('ROCm0')).not.toContain(
    en('instance-profile-entry-gpu-outside'),
  )
  expect(labelText('ROCm0')).not.toContain(en('model-profile-gpu-not-detected'))
  expect(box('CUDA0').checked, 'the outside GPU stays checked').toBe(true)
  fireEvent.click(box('CUDA0'))
  expect(box('CUDA0').checked, 'and can be unchecked').toBe(false)
})

// ── 67 DV.5: the outside note ────────────────────────────────────────────

test('67 DV.5: one notice in the fieldset, before the rows, names the outside GPU and the set; unchecking it removes the notice without an alert, checking it again brings it back', async () => {
  const { main, gpus } = await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  const text = en(
    'instance-profile-entry-gpu-outside-note',
    'CUDA0',
    'ROCm0, ROCm1',
  )
  const notices = gpus.querySelectorAll('p.notice')
  expect(notices.length, 'one notice').toBe(1)
  expect(notices[0]!.textContent?.trim()).toBe(text)
  expect(
    before(notices[0]!, gpus.querySelector('ul.gpu-rows')!),
    'the notice comes before the rows',
  ).toBe(true)
  const described = (gpus.getAttribute('aria-describedby') ?? '').split(/\s+/)
  expect(described, 'the notice is described by the fieldset').toContain(
    notices[0]!.id,
  )

  box('CUDA0').focus()
  fireEvent.click(box('CUDA0'))
  expect(gpus.querySelector('p.notice'), 'unchecking removes it').toBeNull()
  expect(within(main).queryByRole('alert'), 'no alert').toBeNull()
  expect(document.activeElement, 'focus stays on the box').toBe(box('CUDA0'))

  fireEvent.click(box('CUDA0'))
  expect(
    gpus.querySelector('p.notice')?.textContent?.trim(),
    'checking it again brings it back',
  ).toBe(text)
})

test('67 DV.5: the set of none (the CPU): the cpu notice names the checked GPU', async () => {
  const { gpus } = await entryPage('ROCm0', 'none')
  const notice = gpus.querySelector('p.notice')
  expect(notice?.textContent?.trim()).toBe(
    en('instance-profile-entry-gpu-outside-note-cpu', 'ROCm0'),
  )
})

// ── 67 DV.6: a save the manager refuses ──────────────────────────────────

test('67 DV.6: a save with the outside GPU checked is sent, the manager answers 422, the fieldset shows its words and the notice stays', async () => {
  let sent: unknown = null
  const refusal = {
    key: 'model-profile-device-outside',
    args: [ID, PROFILE, 'device', 'CUDA0'],
  }
  const { bff, main, gpus } = await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1', {
    instanceProfileModelSave: (body) => {
      sent = body
      return reply(422, refusal)
    },
  })
  // Save is inert on a clean form (InstanceProfiles3 881-884): one edit first.
  fireEvent.change(document.getElementById('model-profile-ctx-size-control')!, {
    target: { value: '2048' },
  })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(gpus.textContent).toContain(
      en('api-model-profile-device-outside', ID, PROFILE, 'device', 'CUDA0'),
    ),
  )
  expect(gpus.querySelector('p.notice'), 'the notice stays').not.toBeNull()
  const values = (sent as { values?: Record<string, unknown> } | null)?.values
  expect(values?.device, 'the page sends the save, judging nothing').toBe(
    'CUDA0,ROCm0',
  )
  expect(bff.calls.length).toBeGreaterThan(0)
})

// ── 67 DV.7: unknown ─────────────────────────────────────────────────────

test('67 DV.7: an unknown set (the server profile read fails): no row carries the outside words and no notice shows, whatever the entry holds', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'unreadable')
  expect(labelText('CUDA0')).not.toContain(
    en('instance-profile-entry-gpu-outside'),
  )
  expect(gpus.querySelector('p.notice'), 'no notice').toBeNull()
})

// ── 67 DV.8: strings and the server profile's hint ───────────────────────

test('67 DV.8: the six new keys of B3 read these words in en_US.json', () => {
  const s = strings as Record<string, string>
  expect(s['instance-profile-entry-gpu-default-set']).toBe(
    "No GPU checked: this model uses the server profile's GPUs, {0}.",
  )
  expect(s['instance-profile-entry-gpu-default-all']).toBe(
    'No GPU checked: llama.cpp uses every GPU it finds on this node.',
  )
  expect(s['instance-profile-entry-gpu-default-cpu']).toBe(
    'The server profile runs on the CPU only, so this model does too.',
  )
  expect(s['instance-profile-entry-gpu-outside']).toBe(
    "(not among the server profile's GPUs)",
  )
  expect(s['instance-profile-entry-gpu-outside-note']).toBe(
    "{0}: not among the server profile's GPUs, so this model runs on {1} instead. Uncheck {0} before saving.",
  )
  expect(s['instance-profile-entry-gpu-outside-note-cpu']).toBe(
    '{0}: the server profile runs on the CPU only, so this model does too. Uncheck {0} before saving.',
  )
})

test("67 DV.8: the 422 refusal names the instance profile's label in {1}, not the word instance, and reads '{1}'s server profile'", () => {
  const text = (strings as Record<string, string>)[
    'api-model-profile-device-outside'
  ]!
  expect(text, 'no word instance').not.toMatch(/\binstance\b/i)
  expect(text, "the label's server profile").toContain("{1}'s server profile")
  expect(
    text
      .replace('{0}', ID)
      .replace('{1}', 'office')
      .replace('{2}', 'device')
      .replace('{3}', 'CUDA0'),
    'filled with the label',
  ).toBe(
    "device = CUDA0 names a GPU outside the GPUs of office's server profile, so model profile Qwen3-27B may not use it. Pick one of those GPUs, or let the server profile use more first.",
  )
})

test('67 DV.8: the two changed texts of B3 read the new words in en_US.json', () => {
  const s = strings as Record<string, string>
  expect(s['model-profile-gpu-distribution-about']).toMatch(
    /^Check nothing to use every GPU the server profile allows\. /,
  )
  expect(s['server-devices-hint']).toBe(
    "The GPUs that instances running this server profile may use. A model's entry can check some of them; a model that checks none uses all of these, in this order.",
  )
})

test('67 DV.8: the server profile page shows the new GPUs hint', async () => {
  startAt(serverProfileHref(SERVER))
  fakeBff({
    serverProfile: () => reply(200, serverDoc({ Devices: 'ROCm0' })),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByText(
    "The GPUs that instances running this server profile may use. A model's entry can check some of them; a model that checks none uses all of these, in this order.",
  )
})

// ── 67 DV.4 and DV.5 on the other two answers of B1 ──────────────────────

test('67 DV.5: every GPU (Devices unset) with a checked GPU: no outside notice and no outside words on the row', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', null)
  expect(gpus.querySelector('p.notice'), 'no notice').toBeNull()
  expect(labelText('CUDA0')).not.toContain(
    en('instance-profile-entry-gpu-outside'),
  )
})

test('67 DV.4: the cpu answer keeps the probe list whole: an unchecked probe GPU has a row and can be checked', async () => {
  await entryPage('ROCm0', 'none')
  expect(box('Vulkan0').checked, 'starts unchecked').toBe(false)
  fireEvent.click(box('Vulkan0'))
  expect(box('Vulkan0').checked, 'checking it works').toBe(true)
})

test('67 DV.4: the cpu answer marks a checked GPU with the outside words on its row', async () => {
  await entryPage('ROCm0', 'none')
  expect(
    labelText('ROCm0').endsWith(en('instance-profile-entry-gpu-outside')),
    'ROCm0 ends with the outside words',
  ).toBe(true)
})
