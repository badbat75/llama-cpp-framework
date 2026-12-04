// fe/src/NavInstanceLine37.test.tsx
// Brief 37 (fe/briefs/37-nav-instance-one-line.md), criteria 37 NW.2 to NW.4:
// the padding rule of the instance link, the span's title, the link's name and
// the unchanged string. 37 NW.1 is amended in NodesMenu2.test.tsx and
// Reflow.test.ts; 37 NW.5 is the UX state `nav-current-unlabelled`
// (fe/ux/check.js); jsdom draws no boxes, so the geometry is the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  EN,
  fakeBff,
  instanceName,
  startAt,
  type Instance,
} from './test/bff.ts'

const ITEMS: Instance[] = [
  {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    port: 9931,
    label: 'Coding assistant',
  },
  { id: 'coder', engine: 'llama.cpp', state: 'inactive', port: 8580 },
  { id: 'embed', engine: 'strata', state: 'failed', port: 0 },
]

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
const rules = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  compact: m[1]!.replace(/\s+/g, ''),
  body: m[2]!,
}))
const decls = (body: string) =>
  body
    .split(';')
    .map((d) => d.trim())
    .filter((d) => d !== '')
    .map((d) => d.replace(/\s+/g, ' '))

async function openNav() {
  startAt('#/')
  fakeBff({ instances: ITEMS })
  render(<App />)
  return within(await screen.findByRole('navigation'))
}

test("37 NW.2: index.css has one rule .nav ul[aria-labelledby='nav-host'] a declaring only padding-inline: var(--space-2), no rule matching #nav-host sets a padding, and .nav a keeps padding: var(--space-1) var(--space-4)", () => {
  const quoted = (c: string) => c.replace(/"/g, "'")
  const room = rules.filter(
    (r) => quoted(r.compact) === ".navul[aria-labelledby='nav-host']a",
  )
  expect(room.length, 'one rule for the instance links alone').toBe(1)
  expect(decls(room[0]!.body)).toEqual(['padding-inline: var(--space-2)'])
  const base = rules.filter((r) => r.compact === '.nava')
  expect(base.length).toBe(1)
  expect(decls(base[0]!.body)).toContain(
    'padding: var(--space-1) var(--space-4)',
  )
  // A selector that reaches the host link: by its id, or by the .nav-instance
  // its span carries (a :has(> .nav-instance) rule narrowed it too).
  const reachesHost = rules.filter(
    (r) =>
      r.compact.includes('#nav-host') ||
      (r.compact.includes(':has(') && r.compact.includes('.nav-instance')),
  )
  expect(
    reachesHost
      .filter((r) => /(^|;)\s*padding[a-z-]*\s*:/.test(r.body))
      .map((r) => r.compact),
    'no rule that matches #nav-host sets a padding',
  ).toEqual([])
})

test('37 NW.3: each span.nav-instance has title equal to its text, the link has no title and no aria-describedby, and its name is the name alone', async () => {
  const nav = await openNav()
  for (const item of ITEMS) {
    const name = instanceName(item)
    const link = await nav.findByRole('link', { name })
    const span = link.querySelector('.nav-instance')
    expect(span, `${name}: the span`).not.toBeNull()
    expect(span!.getAttribute('title'), `${name}: the span's title`).toBe(name)
    expect(span!.textContent).toBe(name)
    expect(link.hasAttribute('title'), `${name}: no title on the link`).toBe(
      false,
    )
    expect(link.hasAttribute('aria-describedby')).toBe(false)
  }
})

test('37 NW.4: instance-name-auto stays "{0} :{1}" with a plain space, and the unlabelled link reads llama.cpp :8580', async () => {
  expect(EN['instance-name-auto']).toBe('{0} :{1}')
  const table = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(table['instance-name-auto']).toBe('{0} :{1}')
  expect(instanceName(ITEMS[1]!)).toBe('llama.cpp :8580')
  const nav = await openNav()
  expect(
    (await nav.findByRole('link', { name: 'llama.cpp :8580' })).textContent,
  ).toBe('llama.cpp :8580')
})

test('37 NW.3b: the host link keeps its span.nav-instance with title equal to its text (the host name, else This node), the a#nav-host has no title and its name is the name alone', async () => {
  const nav = await openNav()
  const link = (
    await nav.findByText(/\S/, {
      selector: '#nav-host .nav-instance',
    })
  ).closest('a')!
  const span = link.querySelector('.nav-instance')!
  expect(link.id).toBe('nav-host')
  expect(span.textContent, 'the host name, else This node').not.toBe('')
  expect(span.getAttribute('title'), "the span's title is its text").toBe(
    span.textContent,
  )
  expect(link.hasAttribute('title'), 'no title on the link').toBe(false)
  expect(link.hasAttribute('aria-describedby')).toBe(false)
  expect(link.textContent, 'the name alone').toBe(span.textContent)
})
