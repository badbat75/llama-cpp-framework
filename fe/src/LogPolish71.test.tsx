// fe/src/LogPolish71.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part A: the design review's fixes
// (D1 to D6, LG.35, LG.37) and the user's decision "keep pills, tighter"
// (2026-12-12). The sheet is read as text (jsdom applies none), as in
// LogPicker71a.test.ts; the markup is rendered with the LogScreen71a helpers'
// pattern. Not pinned (the designer's call): LG.36 borders, LG.38 line spacing.
// Assumed names the brief leaves open: `.logs-skeleton` (the pending box's
// placeholder) and `.logs-message` (the tail's refusal paragraph).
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

/** A selector's specificity [ids, classes+attrs+pseudo-classes, types]. */
function specificity(sel: string): [number, number, number] {
  const s = sel.replace(/::?[\w-]+\([^)]*\)/g, ':x')
  const ids = (s.match(/#[\w-]+/g) ?? []).length
  const cls =
    (s.match(/\.[\w-]+/g) ?? []).length +
    (s.match(/\[[^\]]*\]/g) ?? []).length +
    (s.match(/:(?!:)[\w-]+/g) ?? []).length
  const types = (
    s
      .replace(/\[[^\]]*\]|[.#:][\w-]+/g, ' ')
      .match(/(^|[\s>+~])[a-z][\w-]*/gi) ?? []
  ).length
  return [ids, cls, types]
}
const cmp = (a: number[], b: number[]) => {
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return a[i]! - b[i]!
  return 0
}

// ── D2: reflow at 200% ───────────────────────────────────────────────────

test('71 D2: the picker items may shrink: .logs-picker li has min-width 0 and max-width min(16rem, 100%)', () => {
  const li = decls(top('.logs-picker li'))
  expect(has(li, 'min-width', '0')).toBe(true)
  expect(has(li, 'max-width', 'min\\(16rem,\\s*100%\\)')).toBe(true)
})

test('71 D2: .logs-pick is display block and carries no max-width of its own (the li holds it)', () => {
  const pick = decls(top('.logs-pick'))
  expect(has(pick, 'display', 'block')).toBe(true)
  expect(pick).not.toMatch(/(^|[;\s])max-width\s*:/)
})

// ── D3: forced colours ───────────────────────────────────────────────────

test('71 D3: the forced-colours rule for the current pill wins the cascade over the base rule', () => {
  const base = RULES.filter(
    (r) =>
      r.at.length === 0 &&
      r.sels.some((s) => /\.logs-pick\[aria-current/.test(s)),
  )
  const forced = RULES.filter(
    (r) =>
      r.at.some((h) => /forced-colors:\s*active/.test(h)) &&
      r.sels.some((s) => /\.logs-pick\[aria-current/.test(s)),
  )
  expect(base.length, 'a base rule').toBeGreaterThan(0)
  expect(forced.length, 'a forced rule').toBeGreaterThan(0)
  const best = (rs: Rule[]) =>
    rs
      .flatMap((r) =>
        r.sels
          .filter((s) => /\.logs-pick\[aria-current/.test(s))
          .map((s) => ({ spec: specificity(s), order: r.order })),
      )
      .sort((a, b) => cmp(b.spec, a.spec) || b.order - a.order)[0]!
  const b = best(base)
  const f = best(forced)
  const c = cmp(f.spec, b.spec)
  expect(c > 0 || (c === 0 && f.order > b.order)).toBe(true)
})

// ── D1: the pills look like the nav's ────────────────────────────────────

test('71 D1: a pill has the text colour and no underline at rest; the underline only on :hover', () => {
  const pick = decls(top('.logs-pick'))
  expect(has(pick, 'color', 'var\\(--text\\)')).toBe(true)
  expect(has(pick, 'text-decoration', 'none')).toBe(true)
  const hover = RULES.filter(
    (r) => r.at.length === 0 && r.sels.some((s) => /\.logs-pick:hover/.test(s)),
  )
  expect(hover.length, 'a :hover rule').toBeGreaterThan(0)
  expect(decls(hover)).toMatch(/text-decoration\s*:\s*underline/)
})

test('71 D1: the current pill keeps --accent', () => {
  const cur = decls(top('.logs-pick[aria-current]'))
  expect(has(cur, 'color', 'var\\(--accent\\)')).toBe(true)
})

// ── D4 and "keep pills, tighter" ─────────────────────────────────────────

test('71 D4: a pill pads --space-1 --space-3 and stays 32 px high', () => {
  const pick = decls(top('.logs-pick'))
  expect(has(pick, 'padding', 'var\\(--space-1\\) var\\(--space-3\\)')).toBe(
    true,
  )
  expect(has(pick, 'min-height', '32px')).toBe(true)
})

// ── D5: the skeleton has the box's size ──────────────────────────────────

test('71 D5: the box height is shared: .logs-skeleton has the same height as .logs-box', () => {
  const height = /(^|[;\s])height\s*:\s*([^;]+);/
  const boxH = decls(top('.logs-box')).match(height)?.[2]?.trim()
  expect(boxH, 'the box sets a height').toBeTruthy()
  const skel = decls(top('.logs-skeleton'))
  expect(skel.match(height)?.[2]?.trim()).toBe(boxH)
})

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
  await screen.findByRole('button', { name: en('session-sign-out') })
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
    name: en('instance-show-log'),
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

test('71 LG.35: .logs-box is an inline-size container', () => {
  expect(has(decls(top('.logs-box')), 'container-type', 'inline-size')).toBe(
    true,
  )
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

// ── LG.37: the refusal under the picker ──────────────────────────────────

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
    name: en('instance-show-log'),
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
    name: en('instance-show-log'),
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
