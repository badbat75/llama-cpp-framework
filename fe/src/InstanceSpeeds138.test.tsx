// Brief 138 (fe/briefs/138-speeds-placement.md), slice PL3 and SH11g on the
// instance page: an instance's own live speeds. "138 SP138.n" is the brief's
// criterion n. The row is PL2's (NodeSpeeds138.test.tsx pins its figures);
// room and widths are the UX check's (states instance-speeds*).
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  navigate,
  quiet,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import {
  answer,
  C1,
  C2,
  figure,
  hasSection,
  historyLinks,
  I1,
  I2,
  instance,
  line,
  liveSwitch,
  names,
  note,
  paths,
  refusal,
  row,
  rows,
  section,
  show,
  speeds,
  SWIFT,
  tile,
} from './test/speeds.ts'
import { all, main, settle, step, text, type Obj } from './test/traffic.tsx'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  localStorage.clear()
  startAt('')
})

const read = (id: string) =>
  `/api/gateway/speeds?range=5m&instance=${id}&poll=1`
const busy = () =>
  answer([
    speeds({ prefill: line({ 58: 812 }), generation: line({ 58: 41.72 }) }),
  ])

type Options = BffOptions & { list?: Obj[] }
async function open({ list = [instance(I1)], ...options }: Options = {}) {
  const bff = fakeBff({
    instances: list as never,
    gatewaySpeeds: () => answer([speeds()]),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  navigate(`#/instances/${I1}`)
  for (let n = 0; n < 5; n++) await settle()
  return { bff }
}
type Page = Awaited<ReturnType<typeof open>>
const reads = (page: Page) =>
  page.bff.calls.filter((c) => c.path.startsWith('/api/gateway/speeds'))
const listReads = (page: Page) => page.bff.to('GET', '/api/instances').length
const follows = (a: Element, b: Element) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
const liveRow = () => section().querySelector('div.usage-updated')!

function swappable(first: () => Response | Promise<Response>) {
  const cell = { now: first, gatewaySpeeds: () => cell.now() }
  return cell
}

test.each(['active', 'inactive'])(
  '138 SP138.16: the section is right after the header, before Tags, for an instance that is %s',
  async (state) => {
    await open({ list: [instance(I1, { state })] })
    const header = main().querySelector('div.instance-header')!
    expect(header.nextElementSibling).toBe(section())
  },
)

test('138 SP138.17: h2 and history link, a row with Updated at and a Live updates switch of its own, the rows, the note', async () => {
  await open()
  expect(historyLinks()).toHaveLength(1)
  expect(section().contains(historyLinks()[0]!)).toBe(true)
  expect(liveRow().contains(liveSwitch())).toBe(true)
  expect(liveSwitch().checked).toBe(true)
  expect(text(liveRow())).toContain(en('node-usage-updated').split('{0}')[0])
  expect(liveRow().querySelector('time')).not.toBeNull()
  expect(follows(section().querySelector('h2')!, liveRow())).toBe(true)
  expect(follows(liveRow(), section().querySelector('ul.speed-list')!)).toBe(
    true,
  )
  expect(note()).toBe(en('speeds-live-note'))
})

test('138 SP138.17: before a good answer there is no Updated time', async () => {
  await open({ gatewaySpeeds: refusal(502, 'client-other') })
  expect(note()).toBe(en('speeds-live-failed'))
  expect(liveRow().querySelector('time')).toBeNull()
  expect(liveRow().contains(liveSwitch())).toBe(true)
})

test('138 SP138.17: Off stops the speeds reads alone, keeps the figures, and On reads at once; not remembered', async () => {
  const page = await open({ gatewaySpeeds: busy })
  fireEvent.click(liveSwitch())
  const [s, l] = [reads(page).length, listReads(page)]
  await step(20_000)
  expect(reads(page)).toHaveLength(s)
  expect(listReads(page), 'the state goes on').toBeGreaterThan(l)
  expect(figure('generation')).toBe(en('speeds-figure', '41.7'))
  fireEvent.click(liveSwitch())
  await step(250)
  expect(reads(page)).toHaveLength(s + 1)
  fireEvent.click(liveSwitch())
  navigate('#/node')
  await settle()
  navigate(`#/instances/${I1}`)
  for (let n = 0; n < 5; n++) await settle()
  expect(liveSwitch().checked).toBe(true)
})

test('138 SP138.18, .19: at arrival one read with instance= and poll=1; this instance’s rows, without the muted name line, the link words naming all', async () => {
  const page = await open({
    list: [instance(I1), instance(I2, { label: 'Right' })],
    gatewaySpeeds: () =>
      answer([speeds({ instances: [I1, I2], generation: line({ 59: 20 }) })]),
  })
  expect(reads(page).map((c) => c.path)).toEqual([read(I1)])
  expect(names()).toEqual([SWIFT])
  expect(row().querySelector(':scope > p.muted')).toBeNull()
  expect(text(row().querySelector('a'))).toContain(
    en('speeds-history-of', 'Left, Right'),
  )
  expect(figure('generation')).toBe(en('speeds-figure', '20.0'))
})

test.each<[string, Obj]>([['its instance stopped', { state: 'inactive' }]])(
  '138 SP138.18: a silent configuration with %s has no row',
  async (_n, o) => {
    await open({
      list: [instance(I1, o)],
      gatewaySpeeds: () =>
        answer([
          speeds(),
          speeds({ config: C2, name: 'Other', prefill: line({ 0: 100 }) }),
        ]),
    })
    expect(names()).toEqual(['Other'])
  },
)

test('138 SP138.18: a silent configuration that only another instance runs now has no row', async () => {
  await open({
    list: [
      instance(I1, { state: 'inactive' }),
      instance(I2, { label: 'Right' }),
    ],
    gatewaySpeeds: () =>
      answer([speeds({ instances: [I1, I2], current: [I1, I2] })]),
  })
  expect(rows()).toHaveLength(0)
})

test('138 SP138.19: then 5 s after each answer, never a second one while one is open', async () => {
  const cell = swappable(busy)
  const page = await open({ gatewaySpeeds: cell.gatewaySpeeds })
  await step(4750)
  expect(reads(page)).toHaveLength(1)
  const gate = deferred()
  cell.now = () => gate.promise
  await step(500)
  expect(reads(page)).toHaveLength(2)
  await step(12_000)
  expect(reads(page)).toHaveLength(2)
  cell.now = busy
  await act(async () => gate.resolve(busy()))
  await settle()
  await step(5000)
  expect(reads(page)).toHaveLength(3)
})

test('138 SP138.19: hidden, nothing is read; seen again, at once', async () => {
  const page = await open()
  show('hidden')
  await step(30_000)
  expect(reads(page)).toHaveLength(1)
  show('visible')
  await step(250)
  expect(reads(page)).toHaveLength(2)
})

test('138 SP138.19: the state and buttons do not wait; until the first answer one hidden row block with no figure, then the note', async () => {
  const gate = deferred()
  await open({ gatewaySpeeds: () => gate.promise })
  expect(main().querySelector('div.instance-header')).not.toBeNull()
  await step(500)
  const blocks = () => section().querySelectorAll('.speed[aria-hidden="true"]')
  expect(blocks()).toHaveLength(1)
  const block = blocks()[0]!
  expect(block.querySelectorAll('.speed-name .skeleton')).toHaveLength(1)
  expect(block.querySelectorAll('.speed-tile')).toHaveLength(2)
  expect(section().querySelectorAll('.skeleton')).toHaveLength(1)
  for (const kind of ['prefill', 'generation'])
    expect(text(block)).toContain(en(`speeds-${kind}`))
  expect(text(block)).not.toContain(en('speeds-figure-none'))
  expect(note()).toBe(en('speeds-live-note'))
  expect(follows(block, section().querySelector(':scope > p.muted')!)).toBe(
    true,
  )
  await act(async () => gate.resolve(busy()))
  await settle()
  expect(blocks()).toHaveLength(0)
  expect(rows()).toHaveLength(1)
})

test('138 design review: with no time yet the live row holds its place, an empty hidden paragraph of the time’s room', async () => {
  await open({ gatewaySpeeds: refusal(502, 'client-other') })
  const p = liveRow().querySelector(':scope > p')!
  expect(p, 'the place').not.toBeNull()
  expect(p.getAttribute('aria-hidden')).toBe('true')
  expect(p.childNodes).toHaveLength(0)
  const sheet = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  const rule = sheet.find(
    (r) => !r.inAt && r.selector === '.usage-updated > p:empty',
  )
  expect(declOf(rule?.body ?? '', 'flex')).toBe('0 0 11rem')
  expect(declOf(rule?.body ?? '', 'height')).toBe('1lh')
  // The waiting block is no list: the note keeps its room under it too.
  const under = sheet.find(
    (r) => !r.inAt && /^\.speed-list \+ p,\s*\.speed \+ p$/.test(r.selector),
  )
  expect(declOf(under?.body ?? '', 'margin-top')).toBe('var(--space-2)')
})

test('138 SP138.19: Off then On while a read is open starts no second read, and its answer is drawn', async () => {
  const gate = deferred()
  const page = await open({ gatewaySpeeds: () => gate.promise })
  fireEvent.click(liveSwitch())
  fireEvent.click(liveSwitch())
  await step(500)
  expect(reads(page)).toHaveLength(1)
  await act(async () => gate.resolve(busy()))
  await settle()
  expect(rows()).toHaveLength(1)
})

test('138 SP138.19: another instance’s page starts empty, and an answer for the previous one is dropped', async () => {
  const gate = deferred()
  let calls = 0
  await open({
    list: [instance(I1), instance(I2, { label: 'Right' })],
    gatewaySpeeds: () => (calls++ === 0 ? gate.promise : answer([])),
  })
  navigate(`#/instances/${I2}`)
  for (let n = 0; n < 5; n++) await settle()
  await act(async () => gate.resolve(busy()))
  await settle()
  expect(hasSection()).toBe(true)
  expect(rows()).toHaveLength(0)
  expect(note()).toBe(en('speeds-live-none'))
})

test('138 SP138.20: with no observer the section stays: speeds-unavailable, no link, row or Switch; asked again 30 s later at the soonest', async () => {
  const page = await open({
    gatewaySpeeds: refusal(503, 'metrics-unavailable'),
  })
  expect(note()).toBe(en('speeds-unavailable'))
  expect(historyLinks()).toHaveLength(0)
  expect(rows()).toHaveLength(0)
  expect(section().querySelector('[role="switch"]')).toBeNull()
  await step(29_000)
  expect(reads(page)).toHaveLength(1)
  await step(7000)
  expect(reads(page)).toHaveLength(2)
})

test('138 SP138.20: an observer gone after a good answer takes the rows and drawings away', async () => {
  const cell = swappable(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  expect(rows()).toHaveLength(1)
  cell.now = refusal(503, 'metrics-unavailable')
  await step(5000)
  expect(note()).toBe(en('speeds-unavailable'))
  expect(rows()).toHaveLength(0)
})

test('138 SP138.20: once stopped the rows leave with their last points, then speeds-live-none', async () => {
  const cell = swappable(() =>
    answer([speeds({ prefill: line({ 0: 100 }), current: [] })]),
  )
  await open({
    list: [instance(I1, { state: 'inactive' })],
    gatewaySpeeds: cell.gatewaySpeeds,
  })
  expect(rows()).toHaveLength(1)
  cell.now = () => answer([])
  await step(5000)
  expect(rows()).toHaveLength(0)
  expect(note()).toBe(en('speeds-live-none'))
})

test('138 SP138.20: a later failure keeps the drawing with no figure', async () => {
  const cell = swappable(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  cell.now = refusal(502, 'client-other')
  await step(5000)
  expect(note()).toBe(en('speeds-live-failed'))
  expect(paths(tile('generation'))).toHaveLength(1)
  expect(figure('generation')).toBe('')
})

test.each([
  ['401', refusal(401, 'session-required')],
  ['403', refusal(403, 'session-not-administrator')],
])(
  '138 SP138.20: %s to the speeds read changes nothing of the page: no sign-in page, the unsaved edit and the drawings kept, speeds-live-failed, asked again',
  async (_name, fail) => {
    const cell = swappable(busy)
    const page = await open({ gatewaySpeeds: cell.gatewaySpeeds })
    fireEvent.click(
      screen.getByRole('button', { name: en('instance-name-edit') }),
    )
    const field = () =>
      screen.getByRole<HTMLInputElement>('textbox', {
        name: en('instance-name-label'),
      })
    fireEvent.change(field(), { target: { value: 'Unsaved' } })
    cell.now = fail
    await step(5250)
    expect(reads(page)).toHaveLength(2)
    expect(document.querySelector('input[type="password"]')).toBeNull()
    expect(field().value).toBe('Unsaved')
    expect(paths(tile('generation'))).toHaveLength(1)
    expect(note()).toBe(en('speeds-live-failed'))
    await step(5000)
    expect(reads(page)).toHaveLength(3)
  },
)

test('138 SP138.19: leaving the instance page stops its reads', async () => {
  const page = await open({ gatewaySpeeds: busy })
  const own = () =>
    reads(page).filter((c) => c.path.includes('instance=')).length
  expect(own()).toBe(1)
  navigate('#/')
  await settle()
  await step(30_000)
  expect(own()).toBe(1)
})

test('138 SP138.21: Tab goes Start at boot, Speed history, Live updates, the rows, then Tags', async () => {
  await open()
  await step(500)
  const stops = all('a[href], button, input, select, textarea, [tabindex]')
  const boot = main().querySelector<HTMLElement>(
    'div.instance-header input[type="checkbox"]',
  )!
  expect(boot, 'Start at boot').not.toBeNull()
  const at = stops.indexOf(boot)
  expect(stops.slice(at + 1, at + 4)).toEqual([
    historyLinks()[0],
    liveSwitch(),
    row().querySelector('a'),
  ])
  expect(stops[at + 4]!.closest('.speed, div.instance-header')).toBeNull()
  expect(follows(row(), stops[at + 4]!)).toBe(true)
})

test('138 SP138.21: an answer moves no focus and announces nothing', async () => {
  const cell = swappable(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  const a = row().querySelector('a')!
  a.focus()
  const said = () => all('[role="status"], [role="alert"]').map((e) => text(e))
  const before = said()
  cell.now = () => answer([speeds({ generation: line({ 58: 50 }) })])
  await step(5000)
  expect(figure('generation')).toBe(en('speeds-figure', '50.0'))
  expect(document.activeElement).toBe(a)
  expect(said()).toEqual(before)
})

test('138 SP138.23: an active instance in no current is named after the note; another instance’s is not', async () => {
  await open({
    list: [instance(I1), instance(I2, { label: 'Right' })],
    gatewaySpeeds: () => answer([]),
  })
  expect(text(section())).toContain(en('speeds-not-yet', 'Left'))
  expect(text(section())).not.toContain(en('speeds-not-yet', 'Right'))
})

test('138 SP138.24: unread: a notice between the Switch row and the rows, and the silent row shows no figure', async () => {
  await open({ gatewaySpeeds: () => answer([speeds({ config: C1 })], [I1]) })
  const p = section().querySelector('p.notice')!
  expect(p, 'the notice').not.toBeNull()
  expect(text(p)).toBe(en('speeds-unread', 'Left'))
  expect(follows(liveRow(), p)).toBe(true)
  expect(follows(p, section().querySelector('ul')!)).toBe(true)
  expect(figure('prefill')).toBe('')
  expect(text(section())).not.toContain(en('speeds-not-yet', 'Left'))
})
