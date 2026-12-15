// Brief 87, slice 87b (fe/briefs/87-instance-profile-polish.md, criteria 87.13
// to 87.19): the Duplicate's unlisted alert says why in the page's own words,
// carries a link to the model profiles list, and looks like the page's other
// notices. One test per behaviour; the test name cites the criterion. The
// fixture is the one of Duplicate86c.test.tsx (a profile that lists SOURCE and
// OTHER).
//
// Not turned into tests: the 320 px wrap and the double frame of 87.15 and
// 87.18 (layout: jsdom draws no boxes); the UX check run itself of 87.19 (the
// designer runs it; the state's text is pinned as source below).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import { instanceProfileHref } from './route.ts'
import {
  before,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'office'
/** The listed model the tests duplicate, and its name in the names store. */
const SOURCE = '1ffa699d'
const SOURCE_NAME = 'Qwen3-27B'
/** A second listed model, so the table has a row after the source's. */
const OTHER = '3c8d52be'
const OTHER_NAME = 'Gemma3-4B'
/** The id the create draws, and the copy's name the default prefill gives. */
const NEW = 'e7c41b09'
const COPY = 'Qwen3-27B-2'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Office' },
  model: { [SOURCE]: SOURCE_NAME, [OTHER]: OTHER_NAME },
}

/** The names store once the copy exists: the copy is named as it was sent. */
const WITH_COPY: ProfileNamesBody = {
  ...NAMES,
  model: { ...NAMES.model, [NEW]: COPY },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
]

/** The page's read: the profile lists SOURCE and OTHER. */
function doc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [
      { id: SOURCE, keys: 0 },
      { id: OTHER, keys: 0 },
    ],
    usedBy: [],
    revision: 'r1',
  }
}

/** The writes that work: the create draws NEW, the add lists it, and the names
 *  store names the copy once it exists. `over` replaces any of them. */
function copyOptions(over: BffOptions = {}): BffOptions {
  const made = { value: false }
  return {
    modelProfileCreate: () => {
      made.value = true
      return reply(201, { id: NEW })
    },
    instanceProfileModelAdd: () =>
      reply(201, { running: [], notConverged: [] }),
    profileNames: () => reply(200, made.value ? WITH_COPY : NAMES),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, server: 'default' },
        ),
      ),
    ...over,
  }
}

beforeEach(() => startAt(instanceProfileHref(PROFILE)))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The page on the profile, quiet. */
function fixture(options: BffOptions) {
  return fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    ...options,
  })
}

async function loaded(options: BffOptions = {}) {
  const bff = fixture(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The Models section, found by its heading. */
async function modelsSection(main: HTMLElement): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-models-title'),
  })
  const s = h2.closest('section') ?? h2.parentElement
  expect(s, 'the section holds its heading').not.toBeNull()
  return s as HTMLElement
}

/** Press the source row's Duplicate and return the form it opened, in place. */
async function openDuplicate(main: HTMLElement): Promise<HTMLElement> {
  press(
    within(main).getByRole('button', {
      name: en('instance-profile-duplicate-title', SOURCE_NAME),
    }),
  )
  return within(main).findByRole('form', {
    name: en('instance-profile-duplicate-title', SOURCE_NAME),
  })
}

function primary(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-duplicate-button'),
  })
}

/** The text an element shows, its spaces folded. */
function sentence(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The alert of an unlisted copy (85.10, 86.13): the paragraph in the cell that
 *  spans the table's columns, in a row of the Models table. */
function unlistedAlert(main: HTMLElement): HTMLElement | null {
  return main.querySelector<HTMLElement>(
    'table.instance-profile-models tr td[colspan="3"] [role="alert"]',
  )
}

/** The link row of the alert (87.14): the paragraph in the same alert cell. */
function linkRow(main: HTMLElement): HTMLElement | null {
  return main.querySelector<HTMLElement>(
    'table.instance-profile-models td.unlisted-cell p.unlisted-actions',
  )
}

/** The sentence of the alert when the second call answers no-model-profile-named
 *  (87.13): the copy is named, and the reason is the page's own words. */
const GONE_SENTENCE = `The copy ${COPY} was made, but adding it here failed. It is not in the model profiles list now. If it is not in the list below, add it here with + or delete it on its page.`

/** A copy whose add is refused with `status` and `body`: the copy is made and
 *  unlisted, and the section's alert is up (85.10). */
async function refusedAdd(status: number, body: unknown) {
  const { main, bff } = await loaded(
    copyOptions({ instanceProfileModelAdd: () => reply(status, body) }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  const s = await modelsSection(main)
  await within(s).findByRole('alert')
  await quiet(bff)
  return { main, bff }
}

const GONE_BODY = { key: 'no-model-profile-named', args: [], field: 'model' }

// ── 87.13: the reason stops asking ──────────────────────────────────────

test('87.13: a second call answered no-model-profile-named says it is not in the model profiles list now', async () => {
  const { main } = await refusedAdd(422, GONE_BODY)
  expect(sentence(unlistedAlert(main)), 'the page-specific sentence').toBe(
    GONE_SENTENCE,
  )
})

// ── 87.14: the control ──────────────────────────────────────────────────

test.each([
  [
    '404 no-instance-profile-named',
    404,
    { key: 'no-instance-profile-named', args: [] },
  ],
  [
    '409 instance-profile-model-listed',
    409,
    { key: 'instance-profile-model-listed', args: [COPY] },
  ],
  ['422 no-model-profile-named', 422, GONE_BODY],
])(
  '87.14: a refused add (%s) puts a link to the model profiles list in a paragraph after the alert',
  async (_title, status, body) => {
    const { main } = await refusedAdd(status, body)
    const alert = unlistedAlert(main)
    const row = linkRow(main)
    expect(row, 'the link row is in the alert cell').not.toBeNull()
    expect(before(alert!, row!), 'the link row follows the alert').toBe(true)
    expect(alert!.contains(row), 'the link row is outside the alert').toBe(
      false,
    )
    const link = within(row!).getByRole('link', {
      name: 'Open the model profiles list',
    })
    expect(link.getAttribute('href'), 'it goes to the list').toBe(
      '#/profiles/model',
    )
    expect(within(row!).queryByRole('button'), 'no button look').toBeNull()
    const copyLink = main.querySelector<HTMLElement>('[id$="-copy-link"]')
    expect(copyLink, 'the copy link is up').not.toBeNull()
    expect(link.id, 'the id is the field id with -copy-list').toBe(
      copyLink!.id.replace(/-copy-link$/, '-copy-list'),
    )
  },
)

test('87.14: the link row comes before the Sign in button of the same alert', async () => {
  const { main } = await refusedAdd(401, {
    key: 'session-required',
    args: [],
  })
  const row = linkRow(main)
  const signIn = main.querySelector<HTMLElement>('[id$="-copy-sign-in"]')
  expect(row, 'the link row is up').not.toBeNull()
  expect(signIn, 'the Sign in button is up').not.toBeNull()
  expect(before(row!, signIn!), 'the link row is before Sign in').toBe(true)
})

// ── 87.15: the Notice look ──────────────────────────────────────────────

test('87.15: the alert is a p.notice with the triangle-alert icon and one span holding the whole sentence', async () => {
  const { main } = await refusedAdd(422, GONE_BODY)
  const alert = unlistedAlert(main)
  expect(alert, 'the alert is up').not.toBeNull()
  expect(alert!.tagName, 'the alert is a paragraph').toBe('P')
  expect(alert!.classList.contains('notice'), 'the Notice class').toBe(true)
  const kids = [...alert!.children]
  expect(
    kids.map((k) => k.tagName.toLowerCase()),
    'the icon, then one span: the sentence is one flex item',
  ).toEqual(['svg', 'span'])
  expect(kids[0]!.getAttribute('class'), 'the icon class').toBe('icon')
  expect(
    kids[0]!.querySelector('path')?.getAttribute('d'),
    'the triangle-alert icon',
  ).toBe(
    'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3',
  )
  expect(sentence(kids[1]), 'the span holds the whole sentence').toBe(
    GONE_SENTENCE,
  )
  const loose = [...alert!.childNodes].filter(
    (n) => n.nodeType === Node.TEXT_NODE && (n.textContent ?? '').trim() !== '',
  )
  expect(loose, 'no sentence text outside the span').toHaveLength(0)
})

// ── 87.16: focus ────────────────────────────────────────────────────────

test('87.16: the focus stays on the copy link, and the link row is the next Tab stop, outside the alert', async () => {
  const { main } = await refusedAdd(422, GONE_BODY)
  const copyLink = main.querySelector<HTMLElement>('[id$="-copy-link"]')
  const list = linkRow(main)?.querySelector<HTMLElement>('a')
  expect(copyLink, 'the copy link is up').not.toBeNull()
  expect(document.activeElement, 'the focus is on the copy link').toBe(copyLink)
  expect(list, 'the list link is up').toBeTruthy()
  expect(before(copyLink!, list!), 'the list link follows the copy link').toBe(
    true,
  )
  expect(unlistedAlert(main)!.contains(list!), 'outside the alert').toBe(false)
  const stops = [
    ...document.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter((el) => !el.hasAttribute('disabled') && el.tabIndex >= 0)
  const from = stops.indexOf(copyLink!)
  const to = stops.indexOf(list!)
  expect(to, 'the list link is a Tab stop').toBeGreaterThan(from)
  expect(stops.slice(from + 1, to), 'no stop between the two links').toEqual([])
})

// ── 87.17: the two new strings ──────────────────────────────────────────

describe('87.17: the strings', () => {
  test('87.17: en_US.json holds the reason and the link text in the brief words', () => {
    const keys: Record<string, string | undefined> = strings
    expect(keys['instance-profile-duplicate-gone']).toBe(
      'It is not in the model profiles list now.',
    )
    expect(keys['instance-profile-duplicate-open-list']).toBe(
      'Open the model profiles list',
    )
  })
})

// ── 87.19: the UX check's states (source pins) ──────────────────────────

const uxCheck = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

/** The text of one state of check.js, from its name line to the closing brace. */
function uxState(name: string): string {
  const from = uxCheck.indexOf(`name: '${name}',`)
  expect(from, `check.js has the state ${name}`).toBeGreaterThan(-1)
  const to = uxCheck.indexOf('\n  },', from)
  return uxCheck.slice(from, to)
}

test('87.19: the existing unlisted state expects the link in the alert cell', () => {
  expect(uxState('instance-profile-duplicate-unlisted')).toMatch(
    /instance-profile-duplicate-open-list|Open the model profiles list/,
  )
})

test('87.19: the unlisted-gone state sets dup=gone, expects the page-specific words and the link, and no list-of-all text', () => {
  const s = uxState('instance-profile-duplicate-unlisted-gone')
  expect(s, 'the state sets dup=gone').toContain('dup=gone')
  expect(s, 'the state expects the reason').toMatch(
    /instance-profile-duplicate-gone|It is not in the model profiles list now\./,
  )
  expect(s, 'the state expects the link').toMatch(
    /instance-profile-duplicate-open-list|Open the model profiles list/,
  )
  expect(s, 'the wrong link text is not there').not.toContain(
    'Open the list of all model profiles',
  )
})
