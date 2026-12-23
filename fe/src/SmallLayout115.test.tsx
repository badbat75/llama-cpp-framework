// Brief 115 (fe/briefs/115-small-layout.md), CT115.1 to CT115.7. Names: `115 CT115.n:`.
// A: the Configurations table's row buttons stack below 480 px (the stylesheet
// is read as text, as jsdom lays nothing out). B: the Strata mark on an Overview
// tile. C: the add form scrolls into view once when the + opens it.
// The layout probes (positions, sizes, the viewport) are the UX check's:
// `configurations-actions-stacked`, `strata-tile-mark` and `add-form-in-view`.
import {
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
import { instanceProfileHref } from './route.ts'
import {
  deferred,
  en,
  fakeBff,
  held,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The stylesheet, as rules with the media block they sit in ──────────────

type Rule = { sel: string; body: string; at: number; media: string | null }

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, (c) => ' '.repeat(c.length))

/** Every rule with its offset and the media query that holds it (one level). */
function rules(): Rule[] {
  const out: Rule[] = []
  const walk = (from: number, to: number, media: string | null) => {
    let i = from
    while (i < to) {
      const open = CSS.indexOf('{', i)
      if (open < 0 || open >= to) return
      let depth = 1
      let j = open + 1
      while (j < to && depth > 0) {
        if (CSS[j] === '{') depth++
        else if (CSS[j] === '}') depth--
        j++
      }
      const head = CSS.slice(i, open).trim()
      if (head.startsWith('@media')) walk(open + 1, j - 1, head)
      else if (!head.startsWith('@'))
        out.push({
          sel: head.replace(/\s+/g, ' '),
          body: CSS.slice(open + 1, j - 1),
          at:
            i +
            (CSS.slice(i, open).length - CSS.slice(i, open).trimStart().length),
          media,
        })
      i = j
    }
  }
  walk(0, CSS.length, null)
  return out
}

/** The value of `prop` in a body, whitespace collapsed; undefined when absent. */
function prop(body: string, name: string): string | undefined {
  const m = new RegExp(`(?:^|[;{\\s])${name}\\s*:\\s*([^;]+)`).exec(body)
  return m?.[1]?.trim().replace(/\s+/g, ' ')
}

const STACK = '.instance-profile-models td:last-child > button.ot-another'
const BASE = '.instance-profile-models .ot-add.ot-another'

test('115 CT115.1: the stylesheet stacks the copy button below 480 px, in the max-width: 479px block, as a flex box with the minus 8 px under it and the auto margin pushing it to the right edge', () => {
  const all = rules()
  const hit = all.filter((r) =>
    r.sel
      .split(',')
      .map((s) => s.trim())
      .includes(STACK),
  )
  expect(hit, 'one rule for the stacked copy button').toHaveLength(1)
  const rule = hit[0]!
  expect(rule.media).toMatch(/^@media\s*\(max-width:\s*479px\)$/)
  expect(prop(rule.body, 'display')).toBe('flex')
  expect(prop(rule.body, 'margin')).toBe('0 0 var(--space-2) auto')
})

test('115 CT115.1: the stacking rule comes after its base rule, so it wins the cascade, and the base rule stays outside any media block (side by side from 480 px)', () => {
  const all = rules()
  const base = all.filter((r) => r.sel === BASE)
  expect(base, 'the base rule of 88.12').toHaveLength(1)
  expect(base[0]!.media, 'the base rule holds at every width').toBeNull()
  expect(prop(base[0]!.body, 'margin-inline-end')).toBe('var(--space-2)')
  const stack = all.find((r) =>
    r.sel
      .split(',')
      .map((s) => s.trim())
      .includes(STACK),
  )
  expect(stack, 'the stacking rule').toBeTruthy()
  expect(stack!.at, 'after the base rule').toBeGreaterThan(base[0]!.at)
})

test('115 CT115.3: the base rule keeps no flex or block display of its own, so from 480 px the pair stays on one line', () => {
  const base = rules().find((r) => r.sel === BASE)!
  expect(prop(base.body, 'display')).toBeUndefined()
})

// ── B: the Strata mark ─────────────────────────────────────────────────────

const MOUNTAIN = 'm8 3 4 8 5-5 5 15H2L8 3z'

function engineLines(): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>('li.tile .tile-engine')]
}

async function overview(engines: string[]) {
  const gate = held()
  fakeBff({
    instances: engines.map((engine, n) => ({
      id: `i${n}`,
      engine,
      state: n === 0 ? 'active' : 'inactive',
    })),
    boot: { read: () => gate.answer() },
  })
  render(<App />)
  await screen.findByRole('heading', { level: 2, name: en('instances-title') })
  await waitFor(() =>
    expect(document.querySelectorAll('li.tile')).toHaveLength(engines.length),
  )
}

beforeEach(() => startAt(''))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  delete (HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView
  startAt('')
})

test('115 CT115.4: a Strata tile\u2019s engine line starts with the decorative mountain icon, then the unchanged words', async () => {
  await overview(['llama.cpp', 'strata'])
  const lines = engineLines()
  expect(lines.map((l) => l.textContent)).toEqual([
    en('instance-engine', 'llama.cpp'),
    en('instance-engine', 'Strata'),
  ])
  const line = lines[1]!
  const icon = line.firstElementChild
  expect(icon, 'an element first').not.toBeNull()
  expect(line.firstChild, 'the icon is the first node, before the words').toBe(
    icon,
  )
  expect(icon!.tagName.toLowerCase()).toBe('svg')
  expect(icon!.getAttribute('class')).toBe('icon')
  expect(icon!.getAttribute('aria-hidden')).toBe('true')
  expect(icon!.getAttribute('focusable')).toBe('false')
  expect(
    [...icon!.children].map((c) => [
      c.tagName.toLowerCase(),
      c.getAttribute('d'),
    ]),
    'the one path of lucide mountain',
  ).toEqual([['path', MOUNTAIN]])
  expect(
    line.children,
    'only the icon, no wrapper around the words',
  ).toHaveLength(1)
})

test('115 CT115.4: a llama.cpp tile\u2019s line has no icon, and an engine that is neither keeps its line without one', async () => {
  await overview(['llama.cpp', 'strata', 'vllm'])
  const lines = engineLines()
  expect(lines).toHaveLength(3)
  expect(lines[0]!.querySelector('svg')).toBeNull()
  expect(lines[1]!.querySelector('svg')).not.toBeNull()
  expect(lines[2]!.querySelector('svg')).toBeNull()
})

test('115 CT115.5: the line lays icon and words out as a centred flex row with an 8 px gap, after the .tile-engine rule', () => {
  const all = rules()
  const base = all.find((r) => r.sel === '.tile-engine')
  const mark = all.filter((r) => r.sel === '.tile-engine:has(> .icon)')
  expect(base, 'the engine line rule').toBeTruthy()
  expect(mark, 'one rule for the marked line').toHaveLength(1)
  expect(mark[0]!.media).toBeNull()
  expect(mark[0]!.at).toBeGreaterThan(base!.at)
  expect(prop(mark[0]!.body, 'display')).toBe('flex')
  expect(prop(mark[0]!.body, 'align-items')).toBe('center')
  expect(prop(mark[0]!.body, 'gap')).toBe('var(--space-2)')
})

// ── C: the add form scrolls into view ──────────────────────────────────────

const PROFILE = '8af019de'
const LISTED = '1ffa699d'
const UNNAMED = '5b0a73d9'
const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]
const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { p1: 'A' },
  model: { [LISTED]: 'Qwen4', m1: 'M1' },
}
const POOL: InstanceProfile[] = [
  { id: 'p1', server: 'default', models: ['m1'], usedBy: [] },
]

function poolRow(id: string): ModelProfile {
  return {
    id,
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    usedBy: [],
    model: `/m/${id}.gguf`,
  }
}

async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: LISTED, keys: 0 }],
        usedBy: [],
        revision: 'r1',
      }),
    serverProfiles: SERVERS,
    modelProfiles: [poolRow(LISTED)],
    profileNames: NAMES,
    ...options,
  })
  startAt(instanceProfileHref(PROFILE))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const plus = await within(main).findByRole('button', {
    name: en('instance-profile-models-add'),
  })
  return { main, plus }
}

function spyScroll() {
  const spy = vi.fn()
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true,
    writable: true,
    value: spy,
  })
  return spy
}

const nearest = { block: 'nearest' }

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

const gate = () => deferred()

const branches: { name: string; options: () => BffOptions }[] = [
  { name: 'select', options: () => ({}) },
  { name: 'add-none', options: () => ({ modelProfiles: [] }) },
  {
    name: 'names-failed',
    options: () => ({ modelProfiles: [poolRow(UNNAMED)] }),
  },
  {
    name: 'read failed',
    options: () => ({
      modelProfiles: () => reply(500, { key: 'request-failed', args: [] }),
    }),
  },
  {
    name: 'loading',
    options: () => {
      const g = gate()
      return { modelProfiles: () => g.promise }
    },
  },
]

test.each(branches)(
  '115 CT115.6: the + scrolls the opened $name form into view once, nearest, on the form itself',
  async ({ options }) => {
    const spy = spyScroll()
    const { main, plus } = await loaded(options())
    spy.mockClear()
    press(plus)
    const form = await within(main).findByRole('form', {
      name: en('instance-profile-models-add-title'),
    })
    expect(spy).toHaveBeenCalledTimes(1)
    expect(spy).toHaveBeenCalledWith(nearest)
    expect(spy.mock.contexts[0], 'on the form').toBe(form)
  },
)

test('115 CT115.6: the focus stays on the + after the scroll (83.1)', async () => {
  spyScroll()
  const { main, plus } = await loaded()
  press(plus)
  await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  await waitFor(() => expect(document.activeElement).toBe(plus))
})

test('115 CT115.6: no later change of the open form scrolls again (the names arriving, a read settling)', async () => {
  const g = gate()
  const spy = spyScroll()
  const { main, plus } = await loaded({ modelProfiles: () => g.promise })
  spy.mockClear()
  press(plus)
  const form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  g.resolve(reply(200, [poolRow(LISTED)]))
  await within(form).findByRole('combobox')
  expect(spy).toHaveBeenCalledTimes(1)
})

test('115 CT115.6: a second press of the + while the form is open does nothing and scrolls nothing (81.8)', async () => {
  const spy = spyScroll()
  const { main, plus } = await loaded()
  spy.mockClear()
  press(plus)
  await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  press(plus)
  expect(spy).toHaveBeenCalledTimes(1)
  expect(
    within(main).getAllByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
  ).toHaveLength(1)
})

test('115 CT115.6: Cancel and Escape close the form with no scroll call, the focus back on the + (88.28)', async () => {
  const spy = spyScroll()
  const { main, plus } = await loaded()
  press(plus)
  let form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  spy.mockClear()
  fireEvent.click(
    within(form).getByRole('button', { name: en('confirm-cancel') }),
  )
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
  ).toBeNull()
  expect(spy).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(plus)

  press(plus)
  form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  spy.mockClear()
  fireEvent.keyDown(within(form).getByRole('combobox'), { key: 'Escape' })
  expect(
    within(main).queryByRole('form', {
      name: en('instance-profile-models-add-title'),
    }),
  ).toBeNull()
  expect(spy).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(plus)
})

test('115 CT115.6: opening it again after a Cancel scrolls again, once', async () => {
  const spy = spyScroll()
  const { main, plus } = await loaded()
  press(plus)
  const form = await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  fireEvent.click(
    within(form).getByRole('button', { name: en('confirm-cancel') }),
  )
  spy.mockClear()
  press(plus)
  await within(main).findByRole('form', {
    name: en('instance-profile-models-add-title'),
  })
  expect(spy).toHaveBeenCalledTimes(1)
})

test('115 CT115.6: the page sets no scroll-behavior, so the jump is instant', () => {
  expect(CSS).not.toMatch(/scroll-behavior\s*:\s*(?!auto)/)
})
