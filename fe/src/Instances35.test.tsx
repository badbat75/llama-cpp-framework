// Brief 35, the engines' port refusals (fe/briefs/35-port-refusals.md, section 5,
// criteria 35 P.1 and P.2): the create form answers the two refusals of the
// node's port proposal with their own texts, not with the generic ones.
//
// The English of each new key is the brief's own sentence: the texts sit in the
// `EN` mirror of fe/src/test/bff.ts (the brief's section 2), and `en_US.json` is
// pinned to that mirror by `1a strings` and by 35 P.7.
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
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── Fixtures ──────────────────────────────────────────────────────────────

/** The one row of GET /api/profiles/server the create form reads. */
const POOL: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8080, tags: [], instance: null },
]

/** The instance profile pool the create form's select lists. */
const IPOOL: InstanceProfile[] = [
  {
    id: 'default',
    name: 'Default profile',
    server: 'default',
    models: [],
    usedBy: [],
  },
  { id: 'lab', name: 'Lab profile', server: 'default', models: [], usedBy: [] },
]

// The sign-in Dialog of the create form: jsdom has no showModal.
let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ───────────────────────────────────────────────────────────────

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The app on the list, with no instances: the + is the only way in. */
async function overview(options: Parameters<typeof fakeBff>[0] = {}) {
  const bff = fakeBff({
    serverProfiles: POOL,
    instanceProfiles: IPOOL,
    instances: [],
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() => expect(main.querySelector('.ot-add')).not.toBeNull())
  return { bff, main }
}

/** The create form, once the list's + is pressed. */
async function openForm(main: HTMLElement): Promise<HTMLElement> {
  const adds = [...main.querySelectorAll<HTMLElement>('.ot-add')]
  expect(adds, 'the list ends with one +').toHaveLength(1)
  press(adds[0]!)
  return within(main).findByRole('form', {
    name: en('instances-new-title'),
  })
}

function idBox(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('profile-name-label'),
  }) as HTMLInputElement
}

function profileSelect(form: HTMLElement): HTMLSelectElement {
  return within(form).getByRole('combobox', {
    name: en('instance-new-instance-profile'),
  }) as HTMLSelectElement
}

function createButton(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', { name: en('create-button') })
}

/** The text of every `role="alert"` inside `form`. */
function alertTexts(form: HTMLElement): string[] {
  return [...form.querySelectorAll('[role="alert"]')].map(
    (a) => a.textContent ?? '',
  )
}

/** Fills the form with an ID and a profile, and presses Create. */
function fillAndCreate(form: HTMLElement, id: string, profile: string) {
  type(idBox(form), id)
  fireEvent.change(profileSelect(form), { target: { value: profile } })
  press(createButton(form))
}

// ── 35 P.1, P.2: the create form's two port refusals ─────────────────────

test('35 P.1: a 422 engine-ports-invalid with args 9-8 says api-engine-ports-invalid filled with 9-8 in the form alert, keeps the ID and the profile typed, and marks no field', async () => {
  const { main } = await overview({
    instanceCreate: () =>
      reply(422, { key: 'engine-ports-invalid', args: ['9-8'] }),
  })
  const form = await openForm(main)
  fillAndCreate(form, 'lab', 'lab')
  const text = en('api-engine-ports-invalid', '9-8')
  await waitFor(() => expect(alertTexts(form)).toEqual([text]))
  expect(idBox(form).value, 'the ID typed stays').toBe('lab')
  expect(profileSelect(form).value, 'the profile chosen stays').toBe('lab')
  expect(
    form.querySelectorAll('[aria-invalid="true"]'),
    'no field is marked',
  ).toHaveLength(0)
})

test('35 P.2: a 503 no-free-port with args 23620 and 23699 says api-no-free-port filled with both ends in the form alert, not request-failed, and keeps the ID and the profile typed', async () => {
  const { main } = await overview({
    instanceCreate: () =>
      reply(503, { key: 'no-free-port', args: ['23620', '23699'] }),
  })
  const form = await openForm(main)
  fillAndCreate(form, 'lab', 'lab')
  const text = en('api-no-free-port', '23620', '23699')
  await waitFor(() => expect(alertTexts(form)).toEqual([text]))
  expect(alertTexts(form)).not.toContain(en('request-failed'))
  expect(idBox(form).value, 'the ID typed stays').toBe('lab')
  expect(profileSelect(form).value, 'the profile chosen stays').toBe('lab')
})
