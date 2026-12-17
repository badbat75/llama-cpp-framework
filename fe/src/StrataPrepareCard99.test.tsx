// Brief 99 (S8d6a, fe/briefs/99-strata-prepare.md) criteria 99.3 to 99.9: the
// prepare card, read before one button: the scan, the builds, what Strata found,
// what is missing, the two switches, what will be written, the name and where it
// goes. The start and its refusals are in StrataPrepareStart99.test.tsx. Names: `99 99.n:`.
import {
  act,
  cleanup,
  fireEvent,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { deferred, en, stubDialog } from './test/bff.ts'
import {
  LLAMA,
  LLAMA_NAME,
  LLAMA_RAW,
  READY,
  addCard,
  addForm,
  build,
  hintOf,
  isOn,
  modelPage,
  scanBody,
  type Found,
  type Missing,
} from './test/prepare99.tsx'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
})

const SCAN_LLAMA = `/api/strata/scan?profile=${LLAMA}`
const MODEL: Found = {
  role: 'model',
  name: 'qwen.gguf',
  path: '/var/lib/private-ai/models/qwen.gguf',
  bytes: 1000,
}
const VISION: Found = {
  role: 'vision',
  name: 'mmproj.gguf',
  path: '/var/lib/private-ai/models/mmproj.gguf',
  bytes: 300,
}
const SHARD: Missing = { name: 'shard2.gguf', role: 'shard2', bytes: null }
/** The tail of the writes line, after its figure ("About {0} will be written ..."). */
const WRITES_TAIL = en('prepare-writes', 'X').split('X')[1]!

// ── 99.3: the scan ──────────────────────────────────────────────────────

test('99 99.3: the card scans its profile once, shows the scanning status until the answer, then the one build found', async () => {
  const held = deferred()
  const { bff, main } = await addCard({ strataScan: () => held.promise })
  const scanning = within(main).getByText(en('prepare-scanning', LLAMA_NAME))
  expect(
    scanning.closest('[role="status"]'),
    'the status is a live status',
  ).not.toBeNull()
  expect(bff.to('GET', SCAN_LLAMA), 'one read').toHaveLength(1)
  held.resolve(scanBody([build()]))
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(
    within(main).queryByText(en('prepare-scanning', LLAMA_NAME)),
    'the scanning text is replaced',
  ).toBeNull()
})

test('99 99.3: from the Add form the focus stays on the select while the card opens', async () => {
  const { main, select: maybe } = await addForm({
    strataScan: () => scanBody([build()]),
  })
  const select = maybe!
  select.focus()
  fireEvent.change(select, { target: { value: LLAMA } })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(document.activeElement).toBe(select)
})

test('99 99.3: a read in flight is dropped when the choice changes: its old answer is not drawn', async () => {
  const slow = deferred()
  const { main, select: maybe } = await addForm({
    strataScan: (profile) =>
      profile === LLAMA
        ? slow.promise
        : scanBody([build({ title: 'Raw build' })]),
  })
  const select = maybe!
  fireEvent.change(select, { target: { value: LLAMA } })
  fireEvent.change(select, { target: { value: LLAMA_RAW } })
  await within(main).findByText(en('prepare-scanned', 'Raw build'))
  slow.resolve(scanBody([build({ title: 'Old build' })]))
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(within(main).queryByText(/Old build/)).toBeNull()
  expect(
    within(main).getByText(en('prepare-scanned', 'Raw build')),
  ).toBeDefined()
})

// ── 99.4: several builds ────────────────────────────────────────────────

test('99 99.4: two builds are a radio group named Model to prepare, in answer order, the first checked, each with its family', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({ title: 'Qwen 3 27B', family: 'qwen3' }),
        build({ title: 'Qwen 3 8B', family: 'qwen3-8b' }),
      ]),
  })
  await within(main).findByText(en('prepare-scanned-many', '2'))
  const group = within(main).getByRole('group', {
    name: en('prepare-build-legend'),
  })
  const radios = within(group).getAllByRole('radio') as HTMLInputElement[]
  expect(radios.map((r) => r.closest('label')?.textContent)).toEqual([
    expect.stringContaining('Qwen 3 27B'),
    expect.stringContaining('Qwen 3 8B'),
  ])
  expect(radios[0]!.checked, 'the first is checked').toBe(true)
  expect(radios[1]!.closest('label')?.textContent).toContain('qwen3-8b')
})

test('99 99.4: one build has no radio group: its title is the first line', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(
    within(main).queryByRole('group', { name: en('prepare-build-legend') }),
  ).toBeNull()
})

test('99 99.4: a custom build adds its muted line about the name', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ custom: true })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  within(main).getByText(en('prepare-custom'))
})

// ── 99.5 and 99.6: what Strata found, what is missing ──────────────────

test('99 99.5: each found file is listed with its role word and its name', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ files: [MODEL, VISION] })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(
    within(main).getByText('qwen.gguf').closest('li')?.textContent,
  ).toContain(en('prepare-role-model'))
  expect(
    within(main).getByText('mmproj.gguf').closest('li')?.textContent,
  ).toContain(en('prepare-role-vision'))
})

test('99 99.5: an empty files list draws no Found heading', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ files: [] })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(within(main).queryByText(en('prepare-found'))).toBeNull()
})

test('99 99.6: a missing required file shows the Notice, the item, the link, and disables Prepare with the Notice as its reason', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ files: [MODEL], missing: [SHARD] })]),
  })
  await within(main).findByText(en('prepare-missing', '1'))
  expect(
    within(main).getByText(
      en('prepare-missing-item', 'shard2.gguf', en('prepare-size-unknown')),
    ),
  ).toBeDefined()
  expect(
    within(main)
      .getByRole('link', { name: en('prepare-models-link') })
      .getAttribute('href'),
  ).toBe('#/profiles/model')
  const start = within(main).getByRole('button', { name: en('prepare-start') })
  expect(start.getAttribute('aria-disabled')).toBe('true')
  expect(hintOf(start), 'the Notice is the reason').toContain(
    en('prepare-missing', '1'),
  )
})

test('99 99.6: Scan again sends the read again and the status says it is scanning', async () => {
  const again = deferred()
  const { bff, main } = await addCard({
    strataScan: (_profile, n) =>
      n === 1
        ? scanBody([build({ files: [MODEL], missing: [SHARD] })])
        : again.promise,
  })
  await within(main).findByText(en('prepare-missing', '1'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-scan-again') }),
  )
  await within(main).findByText(en('prepare-scanning', LLAMA_NAME))
  expect(bff.to('GET', SCAN_LLAMA), 'a second read').toHaveLength(2)
  again.resolve(scanBody([build()]))
})

test('99 99.6: Prepare is disabled with a visible reason when canStart is false', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ canStart: false })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  const start = within(main).getByRole('button', { name: en('prepare-start') })
  expect(start.getAttribute('aria-disabled')).toBe('true')
  expect(hintOf(start), 'the reason is the cannot-start text').toContain(
    en('prepare-cannot-start'),
  )
})

// ── 99.7: the two switches ──────────────────────────────────────────────

test('99 99.7: the draft layer switch is on by default, and its hint names the size, or says it is unknown', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  const mtp = within(main).getByRole('switch', { name: en('prepare-mtp') })
  expect(isOn(mtp), 'on by default').toBe(true)
  expect(hintOf(mtp)).toBe(en('prepare-mtp-hint', en('prepare-size-unknown')))
})

test('99 99.7: with no picture reader file the vision switch is off and disabled, and its hint says why, still reachable', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  const vision = within(main).getByRole('switch', {
    name: en('prepare-vision'),
  })
  expect(isOn(vision)).toBe(false)
  expect(
    (vision as HTMLInputElement).disabled ||
      vision.getAttribute('aria-disabled') === 'true',
    'disabled',
  ).toBe(true)
  expect(hintOf(vision), 'the reason is the hint').toBe(
    en('prepare-vision-none'),
  )
})

test('99 99.7: with a picture reader file the vision switch is on by default', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ files: [MODEL, VISION] })]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(
    isOn(within(main).getByRole('switch', { name: en('prepare-vision') })),
  ).toBe(true)
})

// ── 99.8: what will be written ──────────────────────────────────────────

test('99 99.8: with every size unknown the writes line is not drawn', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({ prepared: [{ what: 'Pack', name: 'qwen-pack', bytes: null }] }),
      ]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(within(main).queryByText(WRITES_TAIL, { exact: false })).toBeNull()
})

test('99 99.8: with known sizes the writes line is drawn, and the derived files are listed', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  expect(within(main).getByText(WRITES_TAIL, { exact: false })).toBeDefined()
  expect(within(main).getByText('qwen-pack', { exact: false })).toBeDefined()
})

// ── 99.9: the name and the instance profile ─────────────────────────────

test('99 99.9: the name is prefilled with the llama.cpp profile name, or its id when it has none', async () => {
  const { main, select } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  const name = within(main).getByRole('textbox', {
    name: en('prepare-name'),
  }) as HTMLInputElement
  expect(name.value).toBe(LLAMA_NAME)
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  fireEvent.change(select!, { target: { value: LLAMA_RAW } })
  await waitFor(() =>
    expect(
      (
        within(main).getByRole('textbox', {
          name: en('prepare-name'),
        }) as HTMLInputElement
      ).value,
    ).toBe(LLAMA_RAW),
  )
})

test('99 99.9: a blank name is refused in the field before any send', async () => {
  const { bff, main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  const name = within(main).getByRole('textbox', { name: en('prepare-name') })
  fireEvent.change(name, { target: { value: '   ' } })
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-start') }),
  )
  expect(name.getAttribute('aria-invalid')).toBe('true')
  expect(bff.to('POST', '/api/strata/prepare')).toHaveLength(0)
})

test('99 99.9: from the Add form the card says it is added to the instance profile by name', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  within(main).getByText(en('prepare-adds-to', 'Strata'))
})

test('99 99.9: a card opened from a model page says to add it from the profile page', async () => {
  const { main } = await modelPage({ strataScan: () => scanBody([build()]) })
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-open') }),
  )
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  within(main).getByText(en('prepare-adds-to-none'))
})

test('99 99.9: Enter in the Name field sends no POST, neither the add nor the prepare start', async () => {
  const { bff, main, form } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  const name = within(main).getByRole('textbox', { name: en('prepare-name') })
  fireEvent.keyDown(name, { key: 'Enter' })
  fireEvent.submit(form)
  expect(
    bff.calls.filter((c) => c.method === 'POST'),
    'no write',
  ).toEqual([])
})

test('99 99.1: a typed name is kept when the same llama.cpp profile is chosen again', async () => {
  const { main, select } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  await within(main).findByText(en('prepare-scanned', 'Qwen 3 27B'))
  fireEvent.change(
    within(main).getByRole('textbox', { name: en('prepare-name') }),
    { target: { value: 'Mine' } },
  )
  fireEvent.change(select!, { target: { value: READY } })
  fireEvent.change(select!, { target: { value: LLAMA } })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('prepare-title', LLAMA_NAME),
  })
  expect(
    (
      within(main).getByRole('textbox', {
        name: en('prepare-name'),
      }) as HTMLInputElement
    ).value,
  ).toBe('Mine')
})

test('99 99.6: prepare-cannot-start is not drawn under a build with missing files', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([build({ canStart: false, files: [MODEL], missing: [SHARD] })]),
  })
  await within(main).findByText(en('prepare-missing', '1'))
  expect(
    within(main).queryByText(en('prepare-cannot-start')),
    'the missing Notice is the reason, not the cannot-start line',
  ).toBeNull()
})
