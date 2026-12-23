// fe/src/LogPolish71.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part A: the design review's fixes
// that brief 129 keeps (D5, D6, LG.35, LG.37); the picker's went with it. The
// sheet is read as text (jsdom applies none). Assumed names the brief leaves
// open: `.logs-skeleton` (the pending box's placeholder) and `.logs-message`
// (the tail's refusal paragraph).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  INSTANCES,
  en,
  fakeBff,
  held,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { fakeStream } from './test/stream.ts'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

// ── The sheet: every rule with the at-rule headers around it, in order ────

type Rule = { sels: string[]; body: string; at: string[]; order: number }

function parse(css: string): Rule[] {
  const rules: Rule[] = []
  const stack: string[] = []
  let buf = ''
  let order = 0
  for (const ch of css) {
    if (ch === '{') {
      stack.push(buf.trim())
      buf = ''
    } else if (ch === '}') {
      const head = stack.pop() ?? ''
      if (
        (!head.startsWith('@') && buf.trim() !== '') ||
        (!head.startsWith('@') && head !== '')
      ) {
        rules.push({
          sels: head.split(',').map((s) => s.trim().replace(/\s+/g, ' ')),
          body: buf,
          at: stack.filter((h) => h.startsWith('@')),
          order: order++,
        })
      }
      buf = ''
    } else buf += ch
  }
  return rules
}

const RULES = parse(CSS)
const top = (sel: string) =>
  RULES.filter((r) => r.at.length === 0 && r.sels.includes(sel))
const decls = (rules: Rule[]) => rules.map((r) => r.body).join('\n')
const has = (body: string, name: string, value: string) =>
  new RegExp(`(^|[;\\s])${name}\\s*:\\s*${value}\\s*(;|$)`).test(body)

// ── Rendering ────────────────────────────────────────────────────────────

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

function withLogs(
  answer: () => Response | Promise<Response>,
  options: BffOptions = {},
) {
  const inner = fakeBff(options).fetch
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      if (path.endsWith('/stream'))
        return Promise.resolve(fakeStream().respond(init))
      return Promise.resolve(answer())
    }),
  )
}

const LINES = [{ time: '2026-12-11T09:30:01Z', text: 'a line' }]
const main = () => screen.getByRole('main')

async function open(
  hash: string,
  answer: () => Response | Promise<Response>,
  options: BffOptions = {},
) {
  startAt(hash)
  withLogs(answer, options)
  render(<App />)
  await waitFor(() => expect(document.querySelector('main h1')).not.toBeNull())
}

test('71 D5: while the tail is pending the skeleton is .logs-skeleton, not the generic .skeleton-box', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const h = held()
  await open('#/logs/manager', () => h.answer())
  await screen.findByText(en('logs-loading'))
  await act(async () => {
    await vi.advanceTimersByTimeAsync(310)
  })
  expect(
    document.querySelector('.logs-skeleton'),
    'the box-sized one',
  ).not.toBeNull()
  expect(document.querySelector('.skeleton-box')).toBeNull()
  await act(async () => {
    h.resolve(reply(200, { lines: LINES, cursor: 'c1', truncated: false }))
  })
  await waitFor(() =>
    expect(document.querySelector('.logs-box')).not.toBeNull(),
  )
  expect(document.querySelector('.logs-skeleton')).toBeNull()
})

// ── D6: the Show log link ────────────────────────────────────────────────

test('71 D6 (amended by 120 FU120.6): the Show log link is .instance-show-log, laid out inline-flex, centred, --space-2 gap, and no longer carries --space-3 above (it is on the state line)', () => {
  const link = decls(top('.instance-show-log'))
  expect(has(link, 'display', 'inline-flex')).toBe(true)
  expect(has(link, 'align-items', 'center')).toBe(true)
  expect(has(link, 'gap', 'var\\(--space-2\\)')).toBe(true)
  expect(has(link, 'margin-top', 'var\\(--space-3\\)')).toBe(false)
})

test('71 D6 (amended by 120 FU120.6): on the instance page the link is on the state line: after the state, before the run buttons, so never between Remove and its reason', async () => {
  await open(
    '#/instances/coder',
    () => reply(200, { lines: LINES, cursor: 'c1', truncated: false }),
    {
      instances: [{ ...INSTANCES[1]!, state: 'active', removable: true }],
    },
  )
  const link = await within(main()).findByRole('link', {
    name: `${en('instance-show-log')} ${en('logs-opens-window')}`,
  })
  expect(link.classList.contains('instance-show-log')).toBe(true)
  const state = main().querySelector('.instance-state')!
  expect(
    state.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after the state',
  ).toBeTruthy()
  const start = within(main()).getByRole('button', { name: en('run-start') })
  expect(
    start.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_PRECEDING,
    'before the run buttons',
  ).toBeTruthy()
  expect(
    state.contains(link),
    'a sibling of the state paragraph, not inside it',
  ).toBe(false)
})

// ── LG.35: the time stacks only at large text ────────────────────────────

test("71 LG.35 (amended by 129 D4): the window's main is the inline-size container, not .logs-box, which WebKit threw to the top on a width change", () => {
  const container = (sel: string) =>
    has(decls(top(sel)), 'container-type', 'inline-size')
  expect(container('main:has(> .logs-bar)')).toBe(true)
  expect(container('.logs-box')).toBe(false)
})

test('129 D4: below 45em the Download keeps to the right end of its row', async () => {
  await open('#/logs/manager', () =>
    reply(200, { lines: LINES, cursor: null, truncated: false }),
  )
  const button = await within(main()).findByRole('button', {
    name: en('logs-download'),
  })
  const bar = main().querySelector('.logs-bar')!
  let item: Element = button
  while (item.parentElement !== bar) item = item.parentElement!
  const rules = RULES.filter(
    (r) =>
      r.at.some((h) => /max-width:\s*44\.99875em|width\s*<\s*45em/.test(h)) &&
      has(r.body, 'margin-left', 'auto') &&
      r.sels.some((s) => item.matches(s) || button.matches(s)),
  )
  expect(rules.length, 'a margin-left: auto rule below 45em').toBeGreaterThan(0)
})

test('71 LG.35: under @container (width < 16rem) a .log-line is one column with no gap', () => {
  const rules = RULES.filter(
    (r) =>
      r.sels.includes('.log-line') &&
      r.at.some((h) => /^@container\s*\(\s*width\s*<\s*16rem\s*\)$/.test(h)),
  )
  expect(rules.length, 'a container rule for .log-line').toBeGreaterThan(0)
  const body = decls(rules)
  expect(
    has(body, 'grid-template-columns', '(1fr|minmax\\(0,\\s*1fr\\))'),
  ).toBe(true)
  expect(has(body, 'gap', '0(px)?')).toBe(true)
})

// ── LG.37: the refusal in the box's place ──────────────────────────────────

test('71 LG.37: the refusal paragraph is .logs-message, with --space-4 above like the toolbar', async () => {
  await open('#/logs/manager', () =>
    reply(503, { key: 'log-unavailable', args: [] }),
  )
  const p = (
    await within(main()).findByText(en('api-log-unavailable'))
  ).closest('p')!
  expect(p.classList.contains('logs-message')).toBe(true)
  expect(
    has(decls(top('.logs-message')), 'margin-top', 'var\\(--space-4\\)'),
  ).toBe(true)
})

// ── 120 FU120.6: the link is on the state line ──────────────────────────

test('120 FU120.6: after Edit name and the address, the Show log link follows the state paragraph, and p.instance-failure stays right under that row, then the run group', async () => {
  await open(
    '#/instances/coder',
    () => reply(200, { lines: LINES, cursor: 'c1', truncated: false }),
    {
      instances: [
        {
          ...INSTANCES[1]!,
          state: 'failed',
          failure: { key: 'instance-failed-exit-code', args: ['1'] },
        } as (typeof INSTANCES)[number],
      ],
    },
  )
  const link = await within(main()).findByRole('link', {
    name: `${en('instance-show-log')} ${en('logs-opens-window')}`,
  })
  const state = main().querySelector('p.instance-state')!
  const start = within(main()).getByRole('button', { name: en('run-start') })
  const follows = (a: Element, b: Element) =>
    (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
  expect(follows(state, link)).toBe(true)
  expect(follows(link, start)).toBe(true)
  expect(state.contains(link)).toBe(false)
  const failure = main().querySelector('p.instance-failure')
  expect(failure, 'the failed instance shows its reason').not.toBeNull()
  expect(follows(link, failure!), 'the failure line stays after the row').toBe(
    true,
  )
  expect(
    failure!.previousElementSibling?.contains(link),
    'right under the row that holds the link',
  ).toBe(true)
})

test('120 FU120.6: the link and the state paragraph share one wrapping row element, with --space-4 between them in the sheet', async () => {
  await open('#/instances/coder', () =>
    reply(200, { lines: LINES, cursor: 'c1', truncated: false }),
  )
  const link = await within(main()).findByRole('link', {
    name: `${en('instance-show-log')} ${en('logs-opens-window')}`,
  })
  const state = main().querySelector('p.instance-state')!
  expect(link.parentElement, 'a row holds both').toBe(state.parentElement)
  const row = state.parentElement!
  expect(
    row.classList.contains('instance-header'),
    'not the whole header',
  ).toBe(false)
  const rules = RULES.filter((r) =>
    r.sels.some((sel) =>
      row.classList.length
        ? [...row.classList].some((c) => sel === `.${c}`)
        : false,
    ),
  )
  const body = decls(rules)
  expect(has(body, 'display', 'flex')).toBe(true)
  expect(has(body, 'flex-wrap', 'wrap')).toBe(true)
  expect(has(body, '(column-)?gap', '.*var\\(--space-4\\)')).toBe(true)
})
