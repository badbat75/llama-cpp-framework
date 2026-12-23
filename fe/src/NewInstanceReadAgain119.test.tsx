// Brief 119 (fe/briefs/119-new-instance-read-again.md), NR119.1 to NR119.6.
// Names: `119 NR119.n:`. The New instance form's Instance profile field offers a
// Read again after a failed pool read (not for a 401, not for a revoked session);
// the focus stays in the form; the failure paragraph is a status, always mounted.
// The layout (the button 40 px, under the words, no sideways scroll) is the UX
// state `instances-new-pool-down`'s probe `read-again-in-field`.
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
import {
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

const RUNNING: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'active',
  port: 8080,
  serverProfile: 'default',
  removable: false,
}
const POOL: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8080, tags: [], instance: null },
]
const IPOOL: InstanceProfile[] = [
  { id: 'lab', name: 'Lab profile', server: 'default', models: [], usedBy: [] },
]
const GOOD = () => reply(200, { rows: IPOOL })
const DOWN = () => reply(503, { key: 'client-unavailable', args: [] })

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

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

type Answer = () => Response | Promise<Response>

/** The Overview with the pool answering `answers` in turn (the last one repeats). */
async function opened(...answers: Answer[]) {
  let n = 0
  const bff = fakeBff({
    serverProfiles: POOL,
    instances: [RUNNING],
    instanceProfiles: () => answers[Math.min(n++, answers.length - 1)]!(),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('list')
  const plus = [...main.querySelectorAll<HTMLElement>('.ot-add')][0]!
  press(plus)
  const form = await within(main).findByRole('form', {
    name: en('instances-new-title'),
  })
  return { bff, main, form }
}

const reads = (bff: { calls: { method: string; path: string }[] }) =>
  bff.calls.filter(
    (c) => c.method === 'GET' && c.path === '/api/profiles/instance',
  )

const readAgain = (form: HTMLElement) =>
  within(form).queryByRole('button', { name: en('read-again') })

const status = (form: HTMLElement) =>
  form.querySelector<HTMLElement>('[role="status"]')

// ── NR119.1: when it shows ──────────────────────────────────────────────

test.each([
  ['a 503', () => DOWN(), en('api-client-unavailable')],
  [
    'a 502',
    () => reply(502, { key: 'request-failed', args: [] }),
    en('instance-profiles-failed'),
  ],
  [
    'a malformed body',
    () => reply(200, { rows: 'x' }),
    en('instance-profiles-failed'),
  ],
  [
    'a send failure',
    () => Promise.reject(new TypeError('failed to fetch')),
    en('instance-profiles-failed'),
  ],
  [
    'rows with no name to show (28 V2c.3)',
    () =>
      reply(200, {
        rows: [{ id: 'a1b2c3d4', name: null, server: 'default', models: [] }],
      }),
    en('instance-profiles-failed'),
  ],
])(
  '119 NR119.1: %s shows the words and a Read again after them, in the field',
  async (_name, answer, words) => {
    const { form } = await opened(answer as Answer)
    await within(form).findByText(words)
    const button = await within(form).findByRole('button', {
      name: en('read-again'),
    })
    expect(button.classList.contains('secondary')).toBe(true)
    expect(button.getAttribute('type')).toBe('button')
    const para = within(form).getByText(words)
    expect(
      para.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING,
      'the button follows the words',
    ).toBeTruthy()
    expect(para.parentElement, 'in the same field').toBe(button.parentElement)
  },
)

test('119 NR119.1: a 401 shows Sign in and no Read again', async () => {
  const { form } = await opened(() =>
    reply(401, { key: 'session-required', args: [] }),
  )
  await within(form).findByRole('button', { name: en('session-sign-in') })
  expect(readAgain(form)).toBeNull()
})

test('119 NR119.1: a revoked session shows its words alone, no Read again and no Sign in', async () => {
  const { form } = await opened(() =>
    reply(403, { key: 'session-not-administrator', args: [] }),
  )
  await within(form).findByText(en('session-revoked'))
  expect(readAgain(form)).toBeNull()
  expect(
    within(form).queryByRole('button', { name: en('session-sign-in') }),
  ).toBeNull()
})

// ── NR119.2: the press ──────────────────────────────────────────────────

test('119 NR119.2: the press sends one GET, keeps the focus on the button, which is aria-disabled while it runs, and a second press sends nothing; the Name typed is kept', async () => {
  const gate = deferred()
  const { bff, form } = await opened(DOWN, () => gate.promise)
  await within(form).findByRole('button', { name: en('read-again') })
  const name = within(form).getByRole('textbox', {
    name: en('profile-name-label'),
  }) as HTMLInputElement
  fireEvent.change(name, { target: { value: 'My box' } })
  expect(reads(bff)).toHaveLength(1)
  const button = readAgain(form)!
  press(button)
  await waitFor(() => expect(reads(bff)).toHaveLength(2))
  expect(button.getAttribute('aria-disabled')).toBe('true')
  expect(document.activeElement).toBe(button)
  press(button)
  await new Promise((r) => setTimeout(r, 20))
  expect(reads(bff), 'a second press sends nothing').toHaveLength(2)
  expect(name.value, 'the Name is kept').toBe('My box')
  gate.resolve(GOOD())
})

// ── NR119.3: the answer ─────────────────────────────────────────────────

test('119 NR119.3: a success shows the select, moves the focus to it and Create can act', async () => {
  const { form } = await opened(DOWN, GOOD)
  press(await within(form).findByRole('button', { name: en('read-again') }))
  const select = await within(form).findByRole('combobox', {
    name: en('instance-new-instance-profile'),
  })
  await waitFor(() => expect(document.activeElement).toBe(select))
  expect(readAgain(form)).toBeNull()
  expect(
    within(form)
      .getByRole('button', { name: en('create-button') })
      .getAttribute('aria-disabled'),
  ).not.toBe('true')
})

test('119 NR119.3: a second failure shows the new words, the button active again with the focus still on it', async () => {
  const { form } = await opened(DOWN, () =>
    reply(502, { key: 'request-failed', args: [] }),
  )
  const button = await within(form).findByRole('button', {
    name: en('read-again'),
  })
  press(button)
  await within(form).findByText(en('instance-profiles-failed'))
  const again = readAgain(form)!
  expect(again.getAttribute('aria-disabled')).not.toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(again))
})

test('119 NR119.3: a 401 on the Read again shows Sign in with the focus on it, and no Read again', async () => {
  const { form } = await opened(DOWN, () =>
    reply(401, { key: 'session-required', args: [] }),
  )
  press(await within(form).findByRole('button', { name: en('read-again') }))
  const signIn = await within(form).findByRole('button', {
    name: en('session-sign-in'),
  })
  await waitFor(() => expect(document.activeElement).toBe(signIn))
  expect(readAgain(form)).toBeNull()
})

test('119 NR119.3: a revoked answer to the Read again leaves its words with the focus on their paragraph', async () => {
  const { form } = await opened(DOWN, () =>
    reply(403, { key: 'session-not-administrator', args: [] }),
  )
  press(await within(form).findByRole('button', { name: en('read-again') }))
  const words = await within(form).findByText(en('session-revoked'))
  expect(readAgain(form)).toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(words))
  expect(words.getAttribute('tabindex')).toBe('-1')
})

// ── NR119.4: what a screen reader hears ─────────────────────────────────

test('119 NR119.4: the failure words are a role="status" paragraph, the loading words show in it while the read runs, then the answer’s words', async () => {
  const gate = deferred()
  const { form } = await opened(DOWN, () => gate.promise)
  const words = await within(form).findByText(en('api-client-unavailable'))
  expect(words.getAttribute('role')).toBe('status')
  press(readAgain(form)!)
  await waitFor(() =>
    expect(status(form)?.textContent).toBe(en('instance-new-loading')),
  )
  expect(status(form), 'the same node').toBe(words)
  gate.resolve(reply(502, { key: 'request-failed', args: [] }))
  await waitFor(() =>
    expect(status(form)?.textContent).toBe(en('instance-profiles-failed')),
  )
  expect(status(form)).toBe(words)
})

// ── NR119.6: the loading words ──────────────────────────────────────────

test('119 NR119.6: instance-new-loading reads "Loading the instance profiles…" in the strings file and in the form while the pool is read', async () => {
  const strings = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(strings['instance-new-loading']).toBe('Loading the instance profiles…')
  const gate = deferred()
  const { form } = await opened(() => gate.promise)
  expect(status(form)?.textContent).toBe('Loading the instance profiles…')
  gate.resolve(GOOD())
})

// ── NR119.3 and the focus through every change of branch (review D1) ───────

const UNNAMED = () =>
  reply(200, {
    rows: [{ id: 'a1b2c3d4', name: null, server: 'default', models: [] }],
  })

/** Opens on `first`, presses Read again, and returns once the press has been sent. */
async function pressedOn(first: Answer, second: Answer) {
  const o = await opened(first, second)
  const button = await within(o.form).findByRole('button', {
    name: en('read-again'),
  })
  press(button)
  await waitFor(() => expect(reads(o.bff)).toHaveLength(2))
  return o
}

test('119 NR119.3 (D1): a failed read answered by profiles with no name (unreadable) keeps the focus on a Read again', async () => {
  const { form } = await pressedOn(DOWN, UNNAMED)
  await within(form).findByText(en('instance-profiles-failed'))
  const again = readAgain(form)
  expect(again, 'the Read again is offered').not.toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(again))
})

test('119 NR119.3 (D1): an unreadable pool answered by a 503 keeps the focus on a Read again', async () => {
  const { form } = await pressedOn(UNNAMED, DOWN)
  await within(form).findByText(en('api-client-unavailable'))
  const again = readAgain(form)
  expect(again, 'the Read again is offered').not.toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(again))
})

test('119 NR119.3 (D1): an unreadable pool still unreadable after the press keeps the focus on the button', async () => {
  const { form } = await pressedOn(UNNAMED, UNNAMED)
  await waitFor(() =>
    expect(readAgain(form)?.getAttribute('aria-disabled')).not.toBe('true'),
  )
  expect(document.activeElement).toBe(readAgain(form))
})

test('119 NR119.3 (D1): a press answered with an empty pool puts the focus on the create-first words', async () => {
  const { form } = await pressedOn(DOWN, () => reply(200, { rows: [] }))
  const words = await within(form).findByText(
    en('instance-new-no-instance-profile'),
  )
  expect(readAgain(form)).toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(words))
})
