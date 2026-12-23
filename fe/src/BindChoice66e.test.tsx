// fe/src/BindChoice66e.test.tsx
// Slice 66e (fe/briefs/66-bind-choice.md), the designer's advice from the
// third 66b review: "66b-r3.1" the padding of a control column that opens with
// the legacy Notice, "66b-r3.2" the Notice named by the fieldset's
// aria-describedby, "66b-r3.3" the Save button scrolled into view after a
// failure that has no field. jsdom draws no boxes: the padding is pinned as
// the rule text, the scroll as a spy.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  INTERFACES,
  navigate,
  reply,
  settingsWith,
  startAt,
  stubDialog,
  type BffOptions,
  type InterfaceRow,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const HASH = '#/settings/network'
const LEGEND = en('bind-legend')
const web = section(en('settings-web-title'))
// The gateway's address left Network for Settings > Gateway (brief 68 GQ.1,
// GQ.11): its section is the one headed "Address and limits" there.
const gw = section(en('settings-gateway-settings-title'))
const GW_HASH = '#/settings/gateway'
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})
afterEach(() => {
  cleanup()
  dialogs.restore()
  vi.restoreAllMocks()
  startAt('')
})

const LEGACY = settingsWith({
  'web.listen': {
    bind: null,
    legacy: '127.0.0.1:23601',
    port: 23601,
    revision: 'w1',
    urls: [],
  },
  'gateway.listen': {
    bind: null,
    legacy: '10.1.2.3:23600',
    port: 23600,
    revision: 'g1',
    urls: [],
  },
})
const CLEAN = settingsWith({
  'web.listen': {
    bind: 'localhost, eno1',
    port: 23601,
    legacy: null,
    revision: 'w1',
    urls: [],
  },
  'gateway.listen': {
    bind: 'localhost, eno1',
    port: 23600,
    legacy: null,
    revision: 'g1',
    urls: [],
  },
})

async function open(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: CLEAN,
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await web.findByRole('checkbox', { name: 'eno1' })
  return bff
}

/** The same fixtures on Settings > Gateway, where the gateway's section is. */
async function openGateway(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: CLEAN,
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(GW_HASH)
  await gw.findByRole('checkbox', { name: 'eno1' })
  return bff
}

// ── 66b-r3.1: the padding, read as text ─────────────────────────────────────

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** The inner text of every `@media (min-width: 45em)` block. */
function wideBlocks(): string[] {
  const out: string[] = []
  const re = /@media\s*\(\s*min-width\s*:\s*45em\s*\)\s*\{/g
  for (let m = re.exec(CSS); m !== null; m = re.exec(CSS)) {
    let depth = 1
    let i = m.index + m[0].length
    const from = i
    while (i < CSS.length && depth > 0) {
      if (CSS[i] === '{') depth++
      else if (CSS[i] === '}') depth--
      i++
    }
    out.push(CSS.slice(from, i - 1))
  }
  return out
}

function rulesIn(text: string): { sel: string; body: string }[] {
  return [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sel: m[1]!.replace(/\s+/g, ' ').trim(),
    body: m[2]!,
  }))
}

const padTop = (body: string): string | undefined =>
  body
    .split(';')
    .map((d) => d.split(':'))
    .filter((p) => p[0]?.trim() === 'padding-top')
    .map((p) => p.slice(1).join(':').trim())
    .at(-1)

test('66b-r3.1: at 45em and up a bind control column whose first child is a p.notice has padding-top 0', () => {
  const rules = wideBlocks().flatMap(rulesIn)
  const mine = rules.filter(
    (r) =>
      r.sel.includes('.devices-control') &&
      /:has\(\s*>\s*p\.notice:first-child\s*\)/.test(r.sel),
  )
  expect(
    mine.length,
    'a rule for the notice-first column in the 45em block',
  ).toBe(1)
  expect(padTop(mine[0]!.body)).toMatch(/^0(px)?$/)
})

test('66b-r3.1: the notice-first rule comes after the label.check rule, so its padding wins', () => {
  const rules = wideBlocks().flatMap(rulesIn)
  const at = (re: RegExp) => rules.findIndex((r) => re.test(r.sel))
  const label = at(/:has\(\s*>\s*label\.check\s*\)/)
  const notice = at(/:has\(\s*>\s*p\.notice:first-child\s*\)/)
  expect(label, 'the label.check rule stays').toBeGreaterThanOrEqual(0)
  expect(
    padTop(rules[label]!.body),
    'a field without the Notice is unchanged',
  ).toMatch(/calc\(/)
  expect(notice, 'after it in the sheet').toBeGreaterThan(label)
})

test('66b-r3.1: with the legacy Notice the control column opens with a p.notice, without it with the All radio label', async () => {
  const first = (s: typeof web) =>
    s
      .getByRole('group', { name: LEGEND })
      .querySelector('.field-control.devices-control')!.firstElementChild
  await open({ settings: () => reply(200, LEGACY) })
  expect(first(web)?.matches('p.notice')).toBe(true)
  cleanup()
  await openGateway({ settings: () => reply(200, LEGACY) })
  expect(first(gw)?.matches('p.notice')).toBe(true)
  cleanup()
  await open()
  expect(first(web)?.matches('label.check')).toBe(true)
  cleanup()
  await openGateway()
  expect(first(gw)?.matches('label.check')).toBe(true)
})

// ── 66b-r3.2: the Notice is the fieldset's description ──────────────────────

test('66b-r3.2: the legacy Notice has an id the Bind choice fieldset names in aria-describedby, in both sections', async () => {
  for (const [s, file, literal, opener] of [
    [web, 'bff.ini', '127.0.0.1:23601', open],
    [gw, 'gateway.ini', '10.1.2.3:23600', openGateway],
  ] as const) {
    cleanup()
    await opener({ settings: () => reply(200, LEGACY) })
    const field = s.getByRole('group', { name: LEGEND })
    const notice = s
      .getByText(en('settings-bind-legacy', file, literal))
      .closest('p.notice') as HTMLElement
    expect(notice.id, `${file}: the Notice has an id`).not.toBe('')
    const ids = (field.getAttribute('aria-describedby') ?? '').split(/\s+/)
    expect(ids, `${file}: the fieldset names it`).toContain(notice.id)
    expect(document.getElementById(notice.id)).toBe(notice)
  }
})

test('66b-r3.2: with no legacy Notice the fieldset names no Notice id', async () => {
  for (const [s, opener] of [
    [web, open],
    [gw, openGateway],
  ] as const) {
    cleanup()
    await opener()
    const field = s.getByRole('group', { name: LEGEND })
    const ids = (field.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter((id) => id !== '')
    for (const id of ids)
      expect(document.getElementById(id), `#${id} must exist`).not.toBeNull()
    expect(field.querySelector('p.notice')).toBeNull()
    expect(
      ids.filter((id) => document.getElementById(id)?.matches('.notice')),
    ).toEqual([])
  }
})

// ── 66b-r3.3: Save scrolled into view after a failure with no field ─────────

function spyScroll() {
  const spy = vi.fn()
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true,
    writable: true,
    value: spy,
  })
  return spy
}
afterEach(() => {
  delete (HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView
})

const nearest = { block: 'nearest' }

test('66b-r3.3: after a 5xx the Web UI section Save is focused and scrolled into view, block nearest', async () => {
  await open({
    settingsPut: () => reply(502, { key: 'client-service-failed', args: [] }),
  })
  fireEvent.change(web.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23611' },
  })
  fireEvent.click(web.getByRole('button', { name: en('settings-web-save') }))
  const q = en('settings-web-move-bind-question', '23611', 'localhost, eno1')
  await web.findByText(q)
  const spy = spyScroll()
  fireEvent.click(
    web.getByRole('button', { name: en('settings-web-move-confirm') }),
  )
  await web.findByText(en('request-failed'))
  const save = web.getByRole('button', { name: en('settings-web-save') })
  await waitFor(() => expect(document.activeElement).toBe(save))
  expect(spy).toHaveBeenCalledWith(nearest)
  expect(spy.mock.contexts).toContain(save)
})

test('66b-r3.3: after a network failure the Web UI section Save is scrolled into view', async () => {
  await open({
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  fireEvent.change(web.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23611' },
  })
  fireEvent.click(web.getByRole('button', { name: en('settings-web-save') }))
  await web.findByText(
    en('settings-web-move-bind-question', '23611', 'localhost, eno1'),
  )
  const spy = spyScroll()
  fireEvent.click(
    web.getByRole('button', { name: en('settings-web-move-confirm') }),
  )
  await web.findByText(en('request-failed'))
  const save = web.getByRole('button', { name: en('settings-web-save') })
  await waitFor(() => expect(spy.mock.contexts).toContain(save))
  expect(spy).toHaveBeenCalledWith(nearest)
})

test('66b-r3.3: after a 5xx the Gateway section Save is focused and scrolled into view', async () => {
  await openGateway({
    settingsPut: () => reply(502, { key: 'client-service-failed', args: [] }),
  })
  fireEvent.change(gw.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23611' },
  })
  const spy = spyScroll()
  fireEvent.click(
    gw.getByRole('button', { name: en('settings-gateway-settings-save') }),
  )
  await gw.findByRole('alert')
  const save = gw.getByRole('button', {
    name: en('settings-gateway-settings-save'),
  })
  await waitFor(() => expect(document.activeElement).toBe(save))
  expect(spy).toHaveBeenCalledWith(nearest)
  expect(spy.mock.contexts).toContain(save)
})

test('66b-r3.3: after a network failure the Gateway section Save is focused and scrolled into view', async () => {
  await openGateway({
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  fireEvent.change(gw.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23611' },
  })
  const spy = spyScroll()
  fireEvent.click(
    gw.getByRole('button', { name: en('settings-gateway-settings-save') }),
  )
  await gw.findByText(en('request-failed'))
  const save = gw.getByRole('button', {
    name: en('settings-gateway-settings-save'),
  })
  await waitFor(() => expect(document.activeElement).toBe(save))
  expect(spy).toHaveBeenCalledWith(nearest)
  expect(spy.mock.contexts).toContain(save)
})

test('66b-r3.3: a refusal that names a field scrolls no Save into view', async () => {
  await open({
    settingsPut: () =>
      reply(422, {
        key: 'bind-interface-unknown',
        args: ['eno1'],
        field: 'web.listen',
      }),
  })
  fireEvent.change(web.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23611' },
  })
  fireEvent.click(web.getByRole('button', { name: en('settings-web-save') }))
  await web.findByText(
    en('settings-web-move-bind-question', '23611', 'localhost, eno1'),
  )
  const spy = spyScroll()
  fireEvent.click(
    web.getByRole('button', { name: en('settings-web-move-confirm') }),
  )
  await web.findByText(en('api-bind-interface-unknown', 'eno1'))
  const save = web.getByRole('button', { name: en('settings-web-save') })
  expect(spy.mock.contexts).not.toContain(save)
})
