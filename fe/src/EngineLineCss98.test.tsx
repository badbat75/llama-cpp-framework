// Brief 98.7 at the wide widths (the designer's review of S7wa): the engine second
// line of the server profiles list and of the instance profiles list is the name
// cell's muted line, and index.css hides `td:first-child .muted` wherever a Tags or
// count column shows. The line therefore carries its own class, `engine-line`,
// which no rule may hide: this file reads index.css as text (as HearthH10.test.ts
// does) and checks every rule that sets display: none against the line as the list
// renders it, classes included. The line is drawn without `muted`: its colour is
// the line's own rule (`color: var(--muted)`). jsdom draws no boxes, so the widths
// are the UX check's; the cascade is pinned here.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  ENGINES_TWO,
  fakeBff,
  startAt,
  stubDialog,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** Every `selector { body }` of the sheet, the at-rule preludes left out. */
function rules(css: string): { selector: string; body: string }[] {
  const out: { selector: string; body: string }[] = []
  const re = /([^{}]+)\{([^{}]*)\}/g
  let m: RegExpExecArray | null
  while ((m = re.exec(css)) !== null)
    out.push({ selector: m[1]!.trim(), body: m[2]! })
  return out
}

/** One attribute part of a compound: `[name]`, or `[name<op>value]` with the
 *  operator `=`, `~=`, `|=`, `^=`, `$=` or `*=`, the value quoted or bare. */
const ATTR =
  /\[\s*([\w-]+)\s*(?:([~|^$*]?=)\s*(?:"([^"]*)"|'([^']*)'|([^\]\s]*)))?\s*\]/g

/** Whether the attribute `name` of `el` passes the part's operator and value. */
function attrMatches(
  el: Element,
  name: string,
  op?: string,
  value?: string,
): boolean {
  const have = el.getAttribute(name)
  if (op === undefined) return have !== null
  if (have === null) return false
  const v = value ?? ''
  switch (op) {
    case '=':
      return have === v
    case '~=':
      return have.split(/\s+/).includes(v)
    case '|=':
      return have === v || have.startsWith(`${v}-`)
    case '^=':
      return have.startsWith(v)
    case '$=':
      return have.endsWith(v)
    case '*=':
      return have.includes(v)
    default:
      return false
  }
}

/** Whether the last compound of `selector` matches `el`: its tag, its classes,
 *  its id and its attributes (every operator of CSS attribute selectors), each
 *  judged against the element as drawn. Ancestors are not checked: the match is
 *  wider than the cascade, so a hiding rule is never missed. */
function lastCompoundMatches(selector: string, el: Element): boolean {
  const parts = selector
    .split(',')
    .map((p) => p.trim())
    .filter(Boolean)
  return parts.some((part) => {
    const compound =
      part
        .split(/\s*[>+~]\s*|\s+/)
        .filter(Boolean)
        .pop() ?? ''
    const attrs = [...compound.matchAll(ATTR)]
    const bare = compound
      .replace(ATTR, '')
      .replace(/::?[\w-]+(\([^)]*\))?/g, '')
    const tag = /^[a-zA-Z][\w-]*/.exec(bare)?.[0]
    if (tag !== undefined && tag.toLowerCase() !== el.tagName.toLowerCase())
      return false
    const classes = [...bare.matchAll(/\.([\w-]+)/g)].map((c) => c[1]!)
    if (!classes.every((c) => el.classList.contains(c))) return false
    const ids = [...bare.matchAll(/#([\w-]+)/g)].map((c) => c[1]!)
    if (!ids.every((id) => el.id === id)) return false
    return attrs.every((a) =>
      attrMatches(el, a[1]!, a[2], a[3] ?? a[4] ?? a[5]),
    )
  })
}

/** The selectors of the sheet that set display: none and reach `el`. */
function hidingRules(el: Element): string[] {
  return rules(CSS)
    .filter((r) => /display\s*:\s*none/.test(r.body))
    .filter((r) => lastCompoundMatches(r.selector, el))
    .map((r) => r.selector)
}

const SERVERS: ServerProfile[] = [
  {
    id: 'default',
    name: 'Default',
    engine: 'llama.cpp',
    tags: [],
    instance: null,
  },
  { id: 'edge', name: 'Edge', engine: 'strata', tags: [], instance: null },
]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

/** The engine line of the row named `name`: the `engine-line` in its name cell. */
async function engineLineOf(name: string): Promise<HTMLElement> {
  const row = await within(await screen.findByRole('table')).findByRole('row', {
    name: new RegExp(name),
  })
  const line = row.querySelector<HTMLElement>('.engine-line')
  expect(line, `the ${name} row carries an .engine-line`).not.toBeNull()
  return line!
}

test('98 98.7 (designer review): the server profiles list draws the engine line with its own class, and no rule with display: none reaches it', async () => {
  startAt('#/profiles/server')
  fakeBff({ engines: ENGINES_TWO, serverProfiles: SERVERS })
  render(<App />)
  const line = await engineLineOf('Edge')
  expect(line.textContent, 'the engine name').toBe('Strata')
  expect(hidingRules(line), 'no hiding rule reaches the line').toEqual([])
})

test('98 98.7 (designer review): the instance profiles list draws the engine line with its own class, and no rule with display: none reaches it', async () => {
  startAt('#/profiles/instance')
  const profiles: InstanceProfile[] = [
    {
      id: 'strata-ip',
      name: 'Edge',
      server: 'default',
      engine: 'strata',
      models: [],
      usedBy: [],
    },
  ]
  fakeBff({
    engines: ENGINES_TWO,
    instanceProfiles: profiles,
    serverProfiles: SERVERS,
  })
  render(<App />)
  const line = await engineLineOf('Edge')
  expect(line.textContent, 'the engine name').toBe('Strata')
  expect(hidingRules(line), 'no hiding rule reaches the line').toEqual([])
})

// The matcher is itself pinned: a rule that hides the muted line of a first cell
// is found for an element that carries `muted`, and not for one that does not.
test('98 98.7 (designer review): the sheet check finds a hiding rule for a muted first-cell line and none for a plain line', () => {
  const td = document.createElement('td')
  const span = document.createElement('span')
  span.className = 'muted'
  td.appendChild(span)
  const plain = document.createElement('span')
  plain.className = 'engine-line'
  expect(
    lastCompoundMatches('.instance-profiles td:first-child .muted', span),
  ).toBe(true)
  expect(
    lastCompoundMatches('.instance-profiles td:first-child .muted', plain),
  ).toBe(false)
  // The attribute operators: `[class*='line']` (the reviewer's example) reaches the
  // line by its substring, and not a muted span.
  expect(lastCompoundMatches("[class*='line']", plain)).toBe(true)
  expect(lastCompoundMatches("[class*='line']", span)).toBe(false)
  expect(lastCompoundMatches('[class^="engine"]', plain)).toBe(true)
  expect(lastCompoundMatches('[class$="-line"]', plain)).toBe(true)
  expect(lastCompoundMatches('[class~="engine-line"]', plain)).toBe(true)
  expect(lastCompoundMatches('[class|="engine"]', plain)).toBe(true)
  expect(lastCompoundMatches('[hidden]', plain)).toBe(false)
})
