// Brief 44 (fe/briefs/44-download-warning.md), slice DW6b: the manager refuses a
// write that adds a download source to an instance's render with 422
// `models-dir-not-writable`, args [model profile, instance, folder, account]
// (ARCHITECTURE.md "A download the instance cannot write", DW3). Each save page
// maps that key to `api-models-dir-not-writable`, with the instance shown by its
// name (never its id), as the page's alert, no field marked (44, section 4).
// "44b.n" names the criterion here: one test per page that answers the key.
// The whole app renders against the fake bff (mocked fetch).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileHref, instanceHref } from './route.ts'
import {
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ModelProfile,
} from './test/bff.ts'
import { cardHeadings } from './test/modelProfileCards.ts'

/** An instance id of 8 hex digits, distinct from its name, so a page that shows
 * the id instead of the name is caught. */
const ID = 'c0ffee12'
const NAME = 'Edge'
const FOLDER = '/var/lib/private-ai/models'
const ACCOUNT = 'private-ai'
const MODEL = 'Qwen3-27B'

const ITEM: Instance = {
  id: ID,
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8580,
  label: NAME,
  hostname: '10.0.0.9',
  tags: [],
  instanceTags: [],
  boot: null,
  serverProfile: null,
  instanceProfile: 'office',
  removable: false,
}

/** The refusal of the manager's write: the model profile, the instance by its
 * id, the folder and the account. */
function refusal(model: string) {
  return { key: 'models-dir-not-writable', args: [model, ID, FOLDER, ACCOUNT] }
}

/** The text the page shows for it (44 section 2), the instance by its name. */
function words(model: string): string {
  return en('api-models-dir-not-writable', model, NAME, FOLDER, ACCOUNT)
}

/** The number of inputs of `root` the page marks invalid (aria-invalid="true"). */
function invalidFields(root: HTMLElement): number {
  return root.querySelectorAll(
    'input[aria-invalid="true"], select[aria-invalid="true"], textarea[aria-invalid="true"]',
  ).length
}

/** The text of every alert of `root`, whitespace collapsed. */
function alertTexts(root: HTMLElement): string[] {
  return Array.from(root.querySelectorAll<HTMLElement>('[role="alert"]')).map(
    (el) => (el.textContent ?? '').replace(/\s+/g, ' ').trim(),
  )
}

/** Waits until an alert of `root` holds `text`. */
async function expectAlert(root: HTMLElement, text: string) {
  await waitFor(() =>
    expect(
      alertTexts(root).some((a) => a.includes(text)),
      `an alert reads ${text}`,
    ).toBe(true),
  )
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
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

// ── 1. The model profile save (ModelProfilePage, PUT /api/profiles/model/{id}) ─

const MODEL_HASH = `#/profiles/model/${MODEL}`
const MODEL_PUT = `/api/profiles/model/${MODEL}`
const BASE: Record<string, string> = {
  'ctx-size': '172032',
  'moe-cache-mib': '512',
  'n-cpu-moe': '20',
  'split-mode': 'tensor',
  fit: 'off',
  'spec-type': 'none',
  embeddings: 'true',
  pooling: 'mean',
}

test('44b.1: a model profile save the manager refuses with models-dir-not-writable shows the words, the instance by name, in the save bar alert', async () => {
  startAt(MODEL_HASH)
  const bff = fakeBff({
    instances: [ITEM],
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({}, { id: MODEL, revision: 'r1', values: { ...BASE } }),
      ),
    modelProfileSave: () => reply(422, refusal(MODEL)),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('heading', {
    level: 3,
    name: cardHeadings()[0]!,
  })
  fireEvent.change(
    await within(main).findByRole('combobox', {
      name: en('model-profile-pooling'),
    }),
    { target: { value: 'rank' } },
  )
  press(await within(main).findByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'PUT' && c.path === MODEL_PUT),
    ).toHaveLength(1),
  )
  await expectAlert(main, en('save-refused', words(MODEL)))
  expect(alertTexts(main).join(' ')).not.toContain('models-dir-not-writable')
  expect(invalidFields(main), 'no field marked invalid').toBe(0)
})

// ── 2. The model profile create from a file (NewProfile, POST /api/profiles/model) ─

const CREATE = '/api/profiles/model'
const LIST_ROWS: ModelProfile[] = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: '',
  },
  {
    id: 'Old-Coder',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: false,
    model: '',
  },
]

/** The create form open at #/profiles/model, the list loaded. */
async function listWith(options: BffOptions = {}) {
  startAt('#/profiles/model')
  const bff = fakeBff({
    instances: [ITEM],
    modelProfiles: LIST_ROWS,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('model-profiles-title') })
  return { bff, main }
}

async function openForm(main: HTMLElement): Promise<HTMLElement> {
  press(within(main).getByRole('button', { name: en('model-profiles-new') }))
  return within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
}

function typeInto(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

test('44b.2: a model profile create from a file the manager refuses with models-dir-not-writable shows the words, the instance by name, as the form alert', async () => {
  const { bff, main } = await listWith({
    modelProfileCreate: () => reply(422, refusal(MODEL)),
  })
  const form = await openForm(main)
  typeInto(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    'New-Model',
  )
  const box = await within(form).findByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  await waitFor(() =>
    expect(form.querySelectorAll('[role="option"]').length).toBeGreaterThan(0),
  )
  fireEvent.keyDown(box, { key: 'ArrowDown', code: 'ArrowDown' })
  fireEvent.keyDown(box, { key: 'Enter', code: 'Enter' })
  press(await within(form).findByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(bff.to('POST', CREATE)).toHaveLength(1))
  await expectAlert(main, words(MODEL))
  expect(invalidFields(form), 'no field of the form marked invalid').toBe(0)
})

// ── 3. The model profile create as a copy (NewProfile, POST /api/profiles/model) ─

test('44b.3: a model profile copy the manager refuses with models-dir-not-writable shows the words, the instance by name, as the form alert', async () => {
  const { bff, main } = await listWith({
    modelProfileCreate: () => reply(422, refusal(MODEL)),
  })
  const form = await openForm(main)
  typeInto(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    'Copy-Of-Coder',
  )
  press(within(form).getByRole('radio', { name: en('model-source-copy') }))
  fireEvent.change(
    await within(form).findByRole('combobox', {
      name: en('model-profile-copy-from'),
    }),
    { target: { value: 'Old-Coder' } },
  )
  press(await within(form).findByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(bff.to('POST', CREATE)).toHaveLength(1))
  await expectAlert(main, words(MODEL))
  expect(invalidFields(form), 'no field of the form marked invalid').toBe(0)
})

// ── 4. The instance profile entry add (InstanceProfilePage, POST .../models) ──

const PROFILE = 'office'
const PROFILE_READ = `/api/profiles/instance/${PROFILE}`
const MODELS_POST = `${PROFILE_READ}/models`
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [MODEL], usedBy: [ID] },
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
  {
    id: 'gemma-3-12b-it',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [],
    model: '/m/gemma-3-12b-it.gguf',
  },
]

test('44b.4: an instance profile entry add the manager refuses with models-dir-not-writable shows the words, the instance by name, as the section alert', async () => {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff({
    instances: [ITEM],
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: MODEL, keys: 0 }],
        usedBy: [ID],
        revision: 'r1',
      }),
    serverProfiles: [{ id: 'default', tags: [], port: 8080 }],
    modelProfiles: MODEL_POOL,
    instanceProfileModelAdd: () => reply(422, refusal(MODEL)),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  press(
    within(main).getByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  const addBox = await within(form).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })
  await waitFor(() =>
    expect(
      addBox.querySelectorAll('option[value="gemma-3-12b-it"]').length,
    ).toBe(1),
  )
  fireEvent.change(addBox, { target: { value: 'gemma-3-12b-it' } })
  press(
    await within(form).findByRole('button', {
      name: en('instance-profile-models-add-button'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter((c) => c.method === 'POST' && c.path === MODELS_POST),
    ).toHaveLength(1),
  )
  await expectAlert(main, words(MODEL))
  expect(invalidFields(form), 'no field of the form marked invalid').toBe(0)
})

// ── 5. The instance's profile switch (InstancePage, PUT /api/instances/{id}/profile) ─

test('44b.5: an instance profile switch the manager refuses with models-dir-not-writable shows the words, the instance by name, in the section alert', async () => {
  startAt(instanceHref(ID))
  const bff = fakeBff({
    instances: [ITEM],
    instanceProfiles: [
      ...POOL,
      { id: 'edge', server: 'default', models: [], usedBy: [] },
    ],
    serverProfiles: [{ id: 'default', tags: [], port: 8080 }],
    instanceProfileSwitch: () => reply(422, refusal(MODEL)),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-start') })
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
  const section = heading.closest('section') as HTMLElement
  const switchBox = await within(section).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })
  await waitFor(() =>
    expect(switchBox.querySelectorAll('option[value="edge"]').length).toBe(1),
  )
  fireEvent.change(switchBox, { target: { value: 'edge' } })
  press(
    await within(section).findByRole('button', {
      name: en('instance-profile-switch'),
    }),
  )
  await waitFor(() =>
    expect(
      bff.calls.filter(
        (c) => c.method === 'PUT' && c.path === `/api/instances/${ID}/profile`,
      ),
    ).toHaveLength(1),
  )
  await expectAlert(section, words(MODEL))
  expect(invalidFields(section), 'no field of the section marked invalid').toBe(
    0,
  )
})

// ── 44b.6 (DW6b): the refusal's text wraps inside the save bar ─

// The alert is a flex item of the column .save-messages (align-items:
// flex-start), so a long folder in the words does not wrap and the page scrolls
// sideways (WCAG 1.4.10). jsdom applies no sheet, so the declaration is read
// from the stylesheet as text, the way DownloadWarning44.test.tsx reads it.
test('44b.6 DW6b: one rule whose selector list targets .save-alert (plain or under .save-messages) sets overflow-wrap: anywhere', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  const targets = rules.filter((m) =>
    m[1]!
      .split(',')
      .some((s) =>
        ['.save-alert', '.save-messages .save-alert'].includes(
          s.replace(/\s+/g, ' ').trim(),
        ),
      ),
  )
  expect(targets, 'the rule that targets the save alert').toHaveLength(1)
  expect(
    /(?:^|;)\s*overflow-wrap\s*:\s*anywhere\s*(?:;|$)/.test(
      targets[0]![2]!.trim(),
    ),
    'it sets overflow-wrap: anywhere',
  ).toBe(true)
})
