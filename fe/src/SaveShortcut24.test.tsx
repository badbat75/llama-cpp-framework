// Brief 24 (fe/briefs/24-ux-audit.md, 23 A8.1): on every page with the Save
// bar (the model profile page, the entry page, the server profile page) Ctrl+S
// (Cmd+S on macOS) presses Save changes when the form is dirty, does nothing
// otherwise, and never opens the browser's save dialog (the keydown is always
// prevented there); the Save button names it in its description
// (`save-shortcut`) and carries `aria-keyshortcuts="Control+S Meta+S"`. The
// pages are driven by one table of how each opens, edits and saves.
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
import { instanceProfileModelHref } from './route.ts'
import {
  DEVICES,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  reply,
  serverDoc,
  serverProfileDoc,
  quiet,
  startAt,
} from './test/bff.ts'

const MODEL = 'Qwen3-27B'
const PROFILE = 'office'
const SERVER = 'office-server'

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

type Page = {
  label: string
  open: (save?: () => Response | Promise<Response>) => Promise<{
    bff: ReturnType<typeof fakeBff>
    main: HTMLElement
  }>
  /** Makes the form dirty and returns the field that took the edit. */
  edit: (main: HTMLElement) => HTMLElement
}

const PAGES: Page[] = [
  {
    label: 'model profile page',
    open: async (save) => {
      startAt(`#/profiles/model/${MODEL}`)
      const bff = fakeBff({
        modelProfile: () =>
          reply(200, modelProfileDoc({ 'top-k': '20' }, { revision: 'r1' })),
        modelProfileSave: save === undefined ? undefined : () => save(),
      })
      render(<App />)
      const main = screen.getByRole('main')
      await within(main).findByRole('textbox', { name: 'Top-K' })
      return { bff, main }
    },
    edit: (main) => {
      const field = within(main).getByRole('textbox', { name: 'Top-K' })
      fireEvent.change(field, { target: { value: '7' } })
      return field
    },
  },
  {
    label: 'entry page',
    open: async (save) => {
      startAt(instanceProfileModelHref(PROFILE, MODEL))
      const bff = fakeBff({
        devices: DEVICES,
        instanceProfiles: [
          { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
        ],
        instanceProfile: () =>
          reply(200, {
            id: PROFILE,
            server: SERVER,
            models: [{ id: MODEL, keys: 10 }],
            usedBy: ['default'],
            revision: 'r1',
          }),
        instanceProfileModelEntry: () =>
          reply(
            200,
            instanceProfileModelEntryDoc(
              { device: 'CUDA0,ROCm0', 'tensor-split': '3/1' },
              { profile: PROFILE, server: SERVER },
            ),
          ),
        instanceProfileModelSave: save === undefined ? undefined : () => save(),
        modelProfile: () =>
          reply(200, modelProfileDoc({}, { enabled: undefined })),
        serverProfile: () =>
          reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
        serverProfiles: [{ id: SERVER, tags: [], port: 8081 }],
      })
      render(<App />)
      const main = screen.getByRole('main')
      await waitFor(() =>
        expect(
          main.querySelector('#model-profile-gpu-weight-CUDA0'),
        ).not.toBeNull(),
      )
      return { bff, main }
    },
    edit: (main) => {
      const field = main.querySelector<HTMLInputElement>(
        '#model-profile-gpu-weight-CUDA0',
      )!
      fireEvent.change(field, { target: { value: '5' } })
      return field
    },
  },
  {
    label: 'server profile page',
    open: async (save) => {
      startAt('#/profiles/server/default')
      const bff = fakeBff({
        serverProfile: () => reply(200, serverProfileDoc()),
        serverProfileSave: save === undefined ? undefined : () => save(),
      })
      render(<App />)
      const main = screen.getByRole('main')
      await within(main).findByRole('textbox', { name: 'Batch threads' })
      return { bff, main }
    },
    edit: (main) => {
      const field = within(main).getByRole('textbox', { name: 'Batch threads' })
      fireEvent.change(field, { target: { value: '17' } })
      return field
    },
  },
]

const puts = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter((c) => c.method === 'PUT')

/** Ctrl+S (or Cmd+S) on `target`; false when the browser's default was prevented. */
function chord(target: Element, mod: 'ctrlKey' | 'metaKey' = 'ctrlKey') {
  return fireEvent.keyDown(target, { key: 's', code: 'KeyS', [mod]: true })
}

for (const page of PAGES) {
  test(`23 A8.1, ${page.label}: Ctrl+S with a dirty form presses Save changes once and prevents the browser's save dialog`, async () => {
    const { bff, main } = await page.open()
    page.edit(main)
    const notPrevented = chord(document.body)
    expect(notPrevented, 'the save dialog is prevented').toBe(false)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    void main
  })

  test(`23 A8.1, ${page.label}: Cmd+S does the same`, async () => {
    const { bff, main } = await page.open()
    page.edit(main)
    expect(chord(document.body, 'metaKey')).toBe(false)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
  })

  test(`23 A8.1, ${page.label}: from inside the field being edited Ctrl+S saves too`, async () => {
    const { bff, main } = await page.open()
    const field = page.edit(main)
    field.focus()
    expect(chord(field)).toBe(false)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
  })

  test(`23 A8.1, ${page.label}: with a clean form Ctrl+S sends nothing and still prevents the browser's save dialog`, async () => {
    const { bff } = await page.open()
    // The save bar's passive effect (the keydown listener) settles after the open.
    await act(async () => {})
    expect(chord(document.body), 'the save dialog stays prevented').toBe(false)
    await quiet(bff)
    expect(puts(bff), 'nothing is saved').toHaveLength(0)
  })

  test(`23 A8.1, ${page.label}: while the save runs another Ctrl+S sends no second save`, async () => {
    const gate = deferred()
    const { bff, main } = await page.open(() => gate.promise)
    page.edit(main)
    chord(document.body)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    chord(document.body)
    await quiet(bff)
    expect(puts(bff), 'the second press is ignored').toHaveLength(1)
    gate.resolve(reply(200, { revision: 'r2', running: [], notConverged: [] }))
  })

  test(`23 A8.1, ${page.label}: the bar's Save carries aria-keyshortcuts "Control+S Meta+S" and is described by "Shortcut: Ctrl+S"`, async () => {
    const { main } = await page.open()
    const save = within(main).getByRole('button', { name: en('save-button') })
    expect(save.getAttribute('aria-keyshortcuts')).toBe('Control+S Meta+S')
    const described = (save.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent ?? '')
    expect(described).toContain('Shortcut: Ctrl+S')
  })
}

test('23 A8.1: a page with no Save bar leaves Ctrl+S to the browser', async () => {
  startAt('#/')
  fakeBff()
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('list')
  expect(chord(document.body), 'the Overview does not prevent it').toBe(true)
})

// ── 24 A8 round 2: the reviewer's nits, on the server profile page ──────────

const SERVER_PAGE = PAGES[2]!

test('23 A8.1 (round 2): Ctrl+Shift+S and Ctrl+Alt+S neither save nor get prevented', async () => {
  const { bff, main } = await SERVER_PAGE.open()
  SERVER_PAGE.edit(main)
  for (const extra of [{ shiftKey: true }, { altKey: true }]) {
    const notPrevented = fireEvent.keyDown(document.body, {
      key: 's',
      code: 'KeyS',
      ctrlKey: true,
      ...extra,
    })
    expect(notPrevented, JSON.stringify(extra)).toBe(true)
  }
  await quiet(bff)
  expect(puts(bff), 'nothing is saved').toHaveLength(0)
})

test('23 A8.1 (round 2): with the bar’s Save switched off by a save that runs, Ctrl+S sends nothing more and is still prevented', async () => {
  const gate = deferred()
  const { bff, main } = await SERVER_PAGE.open(() => gate.promise)
  SERVER_PAGE.edit(main)
  chord(document.body)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  // While it runs the bar's Save reads save-saving and is switched off.
  const save = within(main).getByRole('button', { name: en('save-saving') })
  expect(save.getAttribute('aria-disabled'), 'Save is switched off').toBe(
    'true',
  )
  expect(chord(document.body), 'the browser’s dialog stays prevented').toBe(
    false,
  )
  await quiet(bff)
  expect(puts(bff)).toHaveLength(1)
  gate.resolve(reply(200, { revision: 'r2', running: [], notConverged: [] }))
})

test('23 A8.1 (round 2): after leaving the page for one with no Save bar, Ctrl+S is not prevented: the listener is gone', async () => {
  const { main } = await SERVER_PAGE.open()
  // The page's effect installs the listener after the commit: poll for it.
  await waitFor(() =>
    expect(chord(document.body), 'prevented on the Save-bar page').toBe(false),
  )
  window.location.hash = '#/'
  await within(screen.getByRole('main')).findByRole('list')
  // The bar's keydown listener is removed in its passive effect cleanup, which
  // runs a task after the Overview's h1 and list reach the DOM: poll for it.
  await waitFor(() =>
    expect(chord(document.body), 'left to the browser on the Overview').toBe(
      true,
    ),
  )
  void main
})

test('23 A8.1 (round 2): a keydown that repeats does not press Save', async () => {
  const { bff, main } = await SERVER_PAGE.open()
  SERVER_PAGE.edit(main)
  fireEvent.keyDown(document.body, {
    key: 's',
    code: 'KeyS',
    ctrlKey: true,
    repeat: true,
  })
  await quiet(bff)
  expect(puts(bff), 'a held key does not save').toHaveLength(0)
})

test('23 A8.1 (round 2): on a Cyrillic layout (key ы, code KeyS) Ctrl+S saves', async () => {
  const { bff, main } = await SERVER_PAGE.open()
  SERVER_PAGE.edit(main)
  const notPrevented = fireEvent.keyDown(document.body, {
    key: 'ы',
    code: 'KeyS',
    ctrlKey: true,
  })
  expect(notPrevented, 'the dialog is prevented').toBe(false)
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
})

test('23 A8.1 (round 2): a keydown with no key (as an autofill sends) does not throw and does nothing', async () => {
  const { bff, main } = await SERVER_PAGE.open()
  SERVER_PAGE.edit(main)
  const errors: unknown[] = []
  const onError = (e: ErrorEvent) => {
    errors.push(e.error)
    e.preventDefault()
  }
  window.addEventListener('error', onError)
  const event = new KeyboardEvent('keydown', { ctrlKey: true, bubbles: true })
  Object.defineProperty(event, 'key', { value: undefined })
  document.body.dispatchEvent(event)
  await quiet(bff)
  window.removeEventListener('error', onError)
  expect(errors, 'the handler threw nothing').toEqual([])
  expect(puts(bff), 'and saved nothing').toHaveLength(0)
})
