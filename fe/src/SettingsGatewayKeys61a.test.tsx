// fe/src/SettingsGatewayKeys61a.test.tsx
// Brief 61 (fe/briefs/61-gateway-keys.md), slice GK2a: the API keys card on
// Settings > Gateway, its place, the read, the list, the delete and its
// answers, and the + opener (GK2b, the create and the key panel, is in its own
// file). "61 GK.n" is the brief's criterion n. Layout, reflow at 320 px, the
// 40 px target and the focus ring are the UX check's, not jsdom's.
import {
  act,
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
  accName,
  deferred,
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  rowName,
  SETTINGS,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const KEYS_PATH = '/api/gateway/keys'
const LAPTOP_PATH = '/api/gateway/keys/3f2a9c01'

/** The brief's two keys, in the record's order. */
const LAPTOP = {
  id: '3f2a9c01',
  name: 'laptop',
  created: 1765378800,
  createdBy: 'emiliano',
}
const OPENCODE = {
  id: '0b71de44',
  name: 'opencode',
  created: 1765271520,
  createdBy: 'anna',
}
const TWO = { keys: [LAPTOP, OPENCODE] }
const ONE = { keys: [OPENCODE] }

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app signed in, then moved to the Gateway page as a visitor moves. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  return { bff, main, view }
}

/** The page once its Switch is there (installed) and the card has its read. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await within(r.main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return r
}

/** The page with its list read: the table is there. */
async function listed(options: BffOptions = {}) {
  const r = await loaded({ gatewayKeys: () => reply(200, TWO), ...options })
  await within(r.main).findByRole('table', { name: en('gateway-keys-title') })
  return r
}

const card = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('section#gateway-keys')

/** The card, which must be on the page: its absence is the red, named. */
const cardOf = (main: HTMLElement): HTMLElement => {
  const el = card(main)
  expect(el, 'section#gateway-keys is on the page').not.toBeNull()
  return el!
}

const table = (main: HTMLElement): HTMLTableElement =>
  within(main).getByRole('table', { name: en('gateway-keys-title') })

const rowsOf = (main: HTMLElement): HTMLTableRowElement[] =>
  Array.from(table(main).querySelectorAll('tbody > tr'))

const deleteOf = (main: HTMLElement, name: string): HTMLElement =>
  within(main).getByRole('button', { name: en('gateway-key-delete-row', name) })

const questionOf = (name: string, id: string): string =>
  en('gateway-key-delete-question', name, id)

/** Opens a row's confirm and returns its group once it is there. */
async function confirmOf(main: HTMLElement, name: string, id: string) {
  fireEvent.click(deleteOf(main, name))
  return within(main).findByRole('group', { name: questionOf(name, id) })
}

const statusOf = (main: HTMLElement): string =>
  main.querySelector('#gateway-keys-status')?.textContent?.trim() ?? ''

const alertOf = (main: HTMLElement): string =>
  main.querySelector('#gateway-keys-alert')?.textContent?.trim() ?? ''

const activeId = (): string => document.activeElement?.id ?? ''

/** A sign-out answer: 401 `session-required` or 403 `session-not-administrator`. */
const ENDED = (): Promise<Response> =>
  Promise.resolve(reply(401, { key: 'session-required', args: [] }))
const REVOKED = (): Promise<Response> =>
  Promise.resolve(reply(403, { key: 'session-not-administrator', args: [] }))

const SIGN_IN_PAGE = { level: 1, name: en('signin-title') }

// ── GK.1: the card's place and presence ─────────────────────────────────

test('61 GK.1: the card is the last block of the page: its h2, the intro, the status line, the list, then the opener', async () => {
  const { main } = await listed()
  const section = card(main)
  expect(section, 'section#gateway-keys').not.toBeNull()
  expect(main.lastElementChild, 'the last block of the page').toBe(section)
  expect(section!.getAttribute('aria-labelledby')).toBe('gateway-keys-title')
  expect(
    Array.from(section!.children).map(
      (el) => `${el.tagName}${el.id ? `#${el.id}` : ''}`,
    ),
    'the card in order',
  ).toEqual([
    'H2#gateway-keys-title',
    'P',
    'P#gateway-keys-status',
    'DIV',
    'BUTTON#gateway-keys-new',
  ])
  expect(section!.querySelector('h2')!.textContent).toBe(
    en('gateway-keys-title'),
  )
  expect(section!.querySelector('p')!.textContent).toBe(
    en('gateway-keys-intro'),
  )
  const status = section!.querySelector('#gateway-keys-status')!
  expect(status.getAttribute('role')).toBe('status')
  expect(status.textContent).toBe('')
  expect(
    section!.querySelector('#gateway-keys-alert'),
    'no alert at arrival',
  ).toBeNull()
})

test('61 GK.1: the keys line that named the shell is gone from the page', async () => {
  const { main } = await loaded()
  expect(main.textContent ?? '').not.toContain('pai key create')
})

test('61 GK.1 (guard, green today): on a gateway that is not installed the card is absent and no key is read', async () => {
  const { bff, main } = await open({
    settings: {
      ...SETTINGS,
      gateway: { installed: false, enabled: true, state: 'active' },
    },
  })
  await waitFor(() =>
    expect(
      within(main).getByText(en('settings-gateway-not-installed')),
    ).toBeTruthy(),
  )
  expect(card(main)).toBeNull()
  expect(bff.to('GET', KEYS_PATH)).toHaveLength(0)
})

test('61 GK.1: a poll that answers installed false takes the card away with the not-installed view (amended by 62 GE.1)', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await open({
    gatewayKeys: () => reply(200, TWO),
    gatewayEnabled: () =>
      reply(200, { installed: false, enabled: false, state: 'inactive' }),
  })
  // 62 GE.1: the session's first gateway read is the nav's (the harness answers
  // it with `navGateway`); this test's poll is the next one.
  // The nav's read lands after open() returns: awaited, not counted at once.
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/gateway/enabled'),
      'the nav read of the gateway came first',
    ).toHaveLength(1),
  )
  await waitFor(() =>
    expect(card(main), 'the card is there first').not.toBeNull(),
  )
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000)
  })
  await waitFor(() => expect(card(main), 'the card is gone').toBeNull())
})

// ── GK.2: the read ──────────────────────────────────────────────────────

test('61 GK.2: one read of GET /api/gateway/keys when the section mounts, and no more on arrival', async () => {
  const { bff, main } = await listed()
  await quiet(bff)
  expect(bff.to('GET', KEYS_PATH)).toHaveLength(1)
  expect(main.querySelectorAll('section#gateway-keys')).toHaveLength(1)
})

test('61 GK.2: while the read is pending the list place holds the muted loading line, and there is no opener', async () => {
  const pending = deferred()
  const { main } = await loaded({ gatewayKeys: () => pending.promise })
  const line = await within(main).findByText(en('gateway-keys-loading'))
  expect(line.tagName).toBe('P')
  expect(line.classList.contains('muted')).toBe(true)
  expect(
    cardOf(main).querySelector('#gateway-keys-new'),
    'no opener',
  ).toBeNull()
  pending.resolve(reply(200, { keys: [] }))
})

test.each([
  [401, ENDED, 'signin-session-ended'],
  [403, REVOKED, 'session-revoked'],
])(
  '61 GK.2: a %s on the read ends the session: the sign-in page with its notice',
  async (_status, answer, notice) => {
    const { main } = await loaded({ gatewayKeys: answer })
    expect(await screen.findByRole('heading', SIGN_IN_PAGE)).toBeTruthy()
    expect(await screen.findByText(en(notice))).toBeTruthy()
    expect(main.isConnected, 'the page was replaced').toBe(true)
  },
)

test.each<[string, () => Promise<Response>, string]>([
  [
    'a 500 client-failed',
    () => Promise.resolve(reply(500, { key: 'client-failed', args: [] })),
    en('gateway-keys-failed'),
  ],
  [
    'a 200 body with no keys array',
    () => Promise.resolve(reply(200, {})),
    en('gateway-keys-failed'),
  ],
  [
    'a 200 key whose created is not a number',
    () =>
      Promise.resolve(reply(200, { keys: [{ ...LAPTOP, created: 'Dec 10' }] })),
    en('gateway-keys-failed'),
  ],
  [
    'a network failure',
    () => Promise.reject(new TypeError('Failed to fetch')),
    en('gateway-keys-failed'),
  ],
  [
    'a 502 api-key-record-invalid',
    () =>
      Promise.resolve(
        reply(502, { key: 'api-key-record-invalid', args: ['Sha256'] }),
      ),
    en('api-api-key-record-invalid', 'Sha256'),
  ],
  [
    'a 503 client-unavailable',
    () => Promise.resolve(reply(503, { key: 'client-unavailable', args: [] })),
    en('api-client-unavailable'),
  ],
])(
  '61 GK.2: %s on the read: one paragraph in the list place, Read again, no opener and no table',
  async (_label, answer, text) => {
    const { main } = await loaded({ gatewayKeys: answer })
    await within(cardOf(main)).findByText(text)
    expect(cardOf(main).querySelector('table')).toBeNull()
    expect(
      cardOf(main).querySelector('#gateway-keys-new'),
      'no opener',
    ).toBeNull()
    expect(
      within(cardOf(main)).getByRole('button', { name: en('read-again') }),
    ).toBeTruthy()
  },
)

test('61 GK.2: Read again reads the keys once more, and the list then shows them', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    gatewayKeys: () => {
      reads += 1
      return reads === 1
        ? Promise.resolve(reply(500, { key: 'client-failed', args: [] }))
        : Promise.resolve(reply(200, TWO))
    },
  })
  const again = await within(cardOf(main)).findByRole('button', {
    name: en('read-again'),
  })
  fireEvent.click(again)
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  await quiet(bff)
  expect(bff.to('GET', KEYS_PATH)).toHaveLength(2)
})

// ── GK.3: the list and the empty state ──────────────────────────────────

test('61 GK.3: with no key the list place holds the empty line, then the opener, and no table', async () => {
  const { main } = await loaded({ gatewayKeys: () => reply(200, { keys: [] }) })
  const line = await within(main).findByText(en('gateway-keys-empty'))
  expect(line.tagName).toBe('P')
  expect(line.nextElementSibling?.id).toBe('gateway-keys-new')
  expect(cardOf(main).querySelector('table')).toBeNull()
})

test('61 GK.3: the table sits in a scroll box, its four column headers are in order, the last one visually hidden', async () => {
  const { main } = await listed()
  const t = table(main)
  expect(t.classList.contains('gateway-keys')).toBe(true)
  expect(t.parentElement?.classList.contains('table-scroll')).toBe(true)
  const heads = within(t).getAllByRole('columnheader')
  expect(heads.map((th) => th.textContent)).toEqual([
    en('gateway-keys-column-name'),
    en('gateway-keys-column-created'),
    en('gateway-keys-column-created-by'),
    en('profiles-column-actions'),
  ])
  for (const th of heads) expect(th.getAttribute('scope')).toBe('col')
  // 61 GK.14 (amended, the GK2a review): the Actions head is a plain th whose
  // text is a visually hidden span, not a visually hidden th (an absolutely
  // positioned cell drops out of the header row).
  expect(
    heads[3]!.classList.contains('visually-hidden'),
    'the th is not hidden',
  ).toBe(false)
  expect(
    heads[3]!.querySelector('span.visually-hidden')?.textContent,
    'a visually hidden span holds the name',
  ).toBe(en('profiles-column-actions'))
})

test('61 GK.3 (amended by 61 GK.14): a row shows its name, its id on a muted mono line, the local time with the UTC moment, and its creator; the rows keep the answer order', async () => {
  const { main } = await listed()
  const [first, second] = rowsOf(main)
  const cells = first!.querySelectorAll('td')
  expect(rowName(cells[0]!)).toBe('laptop')
  expect(cells[0]!.querySelector('span.muted.mono')?.textContent).toBe(
    en('gateway-keys-id', '3f2a9c01'),
  )
  const time = cells[1]!.querySelector('time')!
  expect(time.getAttribute('dateTime')).toBe('2025-12-10T15:00:00.000Z')
  expect(time.textContent).toBe(
    new Date(1765378800 * 1000).toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: 'short',
    }),
  )
  expect(cells[2]!.textContent).toBe('emiliano')
  expect(rowName(rowsOf(main)[1]!.querySelectorAll('td')[0]!)).toBe('opencode')
  expect(second).toBeDefined()
})

// 61 GK.3 (amended by 61 GK.14, the GK2a review): the name cell holds the name,
// the id line, then the created line, whose time is the row's own <time> inside
// the sentence "Created {0} by {1}" (the Created cell keeps its own time).
test('61 GK.3 (amended by 61 GK.14): the name cell holds the name, the ID line, then the created line with the row time inside its sentence', async () => {
  const { main } = await listed()
  const cells = rowsOf(main)[0]!.querySelectorAll('td')
  const kids = Array.from(cells[0]!.children).map(
    (el) => `${el.tagName}.${el.className}`,
  )
  expect(kids).toEqual(['SPAN.muted mono', 'SPAN.muted gateway-keys-created'])
  const line = cells[0]!.querySelector('span.muted.gateway-keys-created')!
  const time = line.querySelector('time')!
  expect(time.getAttribute('dateTime')).toBe('2025-12-10T15:00:00.000Z')
  expect(time.textContent).toBe(
    new Date(1765378800 * 1000).toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: 'short',
    }),
  )
  expect(line.textContent).toBe(
    en('gateway-keys-created-line', time.textContent ?? '', 'emiliano'),
  )
  expect(time.textContent, 'the Created cell keeps its own time').toBe(
    cells[1]!.querySelector('time')!.textContent,
  )
})

// ── GK.4: the delete and its confirm ────────────────────────────────────

test('61 GK.4: each row ends with a delete icon named for its key, collapsed and enabled, with the id gateway-key-delete-<id>', async () => {
  const { main } = await listed()
  for (const [name, id] of [
    ['laptop', '3f2a9c01'],
    ['opencode', '0b71de44'],
  ] as const) {
    const btn = deleteOf(main, name)
    expect(btn.id).toBe(`gateway-key-delete-${id}`)
    expect(btn.getAttribute('aria-expanded')).toBe('false')
    expect(btn.getAttribute('aria-disabled')).toBeNull()
    expect(btn.closest('td')).toBe(btn.closest('tr')!.lastElementChild)
  }
})

test('61 GK.4: pressing a delete opens its confirm right under the row: the question, Delete and Cancel, and the focus on Cancel', async () => {
  const { main } = await listed()
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  const row = deleteOf(main, 'laptop').closest('tr')!
  expect(row.nextElementSibling?.contains(group), 'under the row').toBe(true)
  expect(deleteOf(main, 'laptop').getAttribute('aria-expanded')).toBe('true')
  const del = within(group).getByRole('button', { name: en('confirm-delete') })
  const cancel = within(group).getByRole('button', {
    name: en('confirm-cancel'),
  })
  expect(del.id).toBe('confirm-delete')
  expect(del.classList.contains('primary')).toBe(true)
  expect(del.classList.contains('danger')).toBe(true)
  expect(cancel.id).toBe('confirm-cancel')
  await waitFor(() => expect(document.activeElement).toBe(cancel))
})

test.each<[string, (g: HTMLElement, m: HTMLElement) => void]>([
  [
    'Cancel',
    (g: HTMLElement) =>
      fireEvent.click(
        within(g).getByRole('button', { name: en('confirm-cancel') }),
      ),
  ],
  [
    'Escape',
    () => fireEvent.keyDown(document.activeElement!, { key: 'Escape' }),
  ],
  [
    'the same row delete again',
    (_g: HTMLElement, m: HTMLElement) => fireEvent.click(deleteOf(m, 'laptop')),
  ],
])(
  '61 GK.4: %s closes the confirm and puts the focus back on the row delete',
  async (_how, close) => {
    const { main } = await listed()
    const group = await confirmOf(main, 'laptop', '3f2a9c01')
    close(group, main)
    await waitFor(() =>
      expect(
        within(main).queryByRole('group', {
          name: questionOf('laptop', '3f2a9c01'),
        }),
      ).toBeNull(),
    )
    expect(activeId()).toBe('gateway-key-delete-3f2a9c01')
  },
)

test('61 GK.4: only one confirm is open at a time: the second delete closes the first', async () => {
  const { main } = await listed()
  await confirmOf(main, 'laptop', '3f2a9c01')
  await confirmOf(main, 'opencode', '0b71de44')
  expect(
    within(main).queryByRole('group', {
      name: questionOf('laptop', '3f2a9c01'),
    }),
  ).toBeNull()
  expect(
    within(main).getByRole('group', {
      name: questionOf('opencode', '0b71de44'),
    }),
  ).toBeTruthy()
})

test('61 GK.4: Delete sends one DELETE for that key; while it runs the group says Deleting and every row delete is inactive', async () => {
  const pending = deferred()
  const { bff, main } = await listed({
    gatewayKeyDelete: () => pending.promise,
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await within(group).findByText(en('confirm-deleting'))
  await quiet(bff)
  expect(bff.to('DELETE', LAPTOP_PATH)).toHaveLength(1)
  expect(deleteOf(main, 'laptop').getAttribute('aria-disabled')).toBe('true')
  expect(deleteOf(main, 'opencode').getAttribute('aria-disabled')).toBe('true')
  pending.resolve(reply(204))
})

// ── GK.5: the delete's answers ──────────────────────────────────────────

test('61 GK.5: a 204 closes the confirm, takes the row away, reads the status, reads the list again silently, and moves the focus to the next row', async () => {
  let reads = 0
  const { bff, main } = await listed({
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads === 1 ? TWO : ONE)
    },
    gatewayKeyDelete: () => reply(204),
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() =>
    expect(
      within(main).queryByRole('button', {
        name: en('gateway-key-delete-row', 'laptop'),
      }),
    ).toBeNull(),
  )
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('gateway-key-deleted', 'laptop')),
  )
  await quiet(bff)
  expect(bff.to('GET', KEYS_PATH)).toHaveLength(2)
  expect(cardOf(main).textContent).not.toContain(en('gateway-keys-loading'))
  await waitFor(() => expect(activeId()).toBe('gateway-key-delete-0b71de44'))
})

test('61 GK.5: a 204 on the last row moves the focus to the previous row delete', async () => {
  let reads = 0
  const { main } = await listed({
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads === 1 ? TWO : { keys: [LAPTOP] })
    },
    gatewayKeyDelete: () => reply(204),
  })
  const group = await confirmOf(main, 'opencode', '0b71de44')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('gateway-key-deleted', 'opencode')),
  )
  await waitFor(() => expect(activeId()).toBe('gateway-key-delete-3f2a9c01'))
})

test('61 GK.5: with no row left after a 204 the focus goes to the opener', async () => {
  let reads = 0
  const { main } = await listed({
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads === 1 ? { keys: [LAPTOP] } : { keys: [] })
    },
    gatewayKeyDelete: () => reply(204),
  })
  // One key: the confirm asks the last question (68 NK.7).
  fireEvent.click(deleteOf(main, 'laptop'))
  const group = await within(main).findByRole('group', {
    name: en('gateway-key-delete-last-question', 'laptop', '3f2a9c01'),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(activeId()).toBe('gateway-keys-new'))
})

test('61 GK.5: a 404 api-key-unknown takes the row away like a 204, puts its words in the card alert, and leaves the status empty', async () => {
  let reads = 0
  const { main } = await listed({
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads === 1 ? TWO : ONE)
    },
    gatewayKeyDelete: () => reply(404, { key: 'api-key-unknown', args: [] }),
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(alertOf(main)).toBe(en('api-api-key-unknown')))
  expect(statusOf(main)).toBe('')
  expect(
    within(main).queryByRole('button', {
      name: en('gateway-key-delete-row', 'laptop'),
    }),
  ).toBeNull()
  await waitFor(() => expect(activeId()).toBe('gateway-key-delete-0b71de44'))
})

test('61 GK.5: a 504 client-timeout with the row still listed: the group says Delete unknown and the focus stays on its Delete', async () => {
  const { bff, main } = await listed({
    gatewayKeyDelete: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  const del = within(group).getByRole('button', { name: en('confirm-delete') })
  fireEvent.click(del)
  await within(group).findByText(en('delete-unknown'))
  await quiet(bff)
  expect(bff.to('GET', KEYS_PATH)).toHaveLength(2)
  expect(
    within(main).getByRole('button', {
      name: en('gateway-key-delete-row', 'laptop'),
    }),
  ).toBeTruthy()
  expect(document.activeElement).toBe(del)
})

test('61 GK.5: a 504 client-timeout with the row gone after the read: the words move to the card alert and the focus moves as for a 204', async () => {
  let reads = 0
  const { main } = await listed({
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads === 1 ? TWO : ONE)
    },
    gatewayKeyDelete: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(alertOf(main)).toBe(en('delete-unknown')))
  await waitFor(() => expect(activeId()).toBe('gateway-key-delete-0b71de44'))
})

test.each([
  ['a 401 session-required', ENDED, SIGN_IN_PAGE],
  ['a 403 session-not-administrator', REVOKED, SIGN_IN_PAGE],
])(
  '61 GK.5: %s on a delete ends the session: the sign-in page',
  async (_label, answer, page) => {
    const { main } = await listed({ gatewayKeyDelete: answer })
    const group = await confirmOf(main, 'laptop', '3f2a9c01')
    fireEvent.click(
      within(group).getByRole('button', { name: en('confirm-delete') }),
    )
    expect(await screen.findByRole('heading', page)).toBeTruthy()
    expect(main.isConnected).toBe(true)
  },
)

test.each<[string, () => Response | Promise<Response>, string]>([
  [
    '502 api-key-record-invalid',
    () => reply(502, { key: 'api-key-record-invalid', args: ['Sha256'] }),
    en('api-api-key-record-invalid', 'Sha256'),
  ],
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    en('api-client-unavailable'),
  ],
  [
    'a 422 of a key this route never answers',
    () => reply(422, { key: 'key-not-known', args: [] }),
    en('api-other', 'key-not-known'),
  ],
  [
    'a network failure',
    () => Promise.reject(new TypeError('Failed to fetch')),
    en('request-failed'),
  ],
])(
  '61 GK.5: %s on a delete stays in the group alert: the verb active again, no re-read, the row still there',
  async (_label, answer, text) => {
    const { bff, main } = await listed({ gatewayKeyDelete: answer })
    const group = await confirmOf(main, 'laptop', '3f2a9c01')
    fireEvent.click(
      within(group).getByRole('button', { name: en('confirm-delete') }),
    )
    await within(group).findByText(text)
    expect(within(group).getByRole('alert').textContent).toContain(text)
    expect(
      within(group)
        .getByRole('button', { name: en('confirm-delete') })
        .getAttribute('aria-disabled'),
    ).toBeNull()
    await waitFor(() =>
      expect(
        group.contains(document.activeElement),
        'the focus in the group',
      ).toBe(true),
    )
    await quiet(bff)
    expect(bff.to('GET', KEYS_PATH)).toHaveLength(1)
    expect(deleteOf(main, 'laptop')).toBeTruthy()
  },
)

test('61 GK.5: a delete leaves the Switch alone: it is not inactive while the delete runs', async () => {
  const pending = deferred()
  const { main } = await listed({ gatewayKeyDelete: () => pending.promise })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await within(group).findByText(en('confirm-deleting'))
  const sw = within(main).getByRole('switch', {
    name: en('settings-gateway-title'),
  })
  expect(sw.getAttribute('aria-disabled')).toBeNull()
  pending.resolve(reply(204))
})

// ── GK.6: the opener ────────────────────────────────────────────────────

test('61 GK.6: the + opener sits after the table, a button named New API key, collapsed, with a hidden plus icon', async () => {
  const { main } = await listed()
  const opener = within(cardOf(main)).getByRole('button', {
    name: en('gateway-keys-new'),
  })
  expect(opener.id).toBe('gateway-keys-new')
  expect(opener.classList.contains('ot-add')).toBe(true)
  expect(opener.getAttribute('aria-expanded')).toBe('false')
  expect(opener.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  expect(accName(opener)).toBe(en('gateway-keys-new'))
  expect(table(main).closest('.table-scroll')?.nextElementSibling).toBe(opener)
})

// ── Review of GK2a: the defects the reviewer found and their pins ────────

test('61 GK.2 (review GK2a): a key whose created is out of the Date range shows the failed paragraph; the page and its Switch stay', async () => {
  const { main } = await loaded({
    gatewayKeys: () => reply(200, { keys: [{ ...LAPTOP, created: 1e15 }] }),
  })
  await within(cardOf(main)).findByText(en('gateway-keys-failed'))
  expect(
    within(main).getByRole('switch', { name: en('settings-gateway-title') }),
  ).toBeTruthy()
  expect(cardOf(main).querySelector('table')).toBeNull()
})

test('61 GK.1 (review GK2a): a 422 gateway-not-installed on the poll removes the card and shows the not-installed view (amended by 62 GE.1)', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await open({
    gatewayKeys: () => reply(200, TWO),
    gatewayEnabled: () =>
      reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  // 62 GE.1: the session's first gateway read is the nav's (the harness answers
  // it with `navGateway`); this test's poll is the next one.
  // The nav's read lands after open() returns: awaited, not counted at once.
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/gateway/enabled'),
      'the nav read of the gateway came first',
    ).toHaveLength(1),
  )
  await waitFor(() =>
    expect(card(main), 'the card is there first').not.toBeNull(),
  )
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5000)
  })
  await waitFor(() => expect(card(main), 'the card is gone').toBeNull())
  expect(main.textContent ?? '').toContain(en('settings-gateway-not-installed'))
})

test('61 GK.4 (review GK2a): Escape is ignored while a delete runs: the confirm stays with its Deleting line', async () => {
  const pending = deferred()
  const { bff, main } = await listed({
    gatewayKeyDelete: () => pending.promise,
  })
  const group = await confirmOf(main, 'laptop', '3f2a9c01')
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await within(group).findByText(en('confirm-deleting'))
  fireEvent.keyDown(document.activeElement ?? main, { key: 'Escape' })
  await quiet(bff)
  expect(
    within(main).queryByRole('group', {
      name: questionOf('laptop', '3f2a9c01'),
    }),
    'the confirm is still open',
  ).not.toBeNull()
  expect(within(group).getByText(en('confirm-deleting'))).toBeTruthy()
  pending.resolve(reply(204))
})

// ── 61 GK.14 (amended, the GK2a review): the sheet's .gateway-keys block ──

/** A rule of index.css: its selector parts, its declarations, the @media it sits in. */
type SheetRule = {
  index: number
  parts: string[]
  decls: Record<string, string>
  media: string | null
}

/** The rules of the sheet, flat, in document order (a rule inside @media keeps that). */
function sheetRules(css: string): SheetRule[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '')
  const out: SheetRule[] = []
  const stack: Array<{ prelude: string; start: number }> = []
  let cut = 0
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]
    if (ch === '{') {
      stack.push({ prelude: text.slice(cut, i).trim(), start: i + 1 })
      cut = i + 1
    } else if (ch === '}') {
      const frame = stack.pop()
      cut = i + 1
      if (!frame || frame.prelude.startsWith('@')) continue
      const body = text.slice(frame.start, i)
      const media =
        [...stack].reverse().find((f) => f.prelude.startsWith('@media'))
          ?.prelude ?? null
      const decls: Record<string, string> = {}
      for (const d of body.split(';')) {
        const k = d.indexOf(':')
        if (k > 0)
          decls[d.slice(0, k).trim()] = d
            .slice(k + 1)
            .trim()
            .replace(/\s+/g, ' ')
      }
      out.push({
        index: out.length,
        parts: frame.prelude
          .split(',')
          .map((p) => p.trim().replace(/\s+/g, ' ')),
        decls,
        media,
      })
    } else if (ch === ';') {
      cut = i + 1
    }
  }
  return out
}

const SHEET = sheetRules(
  readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
)

/** The rules whose selector list names `part`, in sheet order. */
const rulesWith = (part: string, media?: RegExp | null): SheetRule[] =>
  SHEET.filter(
    (r) =>
      r.parts.includes(part) &&
      (media === undefined ||
        (media === null
          ? r.media === null
          : r.media !== null && media.test(r.media))),
  )

const MIN_45 = /\(min-width:\s*45em\)/

test('61 GK.14 (amended, the GK2a review): .gateway-keys joins the Actions selector lists: the head and cell width and nowrap, the end alignment, the vertical-align middle', () => {
  const pairs: Array<[string, string]> = [
    ['.model-profiles th:last-child', '.gateway-keys th:last-child'],
    ['.model-profiles td:last-child', '.gateway-keys td:last-child'],
    ['.model-profiles td', '.gateway-keys td'],
  ]
  for (const [model, keys] of pairs) {
    const withModel = SHEET.filter((r) => r.parts.includes(model))
    expect(withModel.length, `${model} has its rule`).toBeGreaterThan(0)
    for (const r of withModel)
      expect(r.parts, `${model} and ${keys} share a rule`).toContain(keys)
  }
  // The end alignment rule lists the profile lists' last cells too.
  expect(
    SHEET.filter((r) => r.parts.includes('.model-profiles td:last-child')).map(
      (r) => r.decls['text-align'],
    ),
  ).toEqual(['end'])
})

test('61 GK.14 (amended, the GK2a review): overflow-wrap normal on .gateway-keys th and on its date and account cells, and the name cell keeps the base anywhere', () => {
  for (const part of [
    '.gateway-keys th',
    '.gateway-keys td:nth-child(2)',
    '.gateway-keys td:nth-child(3)',
  ]) {
    const set = SHEET.filter(
      (r) => r.parts.includes(part) && 'overflow-wrap' in r.decls,
    )
    expect(
      set.map((r) => r.decls['overflow-wrap']),
      `${part} sets overflow-wrap normal`,
    ).toEqual(['normal'])
  }
  expect(
    SHEET.filter(
      (r) =>
        r.parts.some((p) => p.startsWith('.gateway-keys td:first-child')) &&
        'overflow-wrap' in r.decls,
    ),
    'the name cell keeps the base anywhere: no rule sets its overflow-wrap',
  ).toEqual([])
})

test('61 GK.14 (amended, the GK2a review): at 45em and up the date and account cells stay on one line', () => {
  for (const part of [
    '.gateway-keys td:nth-child(2)',
    '.gateway-keys td:nth-child(3)',
  ]) {
    expect(
      rulesWith(part, MIN_45).map((r) => r.decls['white-space']),
      `${part} is nowrap inside (min-width: 45em)`,
    ).toEqual(['nowrap'])
  }
})

test('61 GK.14 (amended, the GK2a review): the created line is hidden from 45em up, the Created and Created by columns shown there and hidden below', () => {
  expect(
    rulesWith('.gateway-keys td:first-child .gateway-keys-created', MIN_45).map(
      (r) => r.decls['display'],
    ),
    'the created line is hidden from 45em up',
  ).toEqual(['none'])
  const below = (r: SheetRule): boolean => {
    const m = /max-width:\s*([\d.]+)em/.exec(r.media ?? '')
    return m !== null && Number(m[1]) >= 44 && Number(m[1]) < 45
  }
  const hiddenBelow = [
    '.gateway-keys th:nth-child(2)',
    '.gateway-keys th:nth-child(3)',
    '.gateway-keys td:nth-child(2)',
    '.gateway-keys td:nth-child(3)',
  ]
  for (const part of hiddenBelow)
    expect(
      SHEET.filter((r) => r.parts.includes(part) && below(r)).map(
        (r) => r.decls['display'],
      ),
      `${part} is hidden below 45em`,
    ).toEqual(['none'])
  expect(
    SHEET.filter(
      (r) =>
        r.parts.includes(
          '.gateway-keys td:first-child .gateway-keys-created',
        ) && below(r),
    ).map((r) => r.decls['display']),
    'the created line is shown below 45em',
  ).toEqual(['block'])
  for (const part of hiddenBelow)
    expect(
      rulesWith(part, MIN_45).filter((r) => r.decls['display'] === 'none'),
      `${part} is shown at 45em and up`,
    ).toEqual([])
})

test('61 GK.14 (amended, the GK2a review): the 45em-down rules come after the base rules of the same selectors (a media block above its base rule loses)', () => {
  for (const part of [
    '.gateway-keys td:nth-child(2)',
    '.gateway-keys td:nth-child(3)',
    '.gateway-keys td:first-child .gateway-keys-created',
  ]) {
    const base = SHEET.filter((r) => r.media === null && r.parts.includes(part))
    const inMedia = SHEET.filter(
      (r) => r.media !== null && r.parts.includes(part),
    )
    expect(inMedia.length, `${part} has a media rule`).toBeGreaterThan(0)
    for (const m of inMedia)
      for (const b of base)
        expect(
          m.index,
          `${part}: the media rule follows its base`,
        ).toBeGreaterThan(b.index)
  }
})

test('61 GK.14 (review): the .confirm-row td:last-child rule comes after every top-level rule that holds .gateway-keys td:last-child, so the equal-weight Actions rules do not win the confirm question', () => {
  const keys = rulesWith('.gateway-keys td:last-child', null)
  const confirm = rulesWith('.confirm-row td:last-child', null)
  expect(keys.length, 'the Actions rules of the keys table').toBeGreaterThan(0)
  expect(confirm.length, 'the confirm row rule').toBeGreaterThan(0)
  for (const k of keys)
    for (const c of confirm)
      expect(
        c.index,
        '.confirm-row td:last-child follows .gateway-keys td:last-child',
      ).toBeGreaterThan(k.index)
})
