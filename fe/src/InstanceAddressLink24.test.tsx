// Brief 24 (fe/briefs/24-ux-audit.md, "A4, revised"): 23 A4.1 (the instance
// page's Address line: a link `http://<host>:<port>/` in a new tab, the host
// shown as the page's own host name when the record says loopback or wildcard,
// and a 40 px Copy address button with its status), 23 A4.2 (a loopback host
// seen from another machine says it is reachable only from the server), 23 A4.3
// (the Overview tile's Port row is an Address row with the same link, no copy
// button) and 23 A4.4 (an address save shows the saved address). The page's
// own host name is read from `location.hostname`, which these tests stand in
// for with `vi.stubGlobal('location', ...)` (jsdom's own is fixed: `localhost`).
//
// Assumptions the brief leaves open, named here: an IPv6 host is written with
// brackets in the link, as a URL needs; a record with no host counts as a
// loopback host; the link opens with `target="_blank"` and `rel` holding
// `noopener`. The 40 px of the button, the 320 px reflow with a 39-character
// IPv6 host and the icon's look are the designer's UX check
// (`instance-address-line` of fe/ux/check.js).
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
  before,
  en,
  fakeBff,
  reply,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

beforeEach(() => startAt('#/instances/default'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

const ITEM: Instance = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'active',
  port: 8580,
  hostname: '10.0.0.9',
}

/** The page as another machine's browser would load it: `hostname` is what
 *  `location.hostname` answers. */
function loadedFrom(hostname: string) {
  const real = window.location
  vi.stubGlobal(
    'location',
    new Proxy(real, {
      get(target, key) {
        if (key === 'hostname') return hostname
        const value = Reflect.get(target, key) as unknown
        return typeof value === 'function' ? value.bind(target) : value
      },
    }),
  )
}

async function page(item: Instance, options: BffOptions = {}) {
  startAt('#/instances/default')
  const bff = fakeBff({ instances: [item], ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-stop') })
  return { bff, main }
}

/** The address line's link: the one that opens `http`. */
function addressLink(main: HTMLElement): HTMLAnchorElement | null {
  return main.querySelector<HTMLAnchorElement>('a[href^="http"]')
}

function copyButton(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('button', { name: 'Copy address' })
}

// ── 23 A4.1: the link, per host ─────────────────────────────────────────────

const CASES: [string, string, string | undefined, string][] = [
  // [what, record host, the page's host, the link]
  ['an address', '10.0.0.9', 'gpu-box.lan', 'http://10.0.0.9:8580/'],
  ['a name', 'gpu-box.lan', 'other.lan', 'http://gpu-box.lan:8580/'],
  ['an IPv6 address', '2001:db8::1', 'other.lan', 'http://[2001:db8::1]:8580/'],
  ['0.0.0.0', '0.0.0.0', 'gpu-box.lan', 'http://gpu-box.lan:8580/'],
  ['::', '::', 'gpu-box.lan', 'http://gpu-box.lan:8580/'],
  [
    '127.0.0.1 seen from itself',
    '127.0.0.1',
    undefined,
    'http://localhost:8580/',
  ],
  [
    'localhost seen from itself',
    'localhost',
    undefined,
    'http://localhost:8580/',
  ],
]

for (const [what, host, from, link] of CASES) {
  test(`23 A4.1: ${what}: the Address line is a link of the text and the href ${link}, opening a new tab, after the engine line (24 A4b: the Port line is gone)`, async () => {
    if (from !== undefined) loadedFrom(from)
    const { main } = await page({ ...ITEM, hostname: host })
    const a = addressLink(main)
    expect(a, 'a link to http').not.toBeNull()
    expect(a!.textContent, 'its text').toBe(link)
    expect(a!.getAttribute('href'), 'its href').toBe(link)
    expect(a!.getAttribute('target'), 'a new tab').toBe('_blank')
    expect(a!.getAttribute('rel') ?? '', 'no opener').toContain('noopener')
    const engine = main.querySelector('.instance-header .engine')
    expect(engine, 'the engine line stays').not.toBeNull()
    expect(a!.closest('.instance-header'), 'in the page header').not.toBeNull()
    expect(before(engine!, a!), 'after the engine line').toBe(true)
  })
}

// ── 23 A4.1: Copy address ───────────────────────────────────────────────────

function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
}

function statusText(
  main: HTMLElement,
  wanted: string,
): HTMLElement | undefined {
  return within(main)
    .queryAllByRole('status')
    .find((el) => el.textContent?.trim() === wanted)
}

test('23 A4.1: Copy address is an icon button beside the link: it copies the link text and the status line says Copied.', async () => {
  const writeText = vi.fn(() => Promise.resolve())
  stubClipboard(writeText)
  const { main } = await page(ITEM)
  const button = copyButton(main)
  expect(button, 'the button, named instance-address-copy').not.toBeNull()
  expect(button!.tagName, 'a button').toBe('BUTTON')
  const icon = button!.querySelector('svg.icon')
  expect(icon, 'an icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden'), 'a decorative one').toBe('true')
  expect(before(addressLink(main)!, button!), 'beside the link, after it').toBe(
    true,
  )
  fireEvent.click(button!)
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  expect(writeText.mock.calls[0]).toEqual(['http://10.0.0.9:8580/'])
  await waitFor(() =>
    expect(statusText(main, 'Copied.'), 'the status says it').toBeDefined(),
  )
  expect(
    statusText(main, 'Not copied: select the address and copy it.'),
  ).toBeUndefined()
})

test('23 A4.1: when the clipboard refuses, or the browser has none, the status line says Not copied: select the address and copy it.', async () => {
  stubClipboard(() => Promise.reject(new Error('denied')))
  const first = await page(ITEM)
  fireEvent.click(copyButton(first.main)!)
  await waitFor(() =>
    expect(
      statusText(first.main, 'Not copied: select the address and copy it.'),
      'the refusal is said',
    ).toBeDefined(),
  )
  expect(statusText(first.main, 'Copied.')).toBeUndefined()
  cleanup()
  Reflect.deleteProperty(navigator, 'clipboard')
  const second = await page(ITEM)
  fireEvent.click(copyButton(second.main)!)
  await act(async () => {})
  await waitFor(() =>
    expect(
      statusText(second.main, 'Not copied: select the address and copy it.'),
      'no clipboard is a refusal too',
    ).toBeDefined(),
  )
})

// ── 23 A4.2: a loopback host seen from another machine ──────────────────────

for (const host of ['127.0.0.1', '::1', 'localhost']) {
  test(`23 A4.2: a record on ${host} loaded from another host shows instance-address-local in place of the link and the copy button`, async () => {
    loadedFrom('gpu-box.lan')
    const { main } = await page({ ...ITEM, hostname: host })
    expect(
      within(main).queryAllByText(
        'Reachable only from the server machine itself.',
      ),
      'the line',
    ).toHaveLength(1)
    expect(addressLink(main), 'no link').toBeNull()
    expect(copyButton(main), 'no copy button').toBeNull()
  })
}

test('23 A4.2: the line is not shown to a page loaded from the loopback host itself, nor for an address another machine can reach', async () => {
  const own = await page({ ...ITEM, hostname: '127.0.0.1' })
  expect(
    within(own.main).queryAllByText(
      'Reachable only from the server machine itself.',
    ),
    'seen from itself',
  ).toHaveLength(0)
  cleanup()
  loadedFrom('gpu-box.lan')
  const lan = await page({ ...ITEM, hostname: '10.0.0.9' })
  expect(
    within(lan.main).queryAllByText(
      'Reachable only from the server machine itself.',
    ),
    'a reachable address',
  ).toHaveLength(0)
})

// ── 23 A4.3: the Overview tile ──────────────────────────────────────────────

test('23 A4.3: the Overview tile has an Address row, no Port row, whose value is the same link, and no copy button', async () => {
  startAt('#/')
  fakeBff({ instances: [{ ...ITEM, port: 9090, hostname: 'gpu-box.lan' }] })
  render(<App />)
  const main = screen.getByRole('main')
  const tile = (
    await waitFor(() => {
      const found = main.querySelector('a.tile-id')
      if (found === null) throw new Error('no tile yet')
      return found
    })
  ).closest('li') as HTMLElement
  const rows = [...tile.querySelectorAll('dl.tile-facts > div')].map(
    (row) =>
      [
        (row.querySelector('dt')?.textContent ?? '').trim(),
        row.querySelector('dd'),
      ] as const,
  )
  expect(
    rows.map(([term]) => term),
    'Address replaces Port',
  ).toContain('Address')
  expect(rows.map(([term]) => term)).not.toContain('Port')
  const dd = rows.find(([term]) => term === 'Address')![1]!
  const link = dd.querySelector('a')
  expect(link, 'the value is a link').not.toBeNull()
  expect(link!.textContent, 'no trailing slash in the tile’s text').toBe(
    'http://gpu-box.lan:9090',
  )
  expect(link!.getAttribute('href')).toBe('http://gpu-box.lan:9090/')
  expect(link!.getAttribute('target'), 'a new tab').toBe('_blank')
  expect(
    within(tile).queryAllByRole('button', { name: 'Copy address' }),
    'no copy button on the tile',
  ).toHaveLength(0)
})

// ── 23 A4.4: after an address save ──────────────────────────────────────────

test('23 A4.4: after an address save the Address line shows the saved address', async () => {
  // A legacy row (an earlier host, no bind: 66c BI.10) of a stopped instance:
  // the save replaces it with a converted record, and the line follows.
  const stopped: Instance = { ...ITEM, state: 'inactive' }
  const bff = fakeBff({
    instances: [stopped],
    interfaces: () =>
      reply(200, [
        {
          name: 'lo',
          up: true,
          loopback: true,
          addresses: [{ ip: '127.0.0.1', scope: 'loopback' }],
        },
      ]),
    instanceAddress: () => {
      bff.setInstances([
        {
          ...stopped,
          hostname: null,
          bind: 'all',
          dynamicPort: false,
          urls: [],
          port: 9100,
        },
      ])
      return reply(200, { running: [], notConverged: [] })
    },
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: en('run-start') })
  expect(addressLink(main)!.textContent).toBe('http://10.0.0.9:8580/')
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-address-title'),
    })
  ).closest('section') as HTMLElement
  fireEvent.click(
    await within(section).findByRole('radio', { name: en('bind-all') }),
  )
  fireEvent.change(
    within(
      within(section).getByRole('group', { name: en('instance-address-port') }),
    ).getByRole('textbox'),
    { target: { value: '9100' } },
  )
  fireEvent.click(
    within(section).getByRole('button', { name: en('instance-address-save') }),
  )
  // `all` is the page's own host name (66c BI.11).
  await waitFor(() =>
    expect(addressLink(main)?.textContent, 'the saved address').toBe(
      'http://localhost:9100/',
    ),
  )
})

// ── 24 A4b: the follow-ups ──────────────────────────────────────────────────

test('24 A4b (round 2): the Copy status is a live region that stays in the page, empty, before any copy, and fills with Copied. after one: the same element, so a screen reader announces it', async () => {
  stubClipboard(() => Promise.resolve())
  const { main } = await page(ITEM)
  const link = addressLink(main)!
  // The copy status is the status element that follows the link's own block,
  // or sits in it. Other statuses of the header (Start at boot's, the tags')
  // arrive with their own reads, so they are not picked by position.
  const block = link.parentElement!
  const status = [
    block.nextElementSibling,
    ...block.querySelectorAll('[role="status"]'),
  ].find(
    (el): el is HTMLElement =>
      el instanceof HTMLElement && el.getAttribute('role') === 'status',
  )
  expect(status, 'a status stays in the page with the address').toBeDefined()
  expect(status!.textContent, 'empty while there is nothing to say').toBe('')
  expect(
    status!.hidden ||
      status!.closest('[hidden]') !== null ||
      status!.closest('[aria-hidden="true"]') !== null,
    'in the accessibility tree: a hidden region announces nothing',
  ).toBe(false)
  expect(status!.getAttribute('aria-live'), 'not switched off').not.toBe('off')
  fireEvent.click(copyButton(main)!)
  await waitFor(
    () => expect(status!.textContent, 'the same element fills').toBe('Copied.'),
    { timeout: 3000 },
  )
  expect(status!.isConnected, 'and is still the page’s').toBe(true)
})

test('24 A4b: the loopback sentence carries the muted class the other facts of the header use', async () => {
  loadedFrom('gpu-box.lan')
  const { main } = await page({ ...ITEM, hostname: '127.0.0.1' })
  const sentence = within(main).getByText(
    'Reachable only from the server machine itself.',
  )
  expect(sentence.classList.contains('muted'), 'the muted class').toBe(true)
})

test('24 A4b: a Hostname that is not a host gives no link and no copy button', async () => {
  for (const host of ['evil.com/x', 'a@b', '?']) {
    const { main } = await page({ ...ITEM, hostname: host })
    expect(addressLink(main), `${host}: no link`).toBeNull()
    expect(copyButton(main), `${host}: no copy button`).toBeNull()
    cleanup()
  }
})

test('24 A4b: a Hostname with spaces around it is trimmed before the loopback test: " 127.0.0.1" seen from another host says the loopback line', async () => {
  loadedFrom('gpu-box.lan')
  const { main } = await page({ ...ITEM, hostname: ' 127.0.0.1 ' })
  expect(
    within(main).queryAllByText(
      'Reachable only from the server machine itself.',
    ),
  ).toHaveLength(1)
  expect(addressLink(main), 'no link').toBeNull()
})

test('24 A4b: an IPv6 zone id is percent-encoded in the href: fe80::1%eth0 is written %25eth0', async () => {
  loadedFrom('gpu-box.lan')
  const { main } = await page({ ...ITEM, hostname: 'fe80::1%eth0' })
  expect(addressLink(main)?.getAttribute('href')).toBe(
    'http://[fe80::1%25eth0]:8580/',
  )
})

// ── 24 A4c (designer R6): the Copy button sits on the link's centre ─────────

test('24 A4c: in the address row the Copy button keeps no top margin: the row is a .field-control, and a rule of higher specificity than .ot-add sets margin-top: 0 for an .ot-add in it', async () => {
  const { main } = await page(ITEM)
  const button = copyButton(main)!
  expect(
    button.parentElement?.classList.contains('field-control'),
    'the button sits in the address row, a .field-control',
  ).toBe(true)
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sel: m[1]!.replace(/\s+/g, ' ').trim(),
    body: m[2]!,
  }))
  const reset = rules.filter(
    (r) =>
      r.sel
        .split(',')
        .map((p) => p.trim())
        .some((p) => /^\.field-control\s*>?\s*\.ot-add$/.test(p)) &&
      /(^|;)\s*margin-top:\s*0\s*(;|$)/.test(r.body),
  )
  expect(
    reset.map((r) => r.sel),
    'a rule `.field-control > .ot-add { margin-top: 0 }` beats .ot-add’s var(--space-3), which pushed the button 12 px below the link’s centre',
  ).not.toEqual([])
})
