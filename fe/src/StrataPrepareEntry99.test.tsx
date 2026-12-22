// Brief 99 (S8d6a, fe/briefs/99-strata-prepare.md) criteria 99.1 and 99.2: where a
// Strata prepare starts. The Add form of a Strata instance profile has a second
// group of llama.cpp model profiles; the llama.cpp model page has the button
// "Prepare for Strata". Neither on a node without Strata (98.11). Names: `99 99.n:`.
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
  ENGINES_ONE,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'
import {
  LLAMA,
  LLAMA_NAME,
  LLAMA_RAW,
  MODEL_POOL,
  PROFILE,
  READY,
  addForm,
  base,
  build,
  instanceDoc,
  modelPage,
  scanBody,
} from './test/prepare99.tsx'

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

/** The groups of the Add form's select: each label with its option texts. */
function groups(select: HTMLSelectElement | null) {
  return [...(select?.querySelectorAll('optgroup') ?? [])].map((g) => ({
    label: g.label,
    options: [...g.querySelectorAll('option')].map((o) => o.textContent),
  }))
}

// ── 99.1: the Add form's second group ───────────────────────────────────

test('99 99.1: the Add form of a Strata profile groups its options: Ready for Strata first, then the llama.cpp profiles by name or id', async () => {
  const { select } = await addForm()
  expect(groups(select)).toEqual([
    { label: en('prepare-group-ready'), options: ['strata-a'] },
    {
      label: en('prepare-group-prepare'),
      options: [LLAMA_NAME, LLAMA_RAW],
    },
  ])
})

test('99 99.1: a Strata profile with no llama.cpp model profile shows no group label, as today', async () => {
  // Positive control: with a llama.cpp profile listed the two groups are drawn.
  const control = await addForm()
  expect(control.select?.querySelectorAll('optgroup')).toHaveLength(2)
  cleanup()
  const { select } = await addForm({
    modelProfiles: MODEL_POOL.filter((m) => m.engine === 'strata'),
  })
  expect(select?.querySelectorAll('optgroup') ?? []).toHaveLength(0)
  expect(
    [...(select?.options ?? [])].map((o) => o.textContent),
    'the one Strata profile is still offered',
  ).toContain('strata-a')
})
test('99 99.1: with no model profile at all the form says none, and draws no group', async () => {
  const { main, select } = await addForm({ modelProfiles: [] })
  expect(select?.querySelectorAll('optgroup') ?? []).toHaveLength(0)
  within(main).getByText(en('instance-profile-models-add-none'))
})

test('99 99.1: a llama.cpp instance profile keeps its form, with no optgroup (98.11 guard)', async () => {
  const control = await addForm()
  expect(control.select?.querySelectorAll('optgroup')).toHaveLength(2)
  cleanup()
  const llamaPool = [
    {
      id: PROFILE,
      engine: 'llama.cpp',
      engineAvailable: true,
      server: 'default',
      models: [],
      usedBy: [],
    },
  ]
  const { select } = await addForm({
    instanceProfiles: llamaPool,
    serverProfiles: [
      {
        id: 'default',
        engine: 'llama.cpp',
        engineAvailable: true,
        tags: [],
        port: 8080,
      },
    ],
    instanceProfile: () => reply(200, { ...instanceDoc(), server: 'default' }),
  })
  expect(select?.querySelectorAll('optgroup') ?? []).toHaveLength(0)
})
test('99 99.1: with no Strata installed the Add form draws no group label (98.11)', async () => {
  const control = await addForm()
  expect(control.select?.querySelectorAll('optgroup')).toHaveLength(2)
  cleanup()
  const { select } = await addForm({ engines: ENGINES_ONE })
  expect(select?.querySelectorAll('optgroup') ?? []).toHaveLength(0)
})
test('99 99.1: choosing a llama.cpp profile replaces the rest of the form by the card; choosing a Strata profile brings it back', async () => {
  const { bff, main, form, select } = await addForm({
    strataScan: () => scanBody([build()]),
  })
  fireEvent.change(select!, { target: { value: LLAMA } })
  await within(form).findByRole('heading', {
    level: 3,
    name: en('prepare-title', LLAMA_NAME),
  })
  expect(
    within(main).queryByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
    'the form Add button is gone',
  ).toBeNull()
  fireEvent.change(select!, { target: { value: READY } })
  await waitFor(() =>
    expect(
      within(main).getByRole('button', {
        name: en('instance-profile-models-add-button'),
      }),
    ).toBeDefined(),
  )
  expect(bff.to('GET', `/api/strata/scan?profile=${READY}`)).toHaveLength(0)
})

// ── 99.2: the llama.cpp model page ──────────────────────────────────────

test('99 99.2: a llama.cpp model page of a node with two engines draws Prepare for Strata as a collapsed button', async () => {
  const { main } = await modelPage()
  const open = within(main).getByRole('button', {
    name: en('prepare-open-add'),
  })
  expect(open.getAttribute('aria-expanded')).toBe('false')
  expect(open.className).toContain('secondary')
})

test('99 99.2: the button opens the card in place, with the focus on its heading (2.4.3)', async () => {
  const { main } = await modelPage({ strataScan: () => scanBody([build()]) })
  const open = within(main).getByRole('button', {
    name: en('prepare-open-add'),
  })
  fireEvent.click(open)
  expect(open.getAttribute('aria-expanded')).toBe('true')
  const heading = await within(main).findByRole('heading', {
    level: 3,
    name: en('prepare-title', 'Qwen 27B'),
  })
  const region = document.getElementById(
    open.getAttribute('aria-controls') ?? '',
  )
  expect(region, 'aria-controls names the card').not.toBeNull()
  expect(region!.contains(heading), 'the card holds the heading').toBe(true)
  expect(document.activeElement).toBe(heading)
})

test('99 99.2: pressing the button again closes the card and returns the focus to the button', async () => {
  const { main } = await modelPage({ strataScan: () => scanBody([build()]) })
  const open = within(main).getByRole('button', {
    name: en('prepare-open-add'),
  })
  fireEvent.click(open)
  await within(main).findByRole('heading', {
    level: 3,
    name: en('prepare-title', 'Qwen 27B'),
  })
  fireEvent.click(open)
  await waitFor(() =>
    expect(
      within(main).queryByRole('heading', {
        level: 3,
        name: en('prepare-title', 'Qwen 27B'),
      }),
    ).toBeNull(),
  )
  expect(document.activeElement).toBe(open)
})

test('99 99.2: the card Cancel closes it and returns the focus to the button', async () => {
  const { main } = await modelPage({ strataScan: () => scanBody([build()]) })
  const open = within(main).getByRole('button', {
    name: en('prepare-open-add'),
  })
  fireEvent.click(open)
  await within(main).findByRole('heading', {
    level: 3,
    name: en('prepare-title', 'Qwen 27B'),
  })
  fireEvent.click(within(main).getByRole('button', { name: /^Cancel$/ }))
  await waitFor(() => expect(document.activeElement).toBe(open))
})

test('99 99.2 and 98.11: the button is absent on a node with one engine', async () => {
  const control = await modelPage()
  within(control.main).getByRole('button', { name: en('prepare-open-add') })
  cleanup()
  const { main } = await modelPage({ engines: ENGINES_ONE })
  expect(
    within(main).queryByRole('button', { name: en('prepare-open-add') }),
  ).toBeNull()
})
test('99 99.2: the button is absent on a Strata model profile page', async () => {
  const control = await modelPage()
  within(control.main).getByRole('button', { name: en('prepare-open-add') })
  cleanup()
  startAt('#/profiles/model/strata-a')
  fakeBff(
    base({
      modelProfile: () =>
        reply(200, {
          id: 'strata-a',
          name: 'strata-a',
          engine: 'strata',
          engineAvailable: true,
          values: {},
          projectUrl: null,
          revision: 'r-strata',
          usedBy: [],
          tags: [],
          shadows: [],
        }),
    }),
  )
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en('strata-model-files') },
    { timeout: 1500 },
  )
  expect(
    within(main).queryByRole('button', { name: en('prepare-open-add') }),
  ).toBeNull()
})

test('99 99.2: with unsaved edits on the model page the button stays and the saved note shows', async () => {
  const { main } = await modelPage({
    strataScan: () => scanBody([build()]),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { embeddings: 'true', pooling: 'mean' },
          { name: 'Qwen 27B' },
        ),
      ),
  })
  fireEvent.change(
    within(main).getByRole('combobox', {
      name: en('model-profile-embedding-mode'),
    }),
    { target: { value: 'false' } },
  )
  await waitFor(() => expect(main.querySelector('.save-bar')).not.toBeNull())
  const open = within(main).getByRole('button', {
    name: en('prepare-open-add'),
  })
  fireEvent.click(open)
  await within(main).findByText(en('prepare-saved-note'))
})
