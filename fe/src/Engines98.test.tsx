// Brief 98 (S7wa, fe/briefs/98-strata-web-ui.md), the engines store and the
// engine choice on the two pool creates that ask for it: New server profile
// (here) and New model profile (EngineModelCreate98.test.tsx). Criteria 98.1 to
// 98.4 and the server form of 98.11. Names cite the criterion first.
//
// What jsdom cannot see is the UX check's (98.12): the radio fieldset's wrap at
// 320 px and 200 % text, and the focus rings.
import {
  act,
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
  ENGINE_LLAMA,
  ENGINES_ONE,
  ENGINES_TWO,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type ServerProfile,
} from './test/bff.ts'

const LIST = '/api/profiles/server'
const ENGINES = '/api/engines'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt('#/profiles/server')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** One row of GET /api/profiles/server, with its engine and name. */
function row(
  id: string,
  name: string,
  engine: string,
  port = 8580,
): ServerProfile {
  return { id, name, engine, port, tags: [], instance: null }
}

/** Two rows: a llama.cpp profile and a Strata one. */
const ROWS = [
  row('default', 'Default', 'llama.cpp', 8580),
  row('edge', 'Edge', 'strata', 9931),
]

/** Lets jsdom's queued tasks run. */
async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** The app at #/profiles/server with the pool read answered. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({ serverProfiles: ROWS, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() => {
    if (within(main).queryByRole('table') === null)
      throw new Error('the pool read has not answered')
  })
  return { bff, main }
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The form of New server profile, once its opener is pressed. */
async function openForm(main: HTMLElement): Promise<HTMLElement> {
  press(within(main).getByRole('button', { name: en('server-profiles-new') }))
  return within(main).findByRole('form', {
    name: en('server-profiles-new-title'),
  })
}

function boxIn(form: HTMLElement): HTMLInputElement {
  return within(form).getByRole('textbox', {
    name: en('server-profile-name'),
  }) as HTMLInputElement
}

/** The Engine choice of the form, once it is drawn. */
async function engineGroup(form: HTMLElement): Promise<HTMLElement> {
  return within(form).findByRole('group', { name: en('create-engine') })
}

/** The radios of the Engine choice, in their order. */
function engineRadios(group: HTMLElement): HTMLInputElement[] {
  return within(group).getAllByRole('radio') as HTMLInputElement[]
}

function labelOf(el: HTMLInputElement): string {
  return el.labels?.[0]?.textContent ?? ''
}

function postsTo(bff: { to(m: string, p: string): { body: unknown }[] }) {
  return bff.to('POST', LIST)
}

// ── 98.1 The engines store ─────────────────────────────────────────────

test('98 98.1: with two engines the New server profile form draws the Engine choice, one radio per engine in the list order, llama.cpp checked', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  expect(radios.map(labelOf), 'the labels are the engines').toEqual([
    'llama.cpp',
    'Strata',
  ])
  expect(radios[0]!.checked, 'llama.cpp is checked at start').toBe(true)
})

test('98 98.1: a node with llama.cpp alone draws no Engine choice (the guard of 98.11 on this form)', async () => {
  const { main } = await loaded({ engines: ENGINES_ONE })
  const form = await openForm(main)
  await flushTasks()
  expect(
    within(form).queryByRole('group', { name: en('create-engine') }),
    'no Engine group',
  ).toBeNull()
})

test('98 98.1: the engines are read once for the session, not again on a return to the server profiles page', async () => {
  const { bff, main } = await loaded({ engines: ENGINES_TWO })
  await engineGroup(await openForm(main))
  expect(bff.to('GET', ENGINES), 'read once so far').toHaveLength(1)
  window.location.hash = '#/profiles/instance'
  await flushTasks()
  window.location.hash = '#/profiles/server'
  await flushTasks()
  await engineGroup(await openForm(screen.getByRole('main')))
  expect(bff.to('GET', ENGINES), 'still one read').toHaveLength(1)
})

// ── 98.2 Read failed ───────────────────────────────────────────────────

test('98 98.2: a failed read (500) shows engines-unread under the title with Read again, draws no choice and raises no alert', async () => {
  const { main } = await loaded({
    engines: () => reply(500, { key: 'manager-unavailable', args: [] }),
  })
  const form = await openForm(main)
  await within(form).findByText(en('engines-unread'))
  expect(
    within(form).queryByRole('group', { name: en('create-engine') }),
    'no Engine group',
  ).toBeNull()
  expect(
    within(form).getByRole('button', { name: en('read-again') }),
    'Read again',
  ).toBeTruthy()
  expect(
    form.querySelectorAll('[role="alert"]'),
    'no alert raised',
  ).toHaveLength(0)
})

test('98 98.2: a malformed body (not a list) shows the same engines-unread line', async () => {
  const { main } = await loaded({ engines: () => reply(200, { engines: [] }) })
  const form = await openForm(main)
  await within(form).findByText(en('engines-unread'))
  expect(
    within(form).queryByRole('group', { name: en('create-engine') }),
  ).toBeNull()
})

test('98 98.2: Read again that succeeds removes the line, draws the choice and keeps the typed Name', async () => {
  let reads = 0
  const { main } = await loaded({
    engines: () => {
      reads += 1
      return reads === 1
        ? reply(500, { key: 'manager-unavailable', args: [] })
        : reply(200, ENGINES_TWO)
    },
  })
  const form = await openForm(main)
  await within(form).findByText(en('engines-unread'))
  type(boxIn(form), 'edge-box')
  press(within(form).getByRole('button', { name: en('read-again') }))
  await engineGroup(form)
  expect(
    within(form).queryByText(en('engines-unread')),
    'the line is gone',
  ).toBeNull()
  expect(boxIn(form).value, 'the Name is kept').toBe('edge-box')
})

// ── 98.3 The Engine choice ─────────────────────────────────────────────

test('98 98.3: the Engine choice sits after Name and before Start from', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const group = await engineGroup(form)
  const name = boxIn(form)
  const start = within(form).getByRole('radio', {
    name: en('server-source-defaults'),
  })
  expect(
    name.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after Name',
  ).toBeTruthy()
  expect(
    group.compareDocumentPosition(start) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before Start from',
  ).toBeTruthy()
})

test('98 98.3: the radios share one native group name, so the choice is one Tab stop', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const radios = engineRadios(await engineGroup(await openForm(main)))
  expect(radios[0]!.name, 'the group has a name').not.toBe('')
  expect(
    new Set(radios.map((r) => r.name)).size,
    'one name for every radio',
  ).toBe(1)
})

// ── 98.4 The choice drives the form ────────────────────────────────────

test('98 98.4: choosing Strata clears the copy choice of Start from', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  const copy = within(form).getByRole('radio', {
    name: en('server-source-copy'),
  }) as HTMLInputElement
  press(copy)
  expect(copy.checked, 'the copy choice is on').toBe(true)
  press(radios[1]!)
  expect(copy.checked, 'the copy choice is cleared').toBe(false)
})

test('98 98.4: the copy select lists only the chosen engine’s server profiles', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  press(within(form).getByRole('radio', { name: en('server-source-copy') }))
  const select = await within(form).findByRole('combobox', {
    name: en('server-profile-copy-from'),
  })
  const offered = () =>
    [...(select as HTMLSelectElement).options]
      .map((o) => o.textContent ?? '')
      .filter((t) => t !== en('server-profile-copy-choose'))
  await waitFor(() => expect(offered()).toEqual(['Default']))
  press(radios[1]!)
  await waitFor(() => expect(offered()).toEqual(['Edge']))
})

test('98 98.4: changing the engine keeps the typed Name and leaves the focus on the radio', async () => {
  const { main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  type(boxIn(form), 'edge-box')
  press(radios[1]!)
  expect(document.activeElement, 'the focus stays on the radio').toBe(radios[1])
  expect(boxIn(form).value, 'the Name is kept').toBe('edge-box')
})

test('98 98.4: a Strata server profile create sends the engine and the name', async () => {
  const { bff, main } = await loaded({ engines: ENGINES_TWO })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  type(boxIn(form), 'edge-box')
  press(radios[1]!)
  press(within(form).getByRole('button', { name: en('create-button') }))
  await waitFor(() => expect(postsTo(bff)).toHaveLength(1))
  expect(postsTo(bff)[0]!.body, 'the body names the engine').toEqual({
    engine: 'strata',
    name: 'edge-box',
  })
})

test('98 98.4: a create refused as unknown-engine shows the engine’s text in the form', async () => {
  const { main } = await loaded({
    engines: ENGINES_TWO,
    serverProfileCreate: () =>
      reply(422, { key: 'unknown-engine', args: ['Strata'], field: 'engine' }),
  })
  const form = await openForm(main)
  const radios = engineRadios(await engineGroup(form))
  type(boxIn(form), 'edge-box')
  press(radios[1]!)
  press(within(form).getByRole('button', { name: en('create-button') }))
  await within(form).findByText(en('api-unknown-engine', 'Strata'))
})

test('98 98.1: an engine id with no name in the strings file shows the id', async () => {
  const { main } = await loaded({
    engines: [
      ENGINE_LLAMA,
      { id: 'vllm', name: 'vLLM from the API', version: '1', backends: [] },
    ],
  })
  const radios = engineRadios(await engineGroup(await openForm(main)))
  expect(radios.map(labelOf), 'the id, not the API name').toEqual([
    'llama.cpp',
    'vllm',
  ])
})
