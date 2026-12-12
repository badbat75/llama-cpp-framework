// fe/src/LogScreen71b.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part B (LG.13 to LG.20): the filter,
// the count, Download and the keyboard and focus rules of section 7 that
// concern them. Part A is LogScreen71a.test.tsx, part C (Follow) another file.
// "LG.n" is the brief's criterion n. The helpers are 71a's, copied: that file
// exports none. Not pinned here (jsdom draws no boxes, applies no sheet): the
// look and layout of LG.13, LG.17 and LG.20 (flex, icon placement, `--fs-sm`,
// `--muted`, 40 px target), the real file save and the 15 s limit of LG.18;
// those belong to the UX check. The `download` icon is checked only as an
// aria-hidden svg in the button. Lines arriving while a filter is set are
// part C's (LG.30).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  held,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const restores: (() => void)[] = []

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  while (restores.length > 0) restores.pop()!()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Line = { time: string | null; text: string }
type Answer = Response | ((init?: RequestInit) => Response | Promise<Response>)

const tail = (lines: Line[], truncated = false) => ({
  lines,
  cursor: lines.length === 0 ? null : 'c1',
  truncated,
})

const ok =
  (lines: Line[], truncated = false) =>
  () =>
    reply(200, tail(lines, truncated))

// Two days apart at noon UTC: two local dates in every time zone.
const LINES: Line[] = [
  { time: '2026-12-10T12:00:01Z', text: 'Alpha one' },
  { time: '2026-12-10T12:00:02Z', text: 'beta two' },
  { time: '2026-12-12T12:00:03Z', text: 'ALPHA three' },
  { time: '2026-12-12T12:00:04Z', text: 'gamma four' },
]

function withLogs(
  answers: Record<string, Answer> | Answer,
  options: BffOptions = {},
) {
  const bff = fakeBff(options)
  const logCalls: string[] = []
  const inner = bff.fetch
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      logCalls.push(path)
      const rest = path.slice('/api/logs/'.length)
      const a =
        typeof answers === 'function' || answers instanceof Response
          ? answers
          : (answers[rest] ?? answers['*'])
      if (a === undefined)
        return Promise.reject(new TypeError(`unexpected GET ${path}`))
      return Promise.resolve(typeof a === 'function' ? a(init) : a.clone())
    }),
  )
  return { bff, logCalls }
}

const main = () => screen.getByRole('main')
const box = () => document.querySelector<HTMLElement>('.logs-box')
const status = () => main().querySelector('p.logs-status')!
const alertP = () => main().querySelector('p.logs-alert')!

async function open(
  hash: string,
  answers: Record<string, Answer> | Answer = ok(LINES),
  options: BffOptions = {},
) {
  startAt(hash)
  const ctx = withLogs(answers, options)
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  return ctx
}

/** Opens and waits for the tail's box. */
async function opened(
  hash: string,
  answers: Record<string, Answer> | Answer = ok(LINES),
  options: BffOptions = {},
) {
  const ctx = await open(hash, answers, options)
  await waitFor(() => expect(box()).not.toBeNull())
  return ctx
}

const field = () =>
  within(main()).getByRole('searchbox', { name: en('logs-filter-label') })
const clearBtn = () =>
  within(main()).queryByRole('button', { name: en('logs-filter-clear') })
const downloadBtn = (name = en('logs-download')) =>
  within(main()).getByRole('button', { name })
const type = (value: string) => fireEvent.change(field(), { target: { value } })
const shown = () =>
  Array.from(box()!.querySelectorAll('.log-line')).map(
    (l) => l.lastElementChild!.textContent,
  )
const days = () => box()!.querySelectorAll('.log-day').length
const localTime = (utc: string) =>
  new Date(utc).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  })

const readBlob = (blob: Blob) =>
  new Promise<string>((resolve, reject) => {
    const r = new FileReader()
    r.onload = () => resolve(String(r.result))
    r.onerror = () => reject(new Error('unreadable blob'))
    r.readAsText(blob)
  })

/** The save of LG.18: jsdom has no object URLs and saves nothing, so the
 * object URL, the temporary anchor's click and the revoke are recorded. */
function captureSaves() {
  const saves: { download: string; href: string; inDom: boolean }[] = []
  const blobs: Blob[] = []
  const revoked: string[] = []
  const urlApi = URL as unknown as Record<string, unknown>
  const before = {
    create: urlApi.createObjectURL,
    revoke: urlApi.revokeObjectURL,
  }
  urlApi.createObjectURL = (b: Blob) => {
    blobs.push(b)
    return `blob:test/${blobs.length}`
  }
  urlApi.revokeObjectURL = (u: string) => {
    revoked.push(u)
  }
  const click = vi
    .spyOn(HTMLAnchorElement.prototype, 'click')
    .mockImplementation(function (this: HTMLAnchorElement) {
      saves.push({
        download: this.getAttribute('download') ?? '',
        href: this.getAttribute('href') ?? '',
        inDom: this.isConnected,
      })
    })
  restores.push(() => {
    click.mockRestore()
    urlApi.createObjectURL = before.create
    urlApi.revokeObjectURL = before.revoke
  })
  return { saves, blobs, revoked }
}

const FILE = (name?: string) =>
  new Response('line a\nline b\n', {
    status: 200,
    headers: {
      'Content-Type': 'text/plain',
      ...(name === undefined
        ? {}
        : { 'Content-Disposition': `attachment; filename="${name}"` }),
    },
  })

// ── LG.13 Field ─────────────────────────────────────────────────────────

test('LG.13: the field is a type="search" input labelled logs-filter-label, hinted by logs-filter-hint through aria-describedby', async () => {
  await opened('#/logs/manager')
  const f = field() as HTMLInputElement
  expect(f.type).toBe('search')
  const hint = document.getElementById(
    f.getAttribute('aria-describedby')!.split(/\s+/)[0]!,
  )
  expect(hint?.textContent).toBe(en('logs-filter-hint'))
  expect(f.value).toBe('')
})

test("LG.13: the field is the toolbar's first control, with the search icon, and Download is its last", async () => {
  await opened('#/logs/manager')
  const tools = main().querySelector('div.logs-tools')!
  expect(tools.contains(field())).toBe(true)
  expect(
    tools.querySelector('svg.icon'),
    'the icon inside the field row',
  ).not.toBeNull()
  const controls = Array.from(
    tools.querySelectorAll('input, button, [role="switch"]'),
  )
  expect(controls[0]).toBe(field())
  expect(controls[controls.length - 1]).toBe(downloadBtn())
})

test('LG.13: no field over a log with no line, a refused tail or a pending one', async () => {
  const h = held()
  await open('#/logs/manager', h.answer)
  await screen.findByText(en('logs-loading'))
  expect(
    within(main()).queryByRole('searchbox'),
    'pending: no field',
  ).toBeNull()
  await act(async () => {
    h.resolve(reply(200, tail([])))
  })
  await waitFor(() => expect(box()).not.toBeNull())
  expect(within(main()).queryByRole('searchbox'), 'empty log').toBeNull()
})

test('LG.13: a refused tail has no field', async () => {
  await open('#/logs/manager', () =>
    reply(503, { key: 'log-unavailable', args: [] }),
  )
  await within(main()).findByText(en('api-log-unavailable'))
  expect(within(main()).queryByRole('searchbox')).toBeNull()
})

// ── LG.14 Matching ──────────────────────────────────────────────────────

test('LG.14: a line is shown when its text, lowercased, contains the value, lowercased, both ways', async () => {
  await opened('#/logs/manager')
  expect(shown()).toEqual(LINES.map((l) => l.text))
  type('ALPHA')
  expect(shown()).toEqual(['Alpha one', 'ALPHA three'])
  type('beta T')
  expect(shown()).toEqual(['beta two'])
})

test('LG.14: matching is on every change, with no Enter, and never moves focus', async () => {
  await opened('#/logs/manager')
  field().focus()
  type('g')
  expect(shown()).toEqual(['gamma four'])
  type('ga')
  expect(shown()).toEqual(['gamma four'])
  type('')
  expect(shown()).toEqual(LINES.map((l) => l.text))
  expect(document.activeElement).toBe(field())
})

test('LG.14: the time of a line is not matched', async () => {
  await opened('#/logs/manager')
  type(localTime(LINES[0]!.time!))
  expect(shown()).toEqual([])
  await within(box()!).findByText(en('logs-no-match'))
})

test('LG.14: a date row shows only above a shown line', async () => {
  await opened('#/logs/manager')
  expect(days()).toBe(2)
  type('beta')
  expect(days(), 'only the first day has a shown line').toBe(1)
  type('gamma')
  expect(days(), 'only the second day').toBe(1)
})

test('LG.14: the truncated note stays while a filter is set', async () => {
  await opened('#/logs/manager', ok(LINES, true))
  type('beta')
  expect(within(box()!).getByText(en('logs-truncated'))).toBeTruthy()
})

// ── LG.15 Count and no match ────────────────────────────────────────────

test('LG.15: typing says logs-filter-count with the shown and the held lines in p.logs-status', async () => {
  await opened('#/logs/manager')
  type('alpha')
  expect(status().textContent).toBe(en('logs-filter-count', '2', '4'))
  type('gam')
  expect(status().textContent).toBe(en('logs-filter-count', '1', '4'))
})

test('LG.15: no line shown says logs-no-match in the status and in place of the lines in the box', async () => {
  await opened('#/logs/manager')
  type('zzz')
  expect(status().textContent).toBe(en('logs-no-match'))
  expect(box()!.querySelectorAll('.log-line, .log-day').length).toBe(0)
  expect(within(box()!).getByText(en('logs-no-match'))).toBeTruthy()
})

test('LG.15: emptying the field empties the status and brings the lines back', async () => {
  await opened('#/logs/manager')
  type('alpha')
  type('')
  expect(status().textContent).toBe('')
  expect(shown()).toHaveLength(4)
  expect(within(box()!).queryByText(en('logs-no-match'))).toBeNull()
})

test('LG.15: the count goes to the status, never to the alert', async () => {
  await opened('#/logs/manager')
  type('alpha')
  expect(alertP().textContent).toBe('')
})

// ── LG.16 Clear ─────────────────────────────────────────────────────────

test('LG.16: Clear is a .secondary button after the field, only while the field holds text', async () => {
  await opened('#/logs/manager')
  expect(clearBtn()).toBeNull()
  type('a')
  const c = clearBtn()!
  expect(c.className).toContain('secondary')
  expect(
    field().compareDocumentPosition(c) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  type('')
  expect(clearBtn()).toBeNull()
})

test('LG.16: pressing Clear empties the field and the status and leaves focus in the field', async () => {
  await opened('#/logs/manager')
  type('alpha')
  const c = clearBtn()!
  c.focus()
  fireEvent.click(c)
  expect((field() as HTMLInputElement).value).toBe('')
  expect(status().textContent).toBe('')
  expect(shown()).toHaveLength(4)
  expect(document.activeElement).toBe(field())
  expect(clearBtn()).toBeNull()
})

test('LG.16: Escape in the field empties it and the status, and focus stays', async () => {
  await opened('#/logs/manager')
  field().focus()
  type('alpha')
  expect(fireEvent.keyDown(field(), { key: 'Escape' }), 'prevented').toBe(false)
  expect((field() as HTMLInputElement).value).toBe('')
  expect(status().textContent).toBe('')
  expect(document.activeElement).toBe(field())
})

test('LG.16: Escape in an empty field does nothing', async () => {
  await opened('#/logs/manager')
  field().focus()
  expect(fireEvent.keyDown(field(), { key: 'Escape' }), 'not prevented').toBe(
    true,
  )
})

test('LG.16: the filter is kept when another log is picked', async () => {
  await opened('#/logs/manager', {
    manager: ok(LINES),
    web: ok([
      { time: '2026-12-12T12:00:00Z', text: 'web ALPHA line' },
      ...LINES,
    ]),
  })
  type('alpha')
  fireEvent.click(
    within(
      screen.getByRole('navigation', { name: en('logs-picker') }),
    ).getByRole('link', { name: en('logs-name-web') }),
  )
  await waitFor(() =>
    expect(shown()).toEqual(['web ALPHA line', 'Alpha one', 'ALPHA three']),
  )
  expect((field() as HTMLInputElement).value).toBe('alpha')
})

test('LG.16: the filter is dropped when the page is left', async () => {
  await opened('#/logs/manager')
  type('alpha')
  fireEvent.click(
    within(screen.getByRole('navigation', { name: en('nav-label') })).getByRole(
      'link',
      { name: en('nav-about') },
    ),
  )
  await screen.findByRole('heading', { level: 1, name: en('nav-about') })
  fireEvent.click(
    within(screen.getByRole('navigation', { name: en('nav-label') })).getByRole(
      'link',
      { name: en('nav-logs') },
    ),
  )
  await waitFor(() => expect(box()).not.toBeNull())
  expect((field() as HTMLInputElement).value).toBe('')
  expect(status().textContent).toBe('')
})

// ── LG.17 Download button ───────────────────────────────────────────────

test('LG.17: Download is a .secondary button with logs-download and an aria-hidden icon', async () => {
  await opened('#/logs/manager')
  const b = downloadBtn()
  expect(b.className).toContain('secondary')
  expect(b.querySelector('svg.icon')?.getAttribute('aria-hidden')).toBe('true')
  expect(b.getAttribute('aria-disabled')).toBeNull()
})

test('LG.17: while the tail is pending Download is there, aria-disabled (not disabled), and pressing it asks nothing', async () => {
  const h = held()
  const { logCalls } = await open('#/logs/manager', h.answer)
  const b = await within(main()).findByRole('button', {
    name: en('logs-download'),
  })
  expect(b.getAttribute('aria-disabled')).toBe('true')
  expect((b as HTMLButtonElement).disabled).toBe(false)
  fireEvent.click(b)
  expect(logCalls).toEqual(['/api/logs/manager'])
})

// ── LG.18 Download ──────────────────────────────────────────────────────

test('LG.18: pressing Download fetches /api/logs/<log>/download, once', async () => {
  captureSaves()
  const { logCalls } = await opened('#/logs/web', {
    '*': ok(LINES),
    'web/download': () => FILE('web.log'),
  })
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(status().textContent).not.toBe(''))
  expect(logCalls).toEqual(['/api/logs/web', '/api/logs/web/download'])
})

test('LG.18: an instance log is fetched at /api/logs/instance/<id>/download', async () => {
  captureSaves()
  const { logCalls } = await opened('#/logs/instance/coder', {
    '*': ok(LINES),
    'instance/coder/download': () => FILE('x.log'),
  })
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(status().textContent).not.toBe(''))
  expect(logCalls[1]).toBe('/api/logs/instance/coder/download')
})

test('LG.18: meanwhile the text is logs-download-pending, aria-disabled, and a second press does nothing', async () => {
  captureSaves()
  const h = held()
  const { logCalls } = await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': h.answer,
  })
  fireEvent.click(downloadBtn())
  const b = await within(main()).findByRole('button', {
    name: en('logs-download-pending'),
  })
  expect(b.getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(b)
  fireEvent.click(b)
  expect(logCalls.filter((p) => p.endsWith('/download'))).toHaveLength(1)
  await act(async () => {
    h.resolve(FILE('manager.log'))
  })
  await waitFor(() =>
    expect(downloadBtn().getAttribute('aria-disabled')).toBeNull(),
  )
})

test('LG.18: a 200 is saved through a temporary a[download] on an object URL of the body, revoked after the click', async () => {
  const cap = captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () => FILE('manager-2026-12-12.log'),
  })
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(cap.saves).toHaveLength(1))
  expect(cap.saves[0]!.download).toBe('manager-2026-12-12.log')
  expect(cap.saves[0]!.href).toBe('blob:test/1')
  expect(await readBlob(cap.blobs[0]!)).toBe('line a\nline b\n')
  await waitFor(() => expect(cap.revoked).toEqual(['blob:test/1']))
  await waitFor(() =>
    expect(document.querySelector('a[download]'), 'temporary').toBeNull(),
  )
})

test.each([
  ['manager', 'manager.log'],
  ['web', 'web.log'],
  ['gateway', 'gateway.log'],
  ['instance/coder', 'instance-coder.log'],
])(
  "LG.18: with no Content-Disposition the name of %s is the route's rest, / as -, plus .log: %s",
  async (rest, name) => {
    const cap = captureSaves()
    await opened(`#/logs/${rest}`, {
      '*': ok(LINES),
      [`${rest}/download`]: () => FILE(),
    })
    fireEvent.click(downloadBtn())
    await waitFor(() => expect(cap.saves).toHaveLength(1))
    expect(cap.saves[0]!.download).toBe(name)
  },
)

test('LG.18: done says logs-download-done with the name in the status, and focus stays on the button', async () => {
  captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () => FILE('named.log'),
  })
  const b = downloadBtn()
  b.focus()
  fireEvent.click(b)
  await waitFor(() =>
    expect(status().textContent).toBe(en('logs-download-done', 'named.log')),
  )
  expect(document.activeElement).toBe(downloadBtn())
  expect(alertP().textContent).toBe('')
})

test('LG.18: Download saves the whole log whatever the filter shows', async () => {
  const cap = captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () => FILE('m.log'),
  })
  type('gamma')
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(cap.blobs).toHaveLength(1))
  expect(await readBlob(cap.blobs[0]!)).toBe('line a\nline b\n')
  expect(shown(), 'the lines on screen are untouched').toEqual(['gamma four'])
})

// ── LG.19 Download refused ──────────────────────────────────────────────

const refusals: [string, () => Response | Promise<Response>, string][] = [
  [
    '503 log-unavailable',
    () => reply(503, { key: 'log-unavailable', args: [] }),
    en('api-log-unavailable'),
  ],
  [
    '404 log-unknown',
    () => reply(404, { key: 'log-unknown', args: [] }),
    en('api-log-unknown'),
  ],
  [
    '502',
    () => reply(502, { key: 'log-bad-gateway', args: [] }),
    en('logs-download-failed'),
  ],
  [
    '500 other',
    () => reply(500, { key: 'other', args: [] }),
    en('logs-download-failed'),
  ],
  [
    '503 with another key',
    () => reply(503, { key: 'something-else', args: [] }),
    en('logs-download-failed'),
  ],
  [
    'a refusal with a malformed body',
    () => reply(502, 'not json'),
    en('logs-download-failed'),
  ],
  [
    'a network failure',
    () => Promise.reject(new TypeError('network')),
    en('logs-download-failed'),
  ],
]

test.each(refusals)(
  'LG.19: %s says its text in p.logs-alert, saves nothing, and the button comes back at once',
  async (_name, answer, text) => {
    const cap = captureSaves()
    await opened('#/logs/manager', {
      '*': ok(LINES),
      'manager/download': answer,
    })
    const b = downloadBtn()
    b.focus()
    fireEvent.click(b)
    await waitFor(() => expect(alertP().textContent).toBe(text))
    expect(cap.saves).toEqual([])
    expect(cap.blobs).toEqual([])
    expect(downloadBtn().getAttribute('aria-disabled')).toBeNull()
    expect(status().textContent, 'no done text').toBe('')
    expect(shown(), 'the lines are untouched').toHaveLength(4)
    expect(document.activeElement, 'focus stays').toBe(downloadBtn())
  },
)

test('LG.19: the alert of a refusal is cleared by the next successful download', async () => {
  const cap = captureSaves()
  let n = 0
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () =>
      ++n === 1
        ? reply(503, { key: 'log-unavailable', args: [] })
        : FILE('b.log'),
  })
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(alertP().textContent).not.toBe(''))
  fireEvent.click(downloadBtn())
  await waitFor(() => expect(cap.saves).toHaveLength(1))
  await waitFor(() => expect(alertP().textContent).toBe(''))
})

test('LG.19: 401 session-required shows the sign-in in place', async () => {
  captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () => reply(401, { key: 'session-required', args: [] }),
  })
  fireEvent.click(downloadBtn())
  expect(
    await within(main()).findByRole('button', { name: en('signin-submit') }),
  ).toBeTruthy()
})

test('LG.19: 403 session-not-administrator takes the removed-from-the-group path', async () => {
  captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  fireEvent.click(downloadBtn())
  expect(await within(main()).findByText(en('session-revoked'))).toBeTruthy()
})

// ── LG.20 Filter note ───────────────────────────────────────────────────

const note = () => main().querySelector('p.logs-download-note')

test('LG.20: no note while the field is empty', async () => {
  await opened('#/logs/manager')
  expect(note()).toBeNull()
})

test('LG.20: while the field holds text p.logs-download-note says logs-download-filter-note, between the toolbar and the status', async () => {
  await opened('#/logs/manager')
  type('alpha')
  const n = note()!
  expect(n.textContent).toBe(en('logs-download-filter-note'))
  const tools = main().querySelector('div.logs-tools')!
  const follows = (a: Element, b: Element) =>
    a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING
  expect(follows(tools, n), 'after the toolbar').toBeTruthy()
  expect(follows(n, status()), 'before the status').toBeTruthy()
})

test("LG.20: the note is in the Download button's aria-describedby, and gone when the field empties", async () => {
  await opened('#/logs/manager')
  type('alpha')
  const n = note()!
  expect(n.id).not.toBe('')
  expect(
    downloadBtn().getAttribute('aria-describedby')!.split(/\s+/),
  ).toContain(n.id)
  type('')
  expect(note()).toBeNull()
  expect(downloadBtn().getAttribute('aria-describedby') ?? '').not.toContain(
    n.id,
  )
})

test('LG.20: Escape and Clear also take the note away', async () => {
  await opened('#/logs/manager')
  type('alpha')
  fireEvent.click(clearBtn()!)
  expect(note()).toBeNull()
  type('beta')
  fireEvent.keyDown(field(), { key: 'Escape' })
  expect(note()).toBeNull()
})

// ── Section 7: keyboard and focus ───────────────────────────────────────

test('section 7: the tab order is the picker, the field, Clear, Download, the box', async () => {
  await opened('#/logs/manager')
  type('alpha')
  const order = (a: Element, b: Element) =>
    a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING
  const picker = screen.getByRole('navigation', { name: en('logs-picker') })
  expect(order(picker, field())).toBeTruthy()
  expect(order(field(), clearBtn()!)).toBeTruthy()
  expect(order(clearBtn()!, downloadBtn())).toBeTruthy()
  expect(order(downloadBtn(), box()!)).toBeTruthy()
  for (const el of [field(), clearBtn()!, downloadBtn()])
    expect(el.tabIndex, 'a natural tab stop').toBe(0)
})

test('section 7: typing, Clear, a download and its refusal never move focus off the control used', async () => {
  captureSaves()
  await opened('#/logs/manager', {
    '*': ok(LINES),
    'manager/download': () => reply(503, { key: 'log-unavailable', args: [] }),
  })
  field().focus()
  type('alpha')
  expect(document.activeElement).toBe(field())
  const d = downloadBtn()
  d.focus()
  fireEvent.click(d)
  await waitFor(() => expect(alertP().textContent).not.toBe(''))
  expect(document.activeElement).toBe(downloadBtn())
})

test('section 7: the filter and Download start no request of their own beyond the one download', async () => {
  const { bff, logCalls } = await opened('#/logs/manager')
  type('alpha')
  type('')
  await quiet(bff)
  expect(logCalls).toEqual(['/api/logs/manager'])
})

// ── LV7B review ─────────────────────────────────────────────────────────

describe('LV7B review', () => {
  const saveName = async (rest: string, disposition: string | null) => {
    const cap = captureSaves()
    await opened(`#/logs/${rest}`, {
      '*': ok(LINES),
      [`${rest}/download`]: () =>
        new Response('x\n', {
          status: 200,
          headers:
            disposition === null ? {} : { 'Content-Disposition': disposition },
        }),
    })
    fireEvent.click(downloadBtn())
    await waitFor(() => expect(cap.saves).toHaveLength(1))
    return cap.saves[0]!.download
  }

  test.each([
    ['an empty filename', 'attachment; filename=""', 'manager.log'],
    ['a path-only name ../', 'attachment; filename="../"', 'manager.log'],
    ['a path-only name ..\\', 'attachment; filename="..\\"', 'manager.log'],
    ['a dot-dot name', 'attachment; filename=".."', 'manager.log'],
    [
      'a name with control characters',
      'attachment; filename="a\u0001b\tc.log"',
      'manager.log',
    ],
  ])(
    'LG.18 (LV7B review D1): %s falls back to <rest>.log',
    async (_n, disp, want) => {
      expect(await saveName('manager', disp)).toBe(want)
    },
  )

  test('LG.18 (LV7B review D1): an empty name over an instance falls back to instance-<id>.log', async () => {
    expect(await saveName('instance/coder', 'attachment; filename=""')).toBe(
      'instance-coder.log',
    )
  })

  test.each([
    ['a/b/x.log', 'x.log'],
    ['..\\x.log', 'x.log'],
    ['/etc/x.log', 'x.log'],
    ['a\\b/x.log', 'x.log'],
  ])('LG.18 (LV7B review D1): the name %s saves as %s', async (given, want) => {
    expect(await saveName('manager', `attachment; filename="${given}"`)).toBe(
      want,
    )
  })

  test('LG.18 (LV7B review D1): the done text carries the same cleaned name', async () => {
    captureSaves()
    await opened('#/logs/manager', {
      '*': ok(LINES),
      'manager/download': () => FILE('a/b/x.log'),
    })
    fireEvent.click(downloadBtn())
    await waitFor(() =>
      expect(status().textContent).toBe(en('logs-download-done', 'x.log')),
    )
    cleanup()
    captureSaves()
    await opened('#/logs/manager', {
      '*': ok(LINES),
      'manager/download': () => FILE(''),
    })
    fireEvent.click(downloadBtn())
    await waitFor(() =>
      expect(status().textContent).toBe(
        en('logs-download-done', 'manager.log'),
      ),
    )
  })

  // Order and task check, real timers: the click's mock queues a microtask
  // and a setTimeout(0) flag; the revoke records both flags. A revoke made
  // synchronously after the click sees neither; one deferred by a timer
  // queued after the click's sees both.
  test('LG.18 (LV7B review D2): the object URL is revoked after the click, in a later task', async () => {
    const events: string[] = []
    const flags = { micro: false, macro: false }
    const seen: { micro: boolean; macro: boolean }[] = []
    const urlApi = URL as unknown as Record<string, unknown>
    const before = {
      create: urlApi.createObjectURL,
      revoke: urlApi.revokeObjectURL,
    }
    urlApi.createObjectURL = () => 'blob:test/1'
    urlApi.revokeObjectURL = () => {
      events.push('revoke')
      seen.push({ ...flags })
    }
    const click = vi
      .spyOn(HTMLAnchorElement.prototype, 'click')
      .mockImplementation(() => {
        events.push('click')
        void Promise.resolve().then(() => (flags.micro = true))
        setTimeout(() => (flags.macro = true), 0)
      })
    restores.push(() => {
      click.mockRestore()
      urlApi.createObjectURL = before.create
      urlApi.revokeObjectURL = before.revoke
    })
    await opened('#/logs/manager', {
      '*': ok(LINES),
      'manager/download': () => FILE('m.log'),
    })
    fireEvent.click(downloadBtn())
    await waitFor(() => expect(events).toEqual(['click', 'revoke']))
    expect(seen).toEqual([{ micro: true, macro: true }])
  })

  test.each([
    ['503', () => reply(503, { key: 'log-unavailable', args: [] })],
    ['500', () => reply(500, { key: 'surprise', args: [] })],
    ['502', () => reply(502, { key: 'surprise', args: [] })],
  ])(
    'LG.17 (LV7B review D3): a %s tail has no Download, or an aria-disabled one',
    async (_s, answer) => {
      const { logCalls } = await open('#/logs/manager', answer)
      await within(main()).findByRole('button', { name: en('read-again') })
      const b = within(main()).queryByRole('button', {
        name: en('logs-download'),
      })
      if (b !== null) {
        expect(b.getAttribute('aria-disabled')).toBe('true')
        fireEvent.click(b)
      }
      expect(logCalls.filter((c) => c.endsWith('/download'))).toEqual([])
    },
  )

  test.each([
    ['#/logs/../x'],
    ['#/logs/instance/../../x'],
    ['#/logs/instance/a/../b'],
    ['#/logs/instance//x'],
    ['#/logs/instance/a b'],
    ['#/logs/instance/a%2Fb'],
    ['#/logs/instance/a?b'],
  ])(
    'LG.1 (LV7B review D4): %s is an unknown log and sends no request',
    async (hash) => {
      const { bff, logCalls } = await open(hash)
      expect(
        await within(main()).findByText(en('api-log-unknown')),
      ).toBeTruthy()
      await quiet(bff)
      expect(logCalls).toEqual([])
      expect(box()).toBeNull()
    },
  )

  test('LG.1 (LV7B review D4): a plain instance id with . _ - is still a log', async () => {
    const { logCalls } = await opened('#/logs/instance/a.b_c-1')
    expect(logCalls).toEqual(['/api/logs/instance/a.b_c-1'])
  })
})
