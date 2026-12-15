// fe/src/InstanceEntryInvalid80.test.tsx
// Brief 80 (fe/briefs/80-polish-leftovers.md), criterion 80.3 on the
// instance profile's model entry: the `save-invalid` line lives only while
// a field is marked. The refused save is GD2.6's (a weight that is not a
// number stops it); the fixture is InstanceProfiles4.test.tsx's, repeated
// here because a test file imports no other test file.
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
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture (InstanceProfiles4.test.tsx's) ───────────────────────────

/** The pair every test opens, and its routes (IP4's paths). */
const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`

/** The server profile of this instance profile: two of the node's three GPUs,
 * so the entry shows exactly two GPU rows. */
const DEVICES_OF_SERVER = ['CUDA0', 'ROCm0']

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

/** The entry's read, over `values`. */
function entryDoc(values: Record<string, string | null> = {}) {
  return instanceProfileModelEntryDoc(values, {
    profile: PROFILE,
    server: SERVER,
  })
}

/** The model profile of the pair: the entry reads it for the rules that name
 * a model profile key, and saves nothing of it. */
function modelDoc() {
  return modelProfileDoc(
    { 'spec-type': 'draft-mtp' },
    { enabled: undefined, usedBy: [PROFILE] },
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  // jsdom has no scrollIntoView; a card jump calls it on the heading.
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

/** The app on the entry page, its read answering `values`. A save answers 200
 * and applies the sent values to the next read, as the bff does. */
function open(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const loadedValues = { ...entryDoc(values).values }
  const bff = fakeBff({
    // The probe answers: named by every test here, because the fake rejects an
    // unnamed route, and a page that reads the GPUs then shows GD1.7's failure
    // and builds its rows from the server profile's list alone.
    devices: DEVICES,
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
      reply(200, entryDoc({ ...loadedValues, ...values })),
    instanceProfileModelSave: (body) => {
      const sent = (body as { values?: Record<string, unknown> })?.values ?? {}
      for (const [key, value] of Object.entries(sent)) {
        if (value === null || value === undefined) delete loadedValues[key]
        else loadedValues[key] = String(value)
      }
      return reply(200, { revision: 'r2', running: [], notConverged: [] })
    },
    modelProfile: () => reply(200, modelDoc()),
    serverProfile: () => reply(200, serverDoc({ Devices: DEVICES_OF_SERVER })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The page with its read in: the h1 is the model id and the bff is quiet. */
async function loaded(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const r = open(values, options)
  await within(r.main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(r.bff)
  return r
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** A card section, by the title key its h3 shows. */
function card(main: HTMLElement, titleKey: string): HTMLElement {
  const h3 = within(main).getByRole('heading', {
    level: 3,
    name: en(titleKey),
  })
  const section = h3.closest('section')
  expect(section, `${titleKey}: its Card section`).toBeTruthy()
  return section as HTMLElement
}

/** The GPUs fieldset, named by its legend (GD1.4). */
function gpuFieldset(main: HTMLElement): HTMLElement {
  // 86.21: the GPUs fieldset is in the Common card.
  return within(card(main, 'instance-profile-entry-common-card')).getByRole(
    'group',
    { name: en('model-profile-gpus') },
  )
}

/** The weight field of the GPU `id` (GD2.1). */
function weightOf(main: HTMLElement, id: string): HTMLInputElement {
  const el = gpuFieldset(main).querySelector<HTMLInputElement>(
    `#model-profile-gpu-weight-${CSS.escape(id)}`,
  )
  expect(el, `the weight field of ${id}`).toBeTruthy()
  return el as HTMLInputElement
}

/** The sticky Save bar, its buttons, its alerts. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').toBeTruthy()
  return el as HTMLElement
}

function barAlertTexts(main: HTMLElement): string[] {
  return within(bar(main))
    .queryAllByRole('alert')
    .map((a) => text(a))
    .filter((t) => t !== '')
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(bar(main)).getByRole('button', { name: en('save-button') })
}

const INVALID = en('save-invalid')
const SAVED = en('save-saved')
const UNSAVED = en('save-unsaved')

/** The entry with a refused save (GD2.6's): the ROCm0 weight 'x' is no
 * number, the save sends nothing, the bar says save-invalid, the weight is
 * marked. */
async function entryRefused() {
  const page = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  fireEvent.change(weightOf(page.main, 'ROCm0'), { target: { value: 'x' } })
  fireEvent.click(saveButton(page.main))
  await within(page.main).findByText(INVALID)
  expect(
    page.bff.to('PUT', ENTRY),
    'the refused save sends nothing',
  ).toHaveLength(0)
  return page
}

// ── 80.3 on the entry ─────────────────────────────────────────────────────

test("80.3, the instance profile's model entry: after a refused save, editing until no field is marked clears the line while the form is still dirty", async () => {
  const { main } = await entryRefused()
  expect(
    weightOf(main, 'ROCm0').getAttribute('aria-invalid'),
    'the refused save marks the weight',
  ).toBe('true')
  // The edit to a valid weight different from the loaded one: the mark
  // clears, the form stays dirty, so only the marked-fields rule can clear
  // the line.
  fireEvent.change(weightOf(main, 'ROCm0'), { target: { value: '2' } })
  expect(
    weightOf(main, 'ROCm0').getAttribute('aria-invalid'),
    'the edit cleared the mark',
  ).not.toBe('true')
  expect(
    saveButton(main).hasAttribute('aria-disabled'),
    'the form is still dirty',
  ).toBe(false)
  expect(
    within(bar(main)).getByRole('status').textContent,
    'the status line says the unsaved edit',
  ).toBe(UNSAVED)
  expect(
    barAlertTexts(main),
    'the line lives only while a field is marked',
  ).not.toContain(INVALID)
})

test("80.3, the instance profile's model entry: after marks are set, a save that succeeds leaves no line", async () => {
  const { bff, main } = await entryRefused()
  fireEvent.change(weightOf(main, 'ROCm0'), { target: { value: '2' } })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
  await waitFor(() =>
    expect(within(bar(main)).getByRole('status').textContent).toBe(SAVED),
  )
  expect(
    barAlertTexts(main),
    'no line after the successful save',
  ).not.toContain(INVALID)
})

test("80.3, the instance profile's model entry: Discard clears the marks and the line", async () => {
  const { main } = await entryRefused()
  fireEvent.click(
    within(bar(main)).getByRole('button', { name: en('save-discard') }),
  )
  expect(weightOf(main, 'ROCm0').value, 'the weight back to loaded').toBe('1')
  expect(
    weightOf(main, 'ROCm0').getAttribute('aria-invalid'),
    'no mark after Discard',
  ).not.toBe('true')
  expect(
    within(bar(main)).getByRole('status').textContent,
    'the form is clean',
  ).toBe('')
  expect(barAlertTexts(main), 'the line is gone').not.toContain(INVALID)
})
