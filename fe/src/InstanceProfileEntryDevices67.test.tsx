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
  MODEL_FILE,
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
  values: Record<string, string | null> = {},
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
          { device, ...values },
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

test('67 DV.1: a server profile set and no GPU checked: one body-colour line names its GPUs before the rows, and checking one removes it', async () => {
  // Amended by 67 DB.8 (brief Part C): the line is `#model-profile-gpu-default`
  // at body colour, not `p.muted`.
  const { gpus } = await entryPage(null, 'ROCm0,ROCm1')
  const text = en(
    'instance-profile-entry-gpu-default-set',
    'ROCm0, ROCm1 (not detected)',
  )
  const line = within(gpus).getByText(text)
  expect(line.tagName, 'the line is a paragraph').toBe('P')
  expect(line.id, 'the line is the default line').toBe(
    'model-profile-gpu-default',
  )
  expect(line.classList.contains('muted'), 'the line is not muted').toBe(false)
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

// The two outside notes as brief 67 Part C (C3) words them: the texts DB.4 and
// DB.11 pin, with `{0}` and `{1}` filled by `filled` (a placeholder repeats).
const NOTE_SET =
  "{0}: not among the server profile's GPUs, so this model runs on {1}, whatever is checked here. Uncheck {0} so this list matches what runs."
// Amended by 67 DC.6 and DC.7 (brief Part E, E3): the cpu note drops its leading list.
const NOTE_CPU =
  'The server profile runs on the CPU only, so this model does too, whatever is checked here. Uncheck {0} so this list matches what runs.'

/** A note template with its placeholders filled in order; `replaceAll`, since
 * `{0}` appears twice in each note (67 DB.4). */
function filled(template: string, ...args: string[]): string {
  return args.reduce((text, arg, i) => text.replaceAll(`{${i}}`, arg), template)
}

test('67 DV.5: one notice in the fieldset, before the rows, names the outside GPU and the set; unchecking it removes the notice without an alert, checking it again brings it back', async () => {
  // Amended by 67 DB.4: the note's words are Part C's (C3), not the old ones.
  const { main, gpus } = await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  const text = filled(NOTE_SET, 'CUDA0', 'ROCm0, ROCm1 (not detected)')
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
  expect(notice?.textContent?.trim()).toBe(filled(NOTE_CPU, 'ROCm0'))
})

// ── 67 DV.6: a save the manager refuses ──────────────────────────────────

test('67 DV.6: a save with the outside GPU checked is sent, the manager answers 422, the fieldset shows its words and the notice goes', async () => {
  // Amended by 67 DB.7 (brief Part C, point 4): during a device refusal the
  // outside Notice is not rendered; the refusal names the GPU and the fix.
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
  expect(gpus.querySelector('p.notice'), 'the notice goes (67 DB.7)').toBeNull()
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
  // The two notes amended by 67 DB.11 (brief Part C, C3); the other four keys
  // of B3 are as they were.
  expect(s['instance-profile-entry-gpu-outside-note']).toBe(NOTE_SET)
  expect(s['instance-profile-entry-gpu-outside-note-cpu']).toBe(NOTE_CPU)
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

test('67 DV.4 (amended by 67 DB.1): the cpu answer lists only the GPUs the entry names: a probe GPU the entry does not name has no row and cannot be checked', async () => {
  // Amended by DB.1 (brief Part C, point 1): under a CPU-only server profile no
  // other GPU of the probe takes a row, so none can be newly checked.
  const { gpus } = await entryPage('ROCm0', 'none')
  expect(rowIds(gpus), "the entry's own GPUs only").toEqual(['ROCm0'])
  expect(
    document.getElementById('model-profile-gpu-box-Vulkan0'),
    'no Vulkan0 row',
  ).toBeNull()
})

test('67 DV.4 (amended by 69 DV.4): the cpu answer leaves the outside words off a checked GPU row', async () => {
  await entryPage('ROCm0', 'none')
  expect(
    labelText('ROCm0').includes(en('instance-profile-entry-gpu-outside')),
    'ROCm0 has no outside words',
  ).toBe(false)
})

// ── 67 DB.1 to DB.4: what runs, under cpu and under a set (brief Part C, C1, C2)

/** The GPU ids the list holds, in its order: one row per id. */
function rowIds(gpus: HTMLElement): string[] {
  return [
    ...gpus.querySelectorAll<HTMLInputElement>(
      'ul.gpu-rows input[data-gpu-box]',
    ),
  ].map((el) => el.id.replace('model-profile-gpu-box-', ''))
}

/** The words a GPU outside the server profile's set ends its label with. */
const OUTSIDE = en('instance-profile-entry-gpu-outside')

test('67 DB.1 (amended by 69 DV.4): cpu (Devices none), entry device CUDA0,ROCm0: the list holds exactly those two rows, none labelled outside; unchecking one keeps its row', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none')
  expect(rowIds(gpus), "the entry's ids, in its order").toEqual([
    'CUDA0',
    'ROCm0',
  ])
  expect(labelText('CUDA0'), "the probe's name is on the row").toContain(
    'NVIDIA GeForce RTX 5080',
  )
  expect(labelText('CUDA0').endsWith(OUTSIDE)).toBe(false)
  expect(labelText('ROCm0').endsWith(OUTSIDE)).toBe(false)

  fireEvent.click(box('ROCm0'))
  expect(box('ROCm0').checked, 'unchecked').toBe(false)
  expect(rowIds(gpus), 'the row stays until the next read (GD1.8)').toEqual([
    'CUDA0',
    'ROCm0',
  ])
  expect(labelText('ROCm0').endsWith(OUTSIDE), 'still none').toBe(false)
})

test('67 DB.1: Devices NONE in capitals is the cpu answer too: the same two rows', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'NONE')
  expect(rowIds(gpus)).toEqual(['CUDA0', 'ROCm0'])
})

test('67 DB.2: cpu, entry with no device: the default line reads the cpu sentence, the list is empty and no probe line shows', async () => {
  const { gpus } = await entryPage(null, 'none')
  const line = gpus.querySelector('#model-profile-gpu-default')
  expect(line?.textContent?.trim(), 'the cpu sentence').toBe(
    en('instance-profile-entry-gpu-default-cpu'),
  )
  expect(gpus.querySelectorAll('ul.gpu-rows li'), 'no row').toHaveLength(0)
  for (const key of [
    'model-profile-gpu-none-found',
    'model-profile-gpu-no-probe',
    'model-profile-gpu-failed',
  ]) {
    expect(within(gpus).queryByText(en(key)), key).toBeNull()
  }
  // The as-of line's words, without its date (en() fills the date with X).
  const asOf = en('model-profile-gpu-probed-at', 'X').split('X')[0]!.trim()
  expect(gpus.textContent, 'no as-of line').not.toContain(asOf)
})

test('67 DB.3: a set, entry device CUDA0,ROCm0: unchecking the outside CUDA0 keeps its row labelled outside, not not-detected', async () => {
  await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  fireEvent.click(box('CUDA0'))
  expect(box('CUDA0').checked, 'unchecked').toBe(false)
  expect(labelText('CUDA0').endsWith(OUTSIDE), 'the outside words').toBe(true)
  expect(labelText('CUDA0')).not.toContain(en('model-profile-gpu-not-detected'))
})

test('67 DB.4: a set, entry device CUDA0,ROCm0: the Notice names CUDA0 and the set, every placeholder filled', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'ROCm0,ROCm1')
  expect(gpus.querySelector('p.notice')?.textContent?.trim()).toBe(
    filled(NOTE_SET, 'CUDA0', 'ROCm0, ROCm1 (not detected)'),
  )
})

test('67 DB.4: cpu, entry device CUDA0,ROCm0: the cpu Notice names both checked GPUs, every placeholder filled', async () => {
  const { gpus } = await entryPage('CUDA0,ROCm0', 'none')
  expect(gpus.querySelector('p.notice')?.textContent?.trim()).toBe(
    filled(NOTE_CPU, 'CUDA0, ROCm0'),
  )
})

// ── 67 DB.5 to DB.7: no split editor while an outside GPU is checked, one message

test('67 DB.5: a set, entry with an outside GPU checked under split tensor: no split editor shows; unchecking it brings them back with the file weights', async () => {
  const { gpus } = await entryPage(
    'CUDA0,ROCm0,ROCm1',
    'ROCm0,ROCm1',
    {},
    { 'split-mode': 'tensor', 'tensor-split': '1,2,3' },
  )
  expect(gpus.querySelector('[data-gpu-weight]'), 'no weight field').toBeNull()
  expect(gpus.querySelector('.blocks-slider'), 'no slider').toBeNull()
  expect(
    gpus.querySelector('[id^="model-profile-gpu-share-"]'),
    'no share',
  ).toBeNull()
  expect(gpus.querySelector('.gpu-blocks-line'), 'no blocks line').toBeNull()
  expect(
    within(gpus).queryAllByRole('button', { name: /^Move (up|down)/ }),
  ).toHaveLength(0)
  expect(
    within(gpus).queryByRole('button', { name: en('model-profile-gpu-auto') }),
  ).toBeNull()
  expect(
    within(gpus).queryByRole('button', { name: en('model-profile-gpu-even') }),
  ).toBeNull()

  box('CUDA0').focus()
  fireEvent.click(box('CUDA0'))
  expect(
    (
      document.getElementById(
        'model-profile-gpu-weight-ROCm0',
      ) as HTMLInputElement | null
    )?.value,
    'ROCm0 keeps its file weight',
  ).toBe('2')
  expect(
    (
      document.getElementById(
        'model-profile-gpu-weight-ROCm1',
      ) as HTMLInputElement | null
    )?.value,
    'ROCm1 keeps its file weight',
  ).toBe('3')
  expect(
    gpus.querySelector('[id^="model-profile-gpu-share-"]'),
    'shares show',
  ).not.toBeNull()
  expect(
    within(gpus).getAllByRole('button', { name: /^Move up/ }).length,
  ).toBeGreaterThan(0)
  expect(
    within(gpus).getByRole('button', { name: en('model-profile-gpu-auto') }),
  ).toBeDefined()
  expect(
    within(gpus).getByRole('button', { name: en('model-profile-gpu-even') }),
  ).toBeDefined()
  expect(document.activeElement, 'focus stays on the box').toBe(box('CUDA0'))
})

test('67 DB.6: a set, entry with an outside GPU checked under split layer with the model file read: no Blocks field and no blocks line; unchecking it brings the Blocks fields back', async () => {
  const { gpus } = await entryPage(
    'CUDA0,ROCm0,ROCm1',
    'ROCm0,ROCm1',
    {
      modelInfo: {
        model: MODEL_FILE,
        info: { blockCount: 40, moe: false, expertCount: 0, expertUsed: 0 },
        reason: null,
      },
    },
    { 'split-mode': 'layer', 'tensor-split': '1,2,3' },
  )
  expect(
    gpus.querySelector('[id^="model-profile-gpu-blocks-"]'),
    'no Blocks field',
  ).toBeNull()
  expect(gpus.querySelector('.gpu-blocks-line'), 'no blocks line').toBeNull()

  fireEvent.click(box('CUDA0'))
  expect(
    document.getElementById('model-profile-gpu-blocks-ROCm0'),
    'ROCm0 shows a Blocks field',
  ).not.toBeNull()
  expect(
    gpus.querySelector('.gpu-blocks-line'),
    'the budget line shows',
  ).not.toBeNull()
})

test('67 DB.7: a set, entry device CUDA0 and ROCm0 checked and saved: the 422 shows as the field error with no Notice; the error clears on a change and the Notice returns', async () => {
  const refusal = {
    key: 'model-profile-device-outside',
    args: [ID, PROFILE, 'device', 'CUDA0'],
  }
  const { main, gpus } = await entryPage('CUDA0', 'ROCm0,ROCm1', {
    instanceProfileModelSave: () => reply(422, refusal),
  })
  const error = en(
    'api-model-profile-device-outside',
    ID,
    PROFILE,
    'device',
    'CUDA0',
  )
  const described = () =>
    (gpus.getAttribute('aria-describedby') ?? '').split(/\s+/)

  fireEvent.click(box('ROCm0'))
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(gpus.textContent).toContain(error))
  expect(
    gpus.querySelector('p.notice'),
    'no Notice during the refusal',
  ).toBeNull()
  expect(described(), 'the Notice is not described').not.toContain(
    'model-profile-gpu-outside-note',
  )
  expect(
    box('CUDA0').getAttribute('aria-invalid'),
    'checked boxes are invalid',
  ).toBe('true')
  expect(
    box('ROCm0').getAttribute('aria-invalid'),
    'checked boxes are invalid',
  ).toBe('true')

  fireEvent.click(box('ROCm0'))
  expect(gpus.textContent, 'the refusal clears with the change').not.toContain(
    error,
  )
  expect(
    gpus.querySelector('p.notice')?.textContent?.trim(),
    'CUDA0 is still outside',
  ).toBe(filled(NOTE_SET, 'CUDA0', 'ROCm0, ROCm1 (not detected)'))

  fireEvent.click(box('CUDA0'))
  expect(
    gpus.querySelector('p.notice'),
    'nothing outside is checked',
  ).toBeNull()
  expect(
    gpus.querySelector('#model-profile-gpu-default')?.textContent?.trim(),
    'the default line shows',
  ).toBe(
    en('instance-profile-entry-gpu-default-set', 'ROCm0, ROCm1 (not detected)'),
  )
})

// ── 67 DB.8: the default line first; DB.9 and DB.10: the marks and the probe

test('67 DB.8: no device and a set: the default line is the first paragraph of the fieldset and reads body colour', async () => {
  const { gpus } = await entryPage(null, 'ROCm0,ROCm1')
  const first = gpus.querySelector('p')
  expect(first?.id, 'the default line comes first, before the as-of line').toBe(
    'model-profile-gpu-default',
  )
  expect(first?.classList.contains('muted'), 'not muted').toBe(false)
})

test('67 DB.8: device CUDA0 outside the set: the first paragraph of the fieldset is the Notice', async () => {
  const { gpus } = await entryPage('CUDA0', 'ROCm0,ROCm1')
  expect(gpus.querySelector('p')?.classList.contains('notice')).toBe(true)
})

test('67 DB.9: a set id the probe does not list is marked (not detected) in the default line and in the Notice; the set id outside is not', async () => {
  const { gpus } = await entryPage(null, 'ROCm0,Gone0')
  expect(
    gpus.querySelector('#model-profile-gpu-default')?.textContent?.trim(),
  ).toBe(
    en('instance-profile-entry-gpu-default-set', 'ROCm0, Gone0 (not detected)'),
  )
})

test('67 DB.9: device CUDA0 with a set holding an unlisted Gone0: the Notice marks Gone0 and not CUDA0', async () => {
  const { gpus } = await entryPage('CUDA0', 'ROCm0,Gone0')
  expect(gpus.querySelector('p.notice')?.textContent?.trim()).toBe(
    filled(NOTE_SET, 'CUDA0', 'ROCm0, Gone0 (not detected)'),
  )
})

test('67 DB.9: a probe that failed (503) marks nothing: the default line reads the set as written', async () => {
  const { gpus } = await entryPage(null, 'ROCm0,Gone0', {
    devices: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  expect(
    gpus.querySelector('#model-profile-gpu-default')?.textContent?.trim(),
  ).toBe(en('instance-profile-entry-gpu-default-set', 'ROCm0, Gone0'))
})

// ── 67 DB.10: no "No GPU found" for a set the probe does not list ───────

test('67 DB.10: a set none of whose ids the probe lists: no none-found line, and the default line marks the id', async () => {
  const { gpus } = await entryPage(null, 'Gone0')
  expect(
    within(gpus).queryByText(en('model-profile-gpu-none-found')),
    'no none-found line',
  ).toBeNull()
  expect(
    gpus.querySelector('#model-profile-gpu-default')?.textContent?.trim(),
  ).toBe(en('instance-profile-entry-gpu-default-set', 'Gone0 (not detected)'))
})

test('67 DB.10: a probe that answered a moment and no GPU: the none-found line shows (a guard, green before the change)', async () => {
  const { gpus } = await entryPage(null, 'ROCm0', {
    devices: { probedAt: DEVICES.probedAt, devices: [] },
  })
  expect(
    within(gpus).getByText(en('model-profile-gpu-none-found')),
  ).toBeDefined()
})

// ── 67 DB.11: the two changed notes, exactly ────────────────────────────

test('67 DB.11: the two changed notes read the Part C words in en_US.json', () => {
  const s = strings as Record<string, string>
  expect(s['instance-profile-entry-gpu-outside-note']).toBe(NOTE_SET)
  expect(s['instance-profile-entry-gpu-outside-note-cpu']).toBe(NOTE_CPU)
})
