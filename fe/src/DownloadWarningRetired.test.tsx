// Brief 44 (fe/briefs/44-download-warning.md) and brief 45 (fe/briefs/45-download-warning-page-text.md), retired:
// since CM1 to CM7 no render carries a download source, so the bff stops
// sending the instance rows' `warning` field (CM8a) and the web UI shows no
// download warning, on the Overview tile or on the instance page. These pins
// hold that absence: a row whose stub still carries a `warning` renders none
// of it. The whole app renders against a fake bff (mocked fetch).
import { cleanup, render, screen, within } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  en,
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

/** A row the stub still carries a `warning` on: the shape the bff used to send
 * (DW5). The web UI must render it as if the field were absent. */
const WARNED = {
  ...ITEM,
  warning: {
    key: 'models-dir-not-writable',
    args: [MODEL, ID, FOLDER, ACCOUNT],
  },
} as Instance

/** The reason of brief 30's memory refusal, for a page that is unfit too. */
const MEMORY = {
  key: 'model-profile-over-memory',
  args: [MODEL, ID, '2048', '1024'],
}

/** The words of the retired warning, none of which may reach a screen. */
const WARNING_WORDS = 'A model download will fail'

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
  await within(main).findByRole('button', { name: en('run-stop') })
  return { main }
}

/** The page's notices but the address section's legacy one (66c BI.10): the
 * fixture's row has a hostname and no bind, an address the manager has not
 * converted, so that notice shows by design and is not a download warning. */
function pageNotices(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('p.notice')].filter(
    (n) => !n.id.endsWith('-address-legacy'),
  )
}

/** The tile of the instance `name` (its name is the tile's link). */
function tileOf(main: HTMLElement, name: string): HTMLElement {
  const tile = within(main).getByRole('link', { name }).closest('.tile')
  expect(tile, `the tile of ${name}`).not.toBeNull()
  return tile as HTMLElement
}

// ── The Overview tile ───────────────────────────────────────────────────────

test('DW6 retired: a tile of a row that carries a warning shows no download warning and no notice', async () => {
  const { main } = await overview([WARNED])
  const tile = tileOf(main, NAME)
  expect(tile.querySelector('.download-warning'), 'the tile').toBeNull()
  expect(tile.querySelector('p.notice'), 'no notice on the tile').toBeNull()
  expect(main.textContent, 'the tile line is nowhere').not.toContain(
    WARNING_WORDS,
  )
})

// ── The instance page ───────────────────────────────────────────────────────

test('DW6c retired: the page of a row that carries a warning shows no download warning, no notice and no folder', async () => {
  const { main } = await instancePage(WARNED)
  expect(main.querySelector('.download-warning'), 'the page').toBeNull()
  expect(
    pageNotices(main),
    'no notice on the page (the address-legacy one aside)',
  ).toHaveLength(0)
  expect(main.textContent, 'the sentence is nowhere').not.toContain(
    WARNING_WORDS,
  )
  expect(main.textContent, 'the folder is nowhere').not.toContain(FOLDER)
})

test('DW6 retired: a page with a reason and a warning keeps the reason notice alone', async () => {
  const { main } = await instancePage({
    ...WARNED,
    instanceProfile: 'office',
    converged: false,
    reason: MEMORY,
  })
  const notices = pageNotices(main)
  expect(notices, 'one notice: the reason').toHaveLength(1)
  expect(notices[0]!.classList.contains('download-warning')).toBe(false)
  expect(
    notices[0]!.textContent!.startsWith(
      'The latest settings of this instance are not applied.',
    ),
  ).toBe(true)
  expect(main.textContent).not.toContain(WARNING_WORDS)
})

// ── The strings file ────────────────────────────────────────────────────────

test('DW6 retired: en_US.json holds no download-warning text', () => {
  const table: Record<string, string> = strings
  expect(
    Object.keys(table).filter((key) => key.startsWith('download-warning')),
    'the retired keys',
  ).toEqual([])
})

// ── The tile's spacing (brief 44, 44.6, kept for the reason notice) ─────────

// jsdom applies no sheet and draws no boxes, so the margin is read from the
// stylesheet as text. The reason notice of a tile is a direct child of `.tile`
// too, so the rule that sets its margin stays.
test('44.6: the rule of a notice that is a direct child of .tile sets margin 0, so the tile gap alone spaces the notices', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  const targets = rules.filter((m) =>
    m[1]!
      .split(',')
      .some((s) =>
        ['.tile>.notice', '.tile>p.notice'].includes(s.replace(/\s+/g, '')),
      ),
  )
  expect(
    targets,
    'the rule of a notice that is a direct child of .tile',
  ).toHaveLength(1)
  expect(
    /(?:^|;)\s*margin\s*:\s*0\s*(?:;|$)/.test(targets[0]![2]!.trim()),
    'it sets margin: 0',
  ).toBe(true)
})
