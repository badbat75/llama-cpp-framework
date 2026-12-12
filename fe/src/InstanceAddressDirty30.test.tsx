// Brief 30 (fe/briefs/30-not-converged.md), slice N1, criteria 30 N1.6 to
// N1.9: the instance page's address form reports its unsaved changes. The page
// is dirty while the Bind choice, the Port or the Dynamic box differs from the
// saved one (66c BI.2; the Host field it replaced is gone), or while its tags
// are (the tags' own pill is 16 17a.10). The page asks before it
// leaves: the browser's `beforeunload` (read through `asksBrowser`) and the
// app's discard dialog. The whole app renders at `#/instances/<id>` against a
// fake bff (mocked fetch).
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
  deferred,
  en,
  fakeBff,
  INTERFACES,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InterfaceRow,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const ID = 'c0ffee12'
const ADDRESS = `/api/instances/${ID}/address`

const ITEM: Instance = {
  id: ID,
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8580,
  label: 'Edge',
  // 66c: the record's choice (Only localhost) and its fixed port; no earlier
  // host, so no legacy Notice (BI.10).
  hostname: null,
  bind: 'localhost',
  dynamicPort: false,
  urls: ['http://127.0.0.1:8580/'],
  tags: [],
  instanceTags: [],
  boot: null,
  serverProfile: null,
  instanceProfile: null,
  removable: false,
}

/** The loopback interface and eno1 holding only a private address: ticking
 * eno1 is a choice with no public address (no ask on Save, BI.8). */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

const address = section(en('instance-address-title'))

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

/** Asks the browser whether leaving the page would be held. */
function asksBrowser(): boolean {
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  return e.defaultPrevented
}

/** The instance page, with its address section read. */
async function page(item: Instance, options: BffOptions = {}) {
  startAt(`#/instances/${ID}`)
  const bff = fakeBff({
    instances: [item],
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await address.findByRole('group', { name: en('bind-legend') })
  await address.findByRole('checkbox', { name: 'eno1' })
  const port = () =>
    within(
      address.getByRole('group', { name: en('instance-address-port') }),
    ).getByRole('textbox') as HTMLInputElement
  return {
    bff,
    main,
    // The Bind choice: its two modes and the eno1 box, found when used.
    all: () => address.getByRole('radio', { name: en('bind-all') }),
    only: () =>
      address.getByRole('radio', { name: en('bind-some') }) as HTMLInputElement,
    eno1: () =>
      address.getByRole('checkbox', { name: 'eno1' }) as HTMLInputElement,
    port,
    save: () =>
      address.getByRole('button', { name: en('instance-address-save') }),
  }
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The Overview link of the main navigation. */
function overviewLink(): HTMLElement {
  return within(
    screen.getByRole('navigation', { name: en('nav-label') }),
  ).getByRole('link', { name: en('nav-overview') })
}

// ── 30 N1.6: the form is dirty while the trimmed values differ ─────────────

test('30 N1.6: an address form that holds the saved values is clean, and the page asks nothing', async () => {
  await page(ITEM)
  expect(asksBrowser(), 'the browser is not asked').toBe(false)
})

test('30 N1.6: a Bind choice that differs from the saved one makes the page dirty', async () => {
  const { all } = await page(ITEM)
  fireEvent.click(all())
  expect(asksBrowser(), 'the browser is asked').toBe(true)
})

test('30 N1.6: a port with spaces around the saved one is clean: the comparison is of the trimmed text', async () => {
  const { port } = await page(ITEM)
  type(port(), '  8580 ')
  expect(asksBrowser()).toBe(false)
})

test('30 N1.6 (66c BI.2): the Dynamic box alone changed makes the page dirty, and ticked back it is clean', async () => {
  const { port } = await page({ ...ITEM, dynamicPort: true })
  const box = address.getByRole('checkbox', {
    name: en('instance-port-dynamic'),
  })
  expect((box as HTMLInputElement).checked, 'Dynamic from the record').toBe(
    true,
  )
  fireEvent.click(box)
  expect(port().disabled, 'the input is enabled').toBe(false)
  expect(asksBrowser(), 'Dynamic alone is a change').toBe(true)
  fireEvent.click(box)
  expect(asksBrowser(), 'ticked back').toBe(false)
})

test('30 N1.6: a port that is not a number is dirty too, not clean', async () => {
  const { port } = await page(ITEM)
  type(port(), '8580x')
  expect(asksBrowser()).toBe(true)
})

test("30 N1.6: a port typed as 08080 against the record's 8080 is clean after the save", async () => {
  const { bff, port, save } = await page(
    { ...ITEM, port: 8080 },
    {
      instanceAddress: () => reply(200, { running: [], notConverged: [] }),
    },
  )
  type(port(), '08080')
  fireEvent.click(save())
  await waitFor(() => expect(bff.to('PUT', ADDRESS)).toHaveLength(1))
  await waitFor(() => expect(asksBrowser(), 'clean after the save').toBe(false))
})

test('30 N1.6: a port that differs is dirty, and typed back to the saved one it is clean', async () => {
  const { port } = await page(ITEM)
  type(port(), '9100')
  expect(asksBrowser(), 'dirty').toBe(true)
  type(port(), '8580')
  expect(asksBrowser(), 'typed back').toBe(false)
})

test('30 N1.6: a record with no port: the empty field is clean, and a changed choice is dirty', async () => {
  const { all, port } = await page({ ...ITEM, port: 0 })
  expect(port().value, 'the port field').toBe('')
  expect(asksBrowser(), 'clean as it opens').toBe(false)
  fireEvent.click(all())
  expect(asksBrowser(), 'dirty').toBe(true)
})

test("30 N1.6 (as 30 N3.7 amends it): a changed record is the saved value: a clean form takes the record's new values by itself, and is dirty at the old ones", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, eno1, port, main } = await page(ITEM)
  bff.setInstances([
    {
      ...ITEM,
      bind: 'localhost, eno1',
      port: 9100,
      urls: ['http://127.0.0.1:9100/'],
    },
  ])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  await within(main).findByRole('link', { name: 'http://127.0.0.1:9100/' })
  expect(eno1().checked, 'the choice takes the new record').toBe(true)
  expect(port().value, 'the port takes the new record').toBe('9100')
  expect(asksBrowser(), 'clean at the new record').toBe(false)
  fireEvent.click(eno1())
  type(port(), '8580')
  expect(asksBrowser(), 'dirty at the old values').toBe(true)
})

// ── 30 N3.7: a dirty form keeps what was typed, and is compared with the record

test('30 N3.7: an untouched port of a dirty form keeps the value shown, and the page is dirty against the new record', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, eno1, port, main } = await page(ITEM)
  fireEvent.click(eno1())
  bff.setInstances([{ ...ITEM, port: 9100, urls: ['http://127.0.0.1:9100/'] }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  await within(main).findByRole('link', { name: 'http://127.0.0.1:9100/' })
  expect(port().value, 'the untouched port keeps the value shown').toBe('8580')
  expect(asksBrowser(), 'dirty against the new record').toBe(true)
  fireEvent.click(eno1())
  type(port(), '9100')
  expect(asksBrowser(), 'clean at the new record').toBe(false)
})

test('30 N3.7: a dirty form keeps the typed choice when a later read brings another record, and is compared with that record', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, all, only, eno1, port, main } = await page(ITEM)
  fireEvent.click(eno1())
  bff.setInstances([
    {
      ...ITEM,
      bind: 'all',
      port: 9100,
      urls: [],
    },
  ])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  // `all` is the page's own host name (BI.11).
  await within(main).findByRole('link', { name: 'http://localhost:9100/' })
  expect(only().checked, 'the typed mode is kept').toBe(true)
  expect(eno1().checked, 'the typed tick is kept').toBe(true)
  expect(asksBrowser(), 'dirty against the new record').toBe(true)
  fireEvent.click(all())
  type(port(), '9100')
  expect(asksBrowser(), 'clean at the new record').toBe(false)
})

test('30 N3.7: a read that brings the same record changes nothing: the typed choice stays and the form stays dirty', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, eno1 } = await page(ITEM)
  fireEvent.click(eno1())
  bff.setInstances([{ ...ITEM }])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
  expect(eno1().checked, 'the typed tick is kept').toBe(true)
  expect(asksBrowser(), 'still dirty').toBe(true)
})

test('30 N1.6: leaving with a dirty address asks the app dialog, and the page stays while it is open', async () => {
  const { all } = await page(ITEM)
  fireEvent.click(all())
  fireEvent.click(overviewLink())
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  expect(window.location.hash, 'still there while asked').toBe(
    `#/instances/${ID}`,
  )
})

// ── 30 N1.7: a save that answers 200 makes the written values the saved ones

test('30 N1.7: a 200 makes the written values the saved ones at once, before the list is read again', async () => {
  // The list's second read never answers: the clean state must not wait for it.
  let reads = 0
  const again = deferred()
  const { bff, eno1, port, save } = await page(ITEM, {
    instances: () => {
      reads += 1
      return reads === 1 ? reply(200, [ITEM]) : again.promise
    },
    instanceAddress: () => reply(200, { running: [], notConverged: [] }),
  })
  fireEvent.click(eno1())
  type(port(), '9100')
  expect(asksBrowser(), 'dirty before the save').toBe(true)
  fireEvent.click(save())
  await waitFor(() => expect(bff.to('PUT', ADDRESS)).toHaveLength(1))
  // The leave guard is dropped by a passive effect: wait for it (bounded). The
  // list's second read never answers, so this is a clean state that did not
  // wait for it.
  await waitFor(() => expect(asksBrowser(), 'clean at once').toBe(false))
  expect(eno1().checked, 'the choice stays').toBe(true)
  expect(port().value, 'the port stays').toBe('9100')
})

test('30 N1.7: a refusal that names a field keeps the page dirty', async () => {
  const { port, save } = await page(ITEM, {
    instanceAddress: () =>
      reply(422, { key: 'invalid-port', args: [], field: 'port' }),
  })
  type(port(), '9100')
  fireEvent.click(save())
  await screen.findAllByText(en('field-error-port'))
  expect(asksBrowser(), 'still dirty').toBe(true)
})

test('30 N1.7: a failure that is not a field keeps the page dirty', async () => {
  const { eno1, save } = await page(ITEM, {
    instanceAddress: () => reply(503, { key: 'client-unavailable' }),
  })
  fireEvent.click(eno1())
  fireEvent.click(save())
  await screen.findByText(en('api-client-unavailable'))
  expect(asksBrowser(), 'still dirty').toBe(true)
})

test('30 N1.7: an edit typed while the save runs stays, and the page is dirty for it', async () => {
  const write = deferred()
  const { bff, eno1, port, save } = await page(ITEM, {
    instanceAddress: () => write.promise,
  })
  fireEvent.click(eno1())
  type(port(), '9100')
  fireEvent.click(save())
  await waitFor(() => expect(bff.to('PUT', ADDRESS)).toHaveLength(1))
  type(port(), '9200')
  write.resolve(reply(200, { running: [], notConverged: [] }))
  await screen.findByText(/^Saved: it listens on/)
  expect(port().value, 'the edit typed during the save').toBe('9200')
  expect(asksBrowser(), 'dirty for it').toBe(true)
})

// ── 30 N1.8: the tags and the address make the page dirty together ─────────

/** Opens the tags pill and types `text` in its box: the tags are dirty. */
function typeTag(main: HTMLElement, text: string) {
  fireEvent.click(
    within(main).getByRole('button', { name: en('instance-tag-add') }),
  )
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('instance-tag-new') }),
    { target: { value: text } },
  )
}

/** Empties the tags box: the tags are clean again. */
function clearTag(main: HTMLElement) {
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('instance-tag-new') }),
    { target: { value: '' } },
  )
}

test('30 N1.8: cleaning the address keeps the page dirty for the tags, and cleaning the tags then leaves it clean', async () => {
  const { main, all, only } = await page(ITEM)
  typeTag(main, 'fast')
  fireEvent.click(all())
  fireEvent.click(only())
  expect(asksBrowser(), 'the tags are still dirty').toBe(true)
  clearTag(main)
  expect(asksBrowser(), 'both clean').toBe(false)
})

test('30 N1.8: cleaning the tags keeps the page dirty for the address, and cleaning the address then leaves it clean', async () => {
  const { main, all, only } = await page(ITEM)
  fireEvent.click(all())
  typeTag(main, 'fast')
  clearTag(main)
  expect(asksBrowser(), 'the address is still dirty').toBe(true)
  fireEvent.click(only())
  expect(asksBrowser(), 'both clean').toBe(false)
})

// ── 30 N1.9: Keep editing keeps the values and the focus; Discard leaves ───

test('30 N1.9: Keep editing leaves the typed values and gives the focus back to the link that asked', async () => {
  const { eno1 } = await page(ITEM)
  fireEvent.click(eno1())
  const link = overviewLink()
  link.focus()
  fireEvent.click(link)
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(within(d).getByRole('button', { name: en('discard-keep') }))
  await waitFor(() =>
    expect(
      screen.queryByRole('dialog', { name: en('discard-title') }),
    ).toBeNull(),
  )
  expect(window.location.hash, 'still on the page').toBe(`#/instances/${ID}`)
  expect(eno1().checked, 'the typed tick is kept').toBe(true)
  expect(document.activeElement, 'the focus is back on the link').toBe(link)
})

test('30 N1.9: Discard changes leaves the page', async () => {
  const { all } = await page(ITEM)
  fireEvent.click(all())
  fireEvent.click(overviewLink())
  const d = await screen.findByRole('dialog', { name: en('discard-title') })
  fireEvent.click(
    within(d).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() => expect(window.location.hash).toBe('#/'))
})
