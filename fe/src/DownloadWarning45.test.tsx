// Brief 45 (fe/briefs/45-download-warning-page-text.md), slice DW6c: the instance
// page says its download warning in its own, shorter text, the folder alone in a
// nested `span.mono`. "45.n" is the brief's criterion n. Brief 44 owns the rest
// of the warning (DownloadWarning44.test.tsx). The whole app renders against a
// fake bff (mocked fetch).
import { cleanup, render, screen, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { Icon } from './Icon.tsx'
import strings from './strings/en_US.json'
import {
  before,
  fakeBff,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

const ID = 'c0ffee12'
const NAME = 'Edge'
const MODEL = 'Qwen-Coder-7B'
const FOLDER = '/var/lib/private-ai/models'
const ACCOUNT = 'private-ai'

const ITEM: Instance = {
  id: ID,
  engine: 'llama.cpp',
  state: 'active',
  port: 8580,
  label: NAME,
  hostname: '10.0.0.9',
  tags: [],
  instanceTags: [],
  boot: null,
  serverProfile: null,
  instanceProfile: null,
  removable: false,
}

/** The warning of the manager's models-folder probe (DW5). */
const WARNING = {
  key: 'models-dir-not-writable',
  args: [MODEL, ID, FOLDER, ACCOUNT],
}

/** The page's sentence (45.2), written out with the warning's own args. */
const PAGE_TEXT =
  `A model download will fail: model profile ${MODEL} cannot save its model file in ${FOLDER}, ` +
  `because the account ${ACCOUNT} has no write access to it. Give ${ACCOUNT} write access to that ` +
  'folder on the server machine. It is checked again at the next Start or Restart.'

/** The tile's one line (44.3, unchanged by 45.5). */
const TILE_TEXT = 'A model download will fail'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  startAt('')
})

/** The Overview, once its tiles are read. */
async function overview(items: Instance[], options: BffOptions = {}) {
  startAt('#/')
  fakeBff({ instances: items, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('link', { name: NAME })
  return { main }
}

/** The instance page, once its Stop or Start verb is read. */
async function instancePage(item: Instance, options: BffOptions = {}) {
  startAt(`#/instances/${ID}`)
  fakeBff({ instances: [item], ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: 'Stop' })
  return { main }
}

/** The tile of the instance `name` (its name is the tile's link). */
function tileOf(main: HTMLElement, name: string): HTMLElement {
  const tile = within(main).getByRole('link', { name }).closest('.tile')
  expect(tile, `the tile of ${name}`).not.toBeNull()
  return tile as HTMLElement
}

/** The markup of the triangle-alert icon, as `Icon` draws it. */
function triangleMarkup(): string {
  const probe = render(<Icon name="triangle-alert" />)
  const markup = probe.container.innerHTML
  probe.unmount()
  return markup
}

/** The page's download-warning notice, in the instance header. */
function pageNotice(main: HTMLElement): HTMLElement {
  const notice = main.querySelector<HTMLElement>('p.notice.download-warning')
  expect(notice, 'the page warning').not.toBeNull()
  return notice!
}

// ── 45.1: the new text ──────────────────────────────────────────────────────

test('45.1: en_US.json holds download-warning-instance-page with the brief text, exactly', () => {
  const table: Record<string, string> = strings
  expect(table['download-warning-instance-page'], 'the page sentence').toBe(
    'A model download will fail: model profile {0} cannot save its model file in {2}, because the account {3} has no write access to it. Give {3} write access to that folder on the server machine. It is checked again at the next Start or Restart.',
  )
})

// ── 45.2: the page's sentence, the folder once, no instance ────────────────

test('45.2: the page notice holds the icon and one direct span with the whole sentence, the folder once, and neither the instance name nor its id', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const notice = pageNotice(main)
  expect(notice.innerHTML, 'the triangle-alert icon').toContain(
    triangleMarkup(),
  )
  const direct = notice.querySelectorAll(':scope > span')
  expect(direct, 'one direct span holds the words').toHaveLength(1)
  expect(direct[0]!.textContent, 'its words').toBe(PAGE_TEXT)
  expect(notice.textContent, 'the words, no doubled space').toBe(PAGE_TEXT)
  const folderCount = notice.textContent!.split(FOLDER).length - 1
  expect(folderCount, 'the folder occurs once').toBe(1)
  expect(notice.textContent, 'no instance name').not.toContain(NAME)
  expect(notice.textContent, 'no instance id').not.toContain(ID)
})

// ── 45.3: the folder alone in a nested span.mono ───────────────────────────

test('45.3: the folder is the only element child of the words span, one span.mono whose text is the folder, with the words around it in the sentence order', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const span = pageNotice(main).querySelector<HTMLElement>(':scope > span')!
  const monos = span.querySelectorAll<HTMLElement>('span.mono')
  expect(monos, 'one span.mono').toHaveLength(1)
  const mono = monos[0]!
  expect(mono.textContent, 'the folder exactly').toBe(FOLDER)
  expect(span.children, 'the only element child is the folder').toHaveLength(1)
  expect(span.children[0]).toBe(mono)
  expect(mono.previousSibling?.textContent, 'the words before the folder').toBe(
    `A model download will fail: model profile ${MODEL} cannot save its model file in `,
  )
  expect(mono.nextSibling?.textContent, 'the words after the folder').toBe(
    `, because the account ${ACCOUNT} has no write access to it. Give ${ACCOUNT} write access to that folder on the server machine. It is checked again at the next Start or Restart.`,
  )
})

test('45.3: a placeholder inside a value stays literal: the profile name {2} and the account x{3} show as typed, the folder alone in the span.mono and once in the notice', async () => {
  const tricky = ['{2}', ID, FOLDER, 'x{3}']
  const { main } = await instancePage({
    ...ITEM,
    warning: { key: WARNING.key, args: tricky },
  })
  const notice = pageNotice(main)
  expect(notice.textContent, 'the words, both values literal').toBe(
    `A model download will fail: model profile {2} cannot save its model file in ${FOLDER}, because the account x{3} has no write access to it. Give x{3} write access to that folder on the server machine. It is checked again at the next Start or Restart.`,
  )
  const monos = notice.querySelectorAll<HTMLElement>('span.mono')
  expect(monos, 'one span.mono').toHaveLength(1)
  expect(monos[0]!.textContent, 'the .mono holds only the real folder').toBe(
    FOLDER,
  )
  const folderCount = notice.textContent!.split(FOLDER).length - 1
  expect(folderCount, 'the folder text appears exactly once').toBe(1)
})

// ── 45.4: the fallback has no folder, so no .mono ──────────────────────────

const FALLBACK: [string, { key: string; args: string[] }][] = [
  ['a key the page does not know', { key: 'future-warning', args: ['x'] }],
  [
    'a known key with fewer args than it takes',
    { key: WARNING.key, args: [MODEL, ID, FOLDER] },
  ],
]

for (const [what, warning] of FALLBACK) {
  test(`45.4: a warning of ${what} shows the 44.5 fallback and no span.mono in the notice`, async () => {
    const { main } = await instancePage({ ...ITEM, warning })
    const notice = pageNotice(main)
    expect(notice.textContent, 'the fallback sentence').toBe(
      `A model download of this instance will fail. The reason is ${warning.key}. It is checked again at the next Start or Restart.`,
    )
    expect(notice.querySelector('.mono'), 'no folder in it').toBeNull()
  })
}

// ── 45.5: the tile and the page's markup, unchanged in kind ────────────────

test('45.5: the tile notice still reads the tile line and holds no span.mono', async () => {
  const { main } = await overview([{ ...ITEM, warning: WARNING }])
  const notice = tileOf(main, NAME).querySelector<HTMLElement>(
    'p.notice.download-warning',
  )
  expect(notice, 'the tile notice').not.toBeNull()
  expect(notice!.textContent).toBe(TILE_TEXT)
  expect(notice!.querySelector('.mono'), 'no span.mono').toBeNull()
})

test('45.5: the page notice has no role, no link, no live region and no aria attribute on its span.mono', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const notice = pageNotice(main)
  expect(notice.getAttribute('role'), 'no role').toBeNull()
  expect(notice.querySelector('a, button'), 'no link in it').toBeNull()
  expect(
    notice.closest('[aria-live], [role="status"], [role="alert"]'),
    'no live region around it',
  ).toBeNull()
  const mono = notice.querySelector<HTMLElement>('.mono')!
  expect(mono, 'the span.mono').not.toBeNull()
  const aria = Array.from(mono.attributes)
    .map((a) => a.name)
    .filter((name) => name.startsWith('aria-') || name === 'role')
  expect(aria, 'no aria or role on the folder').toEqual([])
})

test('45.5: the page notice sits after the state line and before the run buttons', async () => {
  const { main } = await instancePage({ ...ITEM, warning: WARNING })
  const notice = pageNotice(main)
  const state = Array.from(main.querySelectorAll('p')).find((p) =>
    p.textContent.startsWith('State:'),
  )
  expect(state, 'the state line').toBeDefined()
  const run = within(main).getByRole('button', { name: 'Stop' })
  expect(before(state!, notice), 'after the state line').toBe(true)
  expect(before(notice, run), 'before the run buttons').toBe(true)
})

// ── 45.6: the folder wraps with the notice (stylesheet text) ───────────────

// index.css as text, comments dropped; a rule is a selector list and its body.
const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** Every innermost rule of the sheet: its selector parts and its declarations. */
function rules(): { parts: string[]; body: string }[] {
  return Array.from(CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)).map((m) => ({
    parts: m[1]!
      .replace(/\s+/g, ' ')
      .split(',')
      .map((p) => p.trim()),
    body: m[2]!,
  }))
}

/** The last value a rule declares for `name`, or null. */
function declared(body: string, name: string): string | null {
  const found = Array.from(
    body.matchAll(new RegExp(`(?:^|;)\\s*${name}\\s*:\\s*([^;]+)`, 'g')),
  )
  return found.length ? found[found.length - 1]![1]!.trim() : null
}

test('45.6: the span.mono of the notice sets no white-space and no overflow-wrap of its own', () => {
  // The folder's own rules: the bare `.mono` and any rule scoped to a notice.
  const monoRules = rules().filter((r) =>
    r.parts.some(
      (p) =>
        p === '.mono' ||
        (/\.mono$/.test(p) && /notice|download-warning/.test(p)),
    ),
  )
  expect(monoRules.length, 'the .mono rules exist').toBeGreaterThan(0)
  for (const r of monoRules) {
    expect(declared(r.body, 'white-space'), r.parts.join(', ')).toBeNull()
    expect(declared(r.body, 'overflow-wrap'), r.parts.join(', ')).toBeNull()
  }
})

test('45.6: the Notice rule keeps overflow-wrap: anywhere, so the folder breaks inside the notice', () => {
  const notice = rules().find((r) => r.parts.includes('.notice'))
  expect(notice, 'the .notice rule').toBeDefined()
  expect(declared(notice!.body, 'overflow-wrap')).toBe('anywhere')
})

// ── 45.7: the UX check's one more count, in the two warning states ─────────

test('45.7: ux/check.js gives instance-warning and instance-unfit-warning one span.mono in the page notice', () => {
  const check = readFileSync(
    join(import.meta.dirname, '../ux/check.js'),
    'utf8',
  )
  const block = (name: string): string => {
    const start = check.indexOf(`name: '${name}'`)
    expect(start, `the state ${name}`).toBeGreaterThan(-1)
    const next = check.indexOf("name: '", start + 1)
    return check.slice(start, next === -1 ? undefined : next)
  }
  const want =
    /selector:\s*'main p\.notice\.download-warning \.mono'\s*,\s*count:\s*1/
  expect(block('instance-warning'), 'instance-warning').toMatch(want)
  expect(block('instance-unfit-warning'), 'instance-unfit-warning').toMatch(
    want,
  )
})
