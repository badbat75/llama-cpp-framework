// Brief 72 (fe/briefs/72-bootstrap-interface.md), slice BL6n: the server
// profile page's Bootstrap interface is a radio list of the node's interfaces
// (GET /api/node/interfaces), criteria BI72.1 to BI72.10. BI72.11 (strings) is
// pinned in ServerNcclSocketIfname47.test.tsx; BI72.12 (UX check) has no
// layout in jsdom. New English: server-nccl-ifname-loopback and
// server-nccl-ifname-missing, in EN (test/bff.ts).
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
  isHidden,
  reply,
  serverProfileDoc,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const PUT = ['PUT', '/api/profiles/server/default'] as const
const IFACES = ['GET', '/api/node/interfaces'] as const

beforeEach(() => {
  startAt('#/profiles/server/default')
})

afterEach(async () => {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function loaded(
  name: string | null,
  options: BffOptions = {},
  allreduce: string | null = null,
) {
  const bff = fakeBff({
    serverProfile: () =>
      reply(
        200,
        serverProfileDoc({ CudaAllreduce: allreduce, NcclSocketIfname: name }),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

function group(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('group', { name: 'Bootstrap interface' })
}

function radios(main: HTMLElement): HTMLInputElement[] {
  return within(group(main)!).getAllByRole(
    'radio',
  ) as unknown as HTMLInputElement[]
}

const names = (main: HTMLElement) => radios(main).map((r) => r.value)

function checkedOf(main: HTMLElement): HTMLInputElement[] {
  return radios(main).filter((r) => r.checked)
}

function describedBy(el: HTMLElement): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

/** The rows of BI72.2 have arrived: eno1 is there. */
async function rowsIn(main: HTMLElement) {
  await within(group(main)!).findByRole('radio', { name: 'eno1' })
}

function radio(main: HTMLElement, name: string): HTMLInputElement {
  return within(group(main)!).getByRole('radio', {
    name,
  }) as HTMLInputElement
}

function pickNow(main: HTMLElement, name: string) {
  fireEvent.click(radio(main, name))
}

function dirty(main: HTMLElement) {
  fireEvent.change(
    within(main).getByRole('textbox', { name: 'Batch threads' }),
    { target: { value: '17' } },
  )
}

async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>, n = 1) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(n))
}

function sent(bff: ReturnType<typeof fakeBff>): unknown {
  return (bff.to(...PUT).at(-1)!.body as { values: Record<string, unknown> })
    .values.NcclSocketIfname
}

function sdkToggle(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', {
    name: new RegExp(`^${en('server-sdk')}( \\d+ changed)?$`),
  })
}

const ERR = en('field-error-nccl-ifname')

// ── BI72.1 ──────────────────────────────────────────────────────────────

test('BI72.1: the field is a group named Bootstrap interface holding radios and no textbox, with its hint button', async () => {
  const { main } = await loaded(null)
  expect(group(main)).not.toBeNull()
  expect(radios(main).length).toBeGreaterThan(0)
  expect(
    within(main).queryByRole('textbox', { name: 'Bootstrap interface' }),
  ).toBeNull()
  expect(
    within(main).getByRole('button', {
      name: `${en('field-about')} Bootstrap interface`,
    }),
  ).toBeTruthy()
})

test('BI72.1: hidden at internal and none, with no radio in the Tab order; a document without the key shows no field', async () => {
  for (const choice of ['internal', 'none']) {
    const { main } = await loaded('eno1', {}, choice)
    expect(group(main), choice).toBeNull()
    expect(
      within(main).queryAllByRole('radio', { name: /^(lo|eno1)$/ }),
      `${choice}: no interface radio, so none in the Tab order`,
    ).toEqual([])
    cleanup()
  }
  const doc = serverProfileDoc({ CudaAllreduce: 'nccl' })
  delete (doc.values as Record<string, unknown>).NcclSocketIfname
  fakeBff({ serverProfile: () => reply(200, doc) })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expect(group(main)).toBeNull()
})

// ── BI72.2 ──────────────────────────────────────────────────────────────

test('BI72.2: the rows are lo, eno1, wlan0, each named by the name alone and described by its line', async () => {
  const { main } = await loaded(null)
  await rowsIn(main)
  expect(names(main)).toEqual(['lo', 'eno1', 'wlan0'])
  const lines: Record<string, string> = {
    lo: en('server-nccl-ifname-loopback'),
    eno1: '192.168.50.210, 2001:db8::7 (public)',
    wlan0: 'down; no address now',
  }
  for (const [name, line] of Object.entries(lines)) {
    const r = within(group(main)!).getByRole('radio', { name })
    expect(describedBy(r), name).toBe(line)
  }
  expect(group(main)!.querySelector('ul')?.getAttribute('role')).toBe('list')
})

test('BI72.2: a loopback interface other than lo and a name outside the rule get no row', async () => {
  const { main } = await loaded(null, {
    interfaces: () =>
      reply(200, [
        ...INTERFACES,
        { name: 'lo0', up: true, loopback: true, addresses: [] },
        { name: 'Ethernet 2', up: true, loopback: false, addresses: [] },
        { name: 'abcdefghijklmnop', up: true, loopback: false, addresses: [] },
      ]),
  })
  await rowsIn(main)
  expect(names(main)).toEqual(['lo', 'eno1', 'wlan0'])
})

// ── BI72.3 ──────────────────────────────────────────────────────────────

test('BI72.3: unset and lo check lo, eno1 checks eno1, exactly one radio checked each time', async () => {
  for (const [saved, want] of [
    [null, 'lo'],
    ['lo', 'lo'],
    ['eno1', 'eno1'],
  ] as const) {
    const { main } = await loaded(saved)
    await rowsIn(main)
    expect(
      checkedOf(main).map((r) => r.value),
      String(saved),
    ).toEqual([want])
    cleanup()
  }
})

// ── BI72.4 ──────────────────────────────────────────────────────────────

test('BI72.4: a saved eth9 shows a checked row after wlan0 with the missing note, and a Save after another edit sends eth9', async () => {
  const { main, bff } = await loaded('eth9')
  await rowsIn(main)
  expect(names(main)).toEqual(['lo', 'eno1', 'wlan0', 'eth9'])
  const r = radio(main, 'eth9')
  expect(r.checked).toBe(true)
  expect(checkedOf(main)).toHaveLength(1)
  expect(describedBy(r)).toBe(en('server-nccl-ifname-missing'))
  dirty(main)
  await save(main, bff)
  expect(sent(bff)).toBe('eth9')
})

// ── BI72.5 ──────────────────────────────────────────────────────────────

test('BI72.5: from unset, checking eno1 sends eno1; no request goes out on the check', async () => {
  const { main, bff } = await loaded(null)
  await rowsIn(main)
  const before = bff.calls.length
  pickNow(main, 'eno1')
  await act(async () => {})
  expect(bff.calls.length, 'a check sends nothing').toBe(before)
  await save(main, bff)
  expect(sent(bff)).toBe('eno1')
})

test('BI72.5: from eno1, checking lo sends null', async () => {
  const { main, bff } = await loaded('eno1')
  await rowsIn(main)
  pickNow(main, 'lo')
  await save(main, bff)
  expect(sent(bff)).toBeNull()
})

test('BI72.5: from lo, eno1 then lo is clean (no mark, the SDK count unchanged) and a Save after another edit sends lo', async () => {
  const { main, bff } = await loaded('lo', {}, 'nccl')
  await rowsIn(main)
  pickNow(main, 'eno1')
  fireEvent.click(sdkToggle(main))
  expect(within(main).getByText(en('card-changed', '1'))).toBeTruthy()
  fireEvent.click(sdkToggle(main))
  pickNow(main, 'lo')
  expect(sdkToggle(main).textContent).not.toMatch(/changed/)
  expect(group(main)!.classList.contains('changed'), 'no changed mark').toBe(
    false,
  )
  dirty(main)
  await save(main, bff)
  expect(sent(bff)).toBe('lo')
})

test('BI72.5: from unset, eno1 then lo is clean and a Save after another edit sends null', async () => {
  const { main, bff } = await loaded(null, {}, 'nccl')
  await rowsIn(main)
  pickNow(main, 'eno1')
  pickNow(main, 'lo')
  expect(sdkToggle(main).textContent).not.toMatch(/changed/)
  dirty(main)
  await save(main, bff)
  expect(sent(bff)).toBeNull()
})

// ── BI72.6 ──────────────────────────────────────────────────────────────

test('BI72.6: while the read is pending the lo row and the saved eno1 row show, eno1 checked with no line, then bind-reading; Save sends eno1; the reply brings the rows and eno1 stays checked', async () => {
  const read = deferred()
  const { main, bff } = await loaded('eno1', { interfaces: () => read.promise })
  expect(names(main)).toEqual(['lo', 'eno1'])
  const eno1 = radio(main, 'eno1')
  expect(eno1.checked).toBe(true)
  expect(describedBy(eno1)).toBe('')
  expect(within(main).getByText(en('bind-reading'))).toBeTruthy()
  dirty(main)
  await save(main, bff)
  expect(sent(bff)).toBe('eno1')
  await act(async () => {
    read.resolve(reply(200, INTERFACES))
  })
  await within(group(main)!).findByRole('radio', { name: 'wlan0' })
  expect(names(main)).toEqual(['lo', 'eno1', 'wlan0'])
  expect(radio(main, 'eno1').checked).toBe(true)
  expect(describedBy(radio(main, 'eno1'))).toBe(
    '192.168.50.210, 2001:db8::7 (public)',
  )
})

// ── BI72.7 ──────────────────────────────────────────────────────────────

test('BI72.7: a reply of lo alone shows the lo row then bind-none-found', async () => {
  const { main } = await loaded(null, {
    interfaces: () => reply(200, [INTERFACES[0]]),
  })
  await within(main).findByText(en('bind-none-found'))
  expect(names(main)).toEqual(['lo'])
})

// ── BI72.8 ──────────────────────────────────────────────────────────────

test('BI72.8: a failed read shows bind-read-failed and the read-again button, keeps the saved eno1 checked, Save works; Read again reads again, then the rows and the focus on the checked radio', async () => {
  let n = 0
  const { main, bff } = await loaded('eno1', {
    interfaces: () => {
      n += 1
      return n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, INTERFACES)
    },
  })
  await within(main).findByText(en('bind-read-failed'))
  expect(radio(main, 'eno1').checked).toBe(true)
  const again = within(main).getByRole('button', {
    name: en('bind-read-again'),
  })
  dirty(main)
  await save(main, bff)
  expect(sent(bff)).toBe('eno1')
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(bff.to(...IFACES)).toHaveLength(2))
  await within(group(main)!).findByRole('radio', { name: 'wlan0' })
  await waitFor(() => expect(document.activeElement).toBe(radio(main, 'eno1')))
  expect(within(main).queryByText(en('bind-read-failed'))).toBeNull()
})

test('BI72.8: the page reads the interfaces once at arrival, not on a save nor on moving the AllReduce select', async () => {
  const { main, bff } = await loaded(null, {}, 'nccl')
  await rowsIn(main)
  expect(bff.to(...IFACES)).toHaveLength(1)
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('server-allreduce') }),
    { target: { value: 'internal' } },
  )
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('server-allreduce') }),
    { target: { value: 'nccl' } },
  )
  dirty(main)
  await save(main, bff)
  await act(async () => {})
  expect(bff.to(...IFACES)).toHaveLength(1)
})

// ── BI72.9 ──────────────────────────────────────────────────────────────

test('BI72.9: a saved ^lo shows a checked ^lo row; Save after another edit shows the error under the field, aria-invalid, described by it, focused, no PUT', async () => {
  const { main, bff } = await loaded('^lo')
  await rowsIn(main)
  const r = radio(main, '^lo')
  expect(r.checked).toBe(true)
  dirty(main)
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(r.getAttribute('aria-invalid')).toBe('true'))
  expect(describedBy(r)).toContain(ERR)
  expect(document.activeElement).toBe(r)
  expect(bff.to(...PUT)).toHaveLength(0)
})

test('BI72.9: a 422 nccl-ifname-bad shows api-nccl-ifname-bad filled with the value, the same way', async () => {
  const { main, bff } = await loaded('eno1', {
    serverProfileSave: () =>
      reply(422, {
        key: 'nccl-ifname-bad',
        args: ['^lo'],
        field: 'NcclSocketIfname',
      }),
  })
  await rowsIn(main)
  dirty(main)
  await save(main, bff)
  const r = radio(main, 'eno1')
  await waitFor(() => expect(r.getAttribute('aria-invalid')).toBe('true'))
  expect(describedBy(r)).toContain(en('api-nccl-ifname-bad', '^lo'))
  expect(document.activeElement).toBe(r)
})

test('BI72.9: NS.9 reveal holds: a refused name with the select at none shows the field, the checked radio focused', async () => {
  const { main } = await loaded('^lo', {}, 'nccl')
  await rowsIn(main)
  fireEvent.change(
    within(main).getByRole('combobox', { name: en('server-allreduce') }),
    { target: { value: 'none' } },
  )
  expect(group(main)).toBeNull()
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(group(main)).not.toBeNull())
  await waitFor(() => expect(document.activeElement).toBe(radio(main, '^lo')))
})

// ── BI72.10 ─────────────────────────────────────────────────────────────

test('BI72.10: the group is one Tab stop (the checked radio), Read again follows when shown, then the CUDA graphs checkbox; arrow keys send nothing', async () => {
  const { main, bff } = await loaded(
    'eno1',
    { interfaces: () => reply(503, { key: 'client-unavailable', args: [] }) },
    'nccl',
  )
  await within(main).findByText(en('bind-read-failed'))
  const stops = [
    ...main.querySelectorAll<HTMLElement>('a[href], button, input, select'),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
  // Native radios of one name are one stop: the browser skips the unchecked.
  const ifRadios = stops.filter((el) => group(main)!.contains(el))
  const inGroup = ifRadios.filter(
    (el) =>
      (el as HTMLInputElement).type !== 'radio' ||
      (el as HTMLInputElement).checked ||
      !radios(main).some((r) => r.checked),
  )
  const names = new Set(radios(main).map((r) => r.name))
  expect(names.size, 'one name per form: one stop').toBe(1)
  expect([...names][0]).toBeTruthy()
  expect(inGroup).toContain(radio(main, 'eno1'))
  const again = within(main).getByRole('button', {
    name: en('bind-read-again'),
  })
  const graphs = within(main).getByRole('checkbox', {
    name: en('server-gpu-graphs-toggle'),
  })
  const order = [radio(main, 'eno1'), again, graphs].map((el) =>
    stops.indexOf(el),
  )
  expect(order.every((i) => i >= 0)).toBe(true)
  expect(order).toEqual([...order].sort((a, b) => a - b))
  const before = bff.calls.length
  radio(main, 'eno1').focus()
  fireEvent.keyDown(radio(main, 'eno1'), { key: 'ArrowUp' })
  await act(async () => {})
  expect(bff.calls.length, 'a key sends nothing').toBe(before)
})

// ── BI72.8 review: the paths the first pass left unpinned ───────────────

test('BI72.8: a 401 on the interfaces read signs the page out with signin-session-ended', async () => {
  startAt('#/profiles/server/default')
  fakeBff({
    serverProfile: () =>
      reply(200, serverProfileDoc({ NcclSocketIfname: null })),
    interfaces: () => reply(401, { key: 'session-required' }),
  })
  render(<App />)
  expect(await screen.findByText(en('signin-session-ended'))).toBeTruthy()
  expect(
    screen.queryByRole('group', { name: 'Bootstrap interface' }),
  ).toBeNull()
})

test('BI72.8: a 403 session-not-administrator on the interfaces read signs the page out with session-revoked', async () => {
  startAt('#/profiles/server/default')
  fakeBff({
    serverProfile: () =>
      reply(200, serverProfileDoc({ NcclSocketIfname: null })),
    interfaces: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  render(<App />)
  expect(await screen.findByText(en('session-revoked'))).toBeTruthy()
  expect(
    screen.queryByRole('group', { name: 'Bootstrap interface' }),
  ).toBeNull()
})

test('BI72.8: an interfaces answer that lands after the page was left is dropped, a late 401 signs nobody out', async () => {
  const read = deferred()
  const { main } = await loaded(null, { interfaces: () => read.promise })
  expect(within(main).getByText(en('bind-reading'))).toBeTruthy()
  window.location.hash = '#/profiles/server'
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 1,
    name: en('server-profiles-title'),
  })
  await act(async () => {
    read.resolve(reply(401, { key: 'session-required' }))
  })
  await act(async () => {})
  expect(screen.queryByText(en('signin-session-ended'))).toBeNull()
  expect(window.location.hash).toBe('#/profiles/server')
  expect(
    within(screen.getByRole('main')).getByRole('heading', {
      level: 1,
      name: en('server-profiles-title'),
    }),
  ).toBeTruthy()
})

test('BI72.8: a Read again that fails a second time leaves the focus on the Read again button', async () => {
  const { main, bff } = await loaded('eno1', {
    interfaces: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await within(main).findByText(en('bind-read-failed'))
  const again = within(main).getByRole('button', {
    name: en('bind-read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(bff.to(...IFACES)).toHaveLength(2))
  await waitFor(() =>
    expect(within(main).queryByText(en('bind-reading'))).toBeNull(),
  )
  await act(async () => {})
  expect(within(main).getByText(en('bind-read-failed'))).toBeTruthy()
  expect(document.activeElement).toBe(
    within(main).getByRole('button', { name: en('bind-read-again') }),
  )
})

test('BI72.4: a saved lo0 that the list carries only as loopback gets the missing row, checked', async () => {
  const { main } = await loaded('lo0', {
    interfaces: () =>
      reply(200, [
        ...INTERFACES,
        { name: 'lo0', up: true, loopback: true, addresses: [] },
      ]),
  })
  await rowsIn(main)
  expect(names(main)).toEqual(['lo', 'eno1', 'wlan0', 'lo0'])
  const r = radio(main, 'lo0')
  expect(r.checked).toBe(true)
  expect(describedBy(r)).toBe(en('server-nccl-ifname-missing'))
})
