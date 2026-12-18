// Brief 112 (fe/briefs/112-small-advice.md) part A, SA112.1 to SA112.3: the
// open add form ends with a .save-actions row in every branch but the prepare
// card's; the branches without Add hold one Cancel that does what Escape does.
// Names: `112 SA112.n:`. Branches read the page's own fixtures (see
// InstanceProfiles82.test.tsx): add-none an empty pool, names-failed an
// only-unnamed pool, loading a held pool read, read-failed a 401 and a 500.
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
import { instanceProfileHref } from './route.ts'
import {
  deferred,
  en,
  fakeBff,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = '8af019de'
const LISTED = '1ffa699d'
const UNLISTED = '2f6a90c4'
const UNNAMED = '5b0a73d9'
const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { p1: 'A' },
  model: { [LISTED]: 'Qwen4', [UNLISTED]: 'Gemma3', m1: 'M1' },
}
const POOL: InstanceProfile[] = [
  { id: 'p1', server: 'default', models: ['m1'], usedBy: [] },
]

function poolRow(id: string): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: id === LISTED ? [PROFILE] : [],
    model: `/m/${id}.gguf`,
  }
}

function doc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [{ id: LISTED, keys: 0 }],
    usedBy: [],
    revision: 'r1',
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    modelProfiles: [poolRow(LISTED), poolRow(UNLISTED)],
    profileNames: NAMES,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await waitFor(() => expect(document.title).toBe(en('page-title', PROFILE)))
  await quiet(bff)
  return { bff, main }
}

async function openForm(main: HTMLElement) {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const section = (h2.closest('section') ?? h2.parentElement) as HTMLElement
  const plus = within(section).getByRole('button', {
    name: en('instance-profile-models-add'),
  })
  press(plus)
  const form = await within(section).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  return { section, plus, form }
}

function tabbables(root: HTMLElement): HTMLElement[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      el.closest('[hidden]') === null,
  )
}

const CANCEL = () => en('confirm-cancel')

type Branch = {
  name: string
  options: () => BffOptions
  /** Resolves the held read, if any. */
  settle?: () => void
  wait: (form: HTMLElement) => Promise<unknown>
  /** The names of the tab stops of the form, in order (SA112.3). */
  tabs: string[]
  /** The buttons of the .save-actions row, in order (113 RA113.6). */
  row: string[]
}

function branches(): Branch[] {
  const gate = deferred()
  return [
    {
      name: 'add-none',
      options: () => ({ modelProfiles: [] }),
      wait: (f) => within(f).findByText(en('instance-profile-models-add-none')),
      tabs: [en('nav-model-profiles'), CANCEL()],
      row: [CANCEL()],
    },
    {
      name: 'names-failed',
      options: () => ({ modelProfiles: [poolRow(UNNAMED)] }),
      wait: (f) => within(f).findByText(en('names-failed')),
      tabs: [en('read-again'), CANCEL()],
      row: [en('read-again'), CANCEL()],
    },
    {
      name: 'loading',
      options: () => ({ modelProfiles: () => gate.promise }),
      settle: () => gate.resolve(reply(200, [])),
      wait: (f) => within(f).findByText(en('instance-models-loading')),
      tabs: [CANCEL()],
      row: [CANCEL()],
    },
    {
      name: 'read failed, session ended',
      options: () => ({
        modelProfiles: () => reply(401, { key: 'session-required', args: [] }),
      }),
      wait: (f) => within(f).findByText(en('session-ended-retry')),
      tabs: [en('session-sign-in'), CANCEL()],
      row: [en('session-sign-in'), CANCEL()],
    },
    {
      name: 'read failed, other',
      options: () => ({
        modelProfiles: () => reply(500, { key: 'request-failed', args: [] }),
      }),
      wait: (f) =>
        within(f).findByText('The model profiles could not be read.'),
      tabs: [CANCEL()],
      row: [CANCEL()],
    },
  ]
}

branches().forEach((first, i) => {
  const b0 = first
  test(`112 SA112.1: the ${b0.name} branch ends the form with a .save-actions row holding one Cancel (type button, secondary), no Add`, async () => {
    const b = branches()[i]!
    const { main } = await loaded(b.options())
    const { form } = await openForm(main)
    await b.wait(form)
    const row = form.querySelector('.save-actions')
    expect(row, 'a .save-actions row').not.toBeNull()
    expect(form.lastElementChild, 'the row is the last element child').toBe(row)
    const buttons = Array.from(row!.querySelectorAll('button'))
    // 113 RA113.6: the branch's own button joins the row, before Cancel.
    expect(buttons.map((x) => x.textContent)).toEqual(b.row)
    const cancel = buttons[buttons.length - 1]!
    expect(cancel.getAttribute('type')).toBe('button')
    expect(cancel.classList.contains('secondary')).toBe(true)
    expect(cancel.disabled).toBe(false)
    for (const own of buttons.slice(0, -1))
      expect(
        own.classList.contains('secondary'),
        'own button keeps secondary',
      ).toBe(true)
    expect(
      within(form).queryByRole('button', {
        name: en('instance-profile-models-add-button'),
      }),
    ).toBeNull()
    b.settle?.()
  })

  test(`112 SA112.2: Cancel in the ${b0.name} branch closes the form, focuses the section's +, and sends nothing`, async () => {
    const b = branches()[i]!
    const { bff, main } = await loaded(b.options())
    const { plus, section, form } = await openForm(main)
    await b.wait(form)
    const n = bff.calls.length
    press(within(form).getByRole('button', { name: CANCEL() }))
    await waitFor(() =>
      expect(
        within(section).queryByRole('form', {
          name: en('instance-profile-models-add-title'),
        }),
      ).toBeNull(),
    )
    expect(document.activeElement, 'the focus goes to the +').toBe(plus)
    b.settle?.()
    await new Promise((r) => setTimeout(r, 0))
    const sent = bff.calls.slice(n).filter((c) => c.method !== 'GET')
    expect(sent, 'no POST, PUT or DELETE').toEqual([])
    expect(
      within(section).queryByRole('form', {
        name: en('instance-profile-models-add-title'),
      }),
      'a pool answer after the close changes nothing visible',
    ).toBeNull()
  })

  test(`112 SA112.2 (guard): Escape in the ${b0.name} branch still closes the form`, async () => {
    const b = branches()[i]!
    const { main } = await loaded(b.options())
    const { section, form } = await openForm(main)
    await b.wait(form)
    fireEvent.keyDown(form, { key: 'Escape' })
    await waitFor(() =>
      expect(
        within(section).queryByRole('form', {
          name: en('instance-profile-models-add-title'),
        }),
      ).toBeNull(),
    )
    b.settle?.()
  })

  test(`112 SA112.3: the tab order of the ${b0.name} branch is ${b0.tabs.join(', then ')}`, async () => {
    const b = branches()[i]!
    const { main } = await loaded(b.options())
    const { form } = await openForm(main)
    await b.wait(form)
    const names = tabbables(form).map(
      (el) => (el.textContent ?? '').trim() || el.getAttribute('aria-label'),
    )
    expect(names).toEqual(b.tabs)
    b.settle?.()
  })
})

test('112 SA112.1: the select branch keeps its row, Add then Cancel', async () => {
  const { main } = await loaded()
  const { form } = await openForm(main)
  await within(form).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })
  const row = form.querySelector('.save-actions')
  expect(form.lastElementChild).toBe(row)
  expect(
    Array.from(row!.querySelectorAll('button')).map((x) => x.textContent),
  ).toEqual([en('instance-profile-models-add-button'), CANCEL()])
})
