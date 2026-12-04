// Brief 35, the engines' port refusals (fe/briefs/35-port-refusals.md, section 5,
// criteria 35 P.3 to P.5): the instance page's Address section answers a
// refused port with the text that names the holder. A framework component
// (the web UI, the gateway) holds its port on every address, so its refusal
// has a text of its own; an instance holding the address names the instance.
// Every refusal marks the Port field, describes it with the text, and fills the
// section's alert; the focus moves to the Port.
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
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── Fixtures ──────────────────────────────────────────────────────────────

/** The instance the page opens: a record with a host and a port. */
const ITEM: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8100,
  serverProfile: 'default',
  instanceProfile: 'default',
  hostname: '127.0.0.1',
  removable: true,
}

const POOL: InstanceProfile[] = [
  {
    id: 'default',
    name: 'Default profile',
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: ['default'],
  },
]

const SERVERS: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8580, tags: [], instance: null },
]

const ADDRESS_PUT = '/api/instances/default/address'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/instances/default')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ───────────────────────────────────────────────────────────────

async function flushTasks(n = 3) {
  await Promise.all(
    Array.from({ length: n }, () => new Promise((r) => setTimeout(r, 0))),
  )
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The texts of a control's `aria-describedby` runs. */
function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

/** The `role="alert"` of `root` holding `wanted`. */
function alertOf(root: HTMLElement, wanted: string): HTMLElement {
  const el = within(root).getByText(wanted)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${wanted}: in a role="alert"`).not.toBeNull()
  return alert as HTMLElement
}

/** The field of the Field pattern whose label says `label`. */
function fieldByLabel(root: HTMLElement, label: string): HTMLInputElement {
  const labelEl = within(root).getByText(label, { selector: 'label' })
  const id = labelEl.getAttribute('for')
  expect(id, `the ${label} label names its field`).not.toBeNull()
  const el = document.getElementById(id!)
  expect(el, `the field of the ${label} label`).not.toBeNull()
  return el as HTMLInputElement
}

/** Records what the Port says when the focus lands on it. */
function watchFocus(el: HTMLElement) {
  const at = { focused: false }
  el.addEventListener('focus', () => {
    at.focused = true
  })
  return at
}

/** The instance page, with its head read. */
async function instanceLoaded(options: BffOptions = {}) {
  const bff = fakeBff({
    instances: [ITEM],
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: /^/ })
  await flushTasks(6)
  return { bff, main }
}

/** The address section of 26.14, found by the heading the brief gives it. */
async function addressSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-address-title'),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, 'the address section holds its heading').not.toBeNull()
  return s as HTMLElement
}

function portField(s: HTMLElement): HTMLInputElement {
  return fieldByLabel(s, en('instance-address-port'))
}

function saveButton(s: HTMLElement): HTMLButtonElement {
  return within(s).getByRole('button', {
    name: en('instance-address-save'),
  }) as HTMLButtonElement
}

function sentPut(bff: ReturnType<typeof fakeBff>): unknown[] {
  return bff.calls
    .filter((c) => c.method === 'PUT' && c.path === ADDRESS_PUT)
    .map((c) => c.body)
}

/** Saves a host and a port the page accepts, and waits for the one write. */
async function save(
  s: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
  port: string,
) {
  type(
    within(s).getByRole('textbox', { name: en('instance-address-host') }),
    '127.0.0.1',
  )
  type(portField(s), port)
  press(saveButton(s))
  await waitFor(() => expect(sentPut(bff)).toHaveLength(1))
  await flushTasks(6)
}

/** The shared expectation of 35 P.3 to P.5: the Port is marked, described by
 *  the text, the section's alert holds it, and the focus has moved to the
 *  Port once the words are there. */
async function expectPortRefused(
  answer: () => Response,
  sentence: string,
): Promise<void> {
  const { bff, main } = await instanceLoaded({
    instanceAddress: answer,
  })
  const s = await addressSection(main)
  const port = portField(s)
  const at = watchFocus(port)
  await save(s, bff, '8581')
  expect(alertOf(s, sentence).textContent, 'the section alert').toBe(sentence)
  expect(port.getAttribute('aria-invalid'), 'the Port is marked').toBe('true')
  expect(
    described(port).join(' '),
    'the Port is described by the words',
  ).toContain(sentence)
  expect(at.focused, 'the focus moves to the Port').toBe(true)
}

// ── 35 P.3, P.4, P.5: the address save's port refusals ───────────────────

test('35 P.3: a 409 bff-port-in-use says api-bff-port-in-use in the Port field description and the section alert, marks the Port aria-invalid, and moves the focus there', async () => {
  await expectPortRefused(
    () => reply(409, { key: 'bff-port-in-use', args: [] }),
    en('api-bff-port-in-use'),
  )
})

test('35 P.4: a 409 gateway-port-in-use says api-gateway-port-in-use in the Port field description and the section alert, marks the Port aria-invalid, and moves the focus there', async () => {
  await expectPortRefused(
    () => reply(409, { key: 'gateway-port-in-use', args: [] }),
    en('api-gateway-port-in-use'),
  )
})

test('35 P.5: a 409 address-in-use naming llama.cpp :23620 says api-address-in-use with that name in the Port field description and the section alert, and marks the Port aria-invalid', async () => {
  const sentence = en('api-address-in-use', 'llama.cpp :23620')
  const { bff, main } = await instanceLoaded({
    instanceAddress: () =>
      reply(409, { key: 'address-in-use', args: ['llama.cpp :23620'] }),
  })
  const s = await addressSection(main)
  const port = portField(s)
  await save(s, bff, '8581')
  expect(alertOf(s, sentence).textContent, 'the section alert').toBe(sentence)
  expect(port.getAttribute('aria-invalid'), 'the Port is marked').toBe('true')
  expect(
    described(port).join(' '),
    'the Port is described by the words',
  ).toContain(sentence)
})
