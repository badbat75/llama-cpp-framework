// Brief 86, part C (fe/briefs/86-instance-profile-follow-ups.md, criteria 86.13
// to 86.17): the unlisted alert of the Duplicate is a row of the Models table
// right after the source's row, and the copy's arrival line is the first notice
// of the copy's entry page, with the source's name linked. One test per
// behaviour; the test name cites the criterion. The fixture is the one of
// Duplicate85b.test.tsx (a profile that lists SOURCE and OTHER).
//
// What jsdom cannot see is left out: the 320 px wrap of 86.19 and the UX check
// states of 86.20 (fe/ux/check.js), which the designer runs.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
} from './route.ts'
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
/** A second listed model, for the other row's Duplicate of 86.15. */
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

/** The page's read once SOURCE is removed: the profile lists OTHER only. */
function docWithoutSource(): Record<string, unknown> {
  return { ...doc(), models: [{ id: OTHER, keys: 0 }] }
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

/** The Duplicate button of a row, by its accessible name. */
function duplicateButton(main: HTMLElement, name = SOURCE_NAME): HTMLElement {
  return within(main).getByRole('button', {
    name: en('instance-profile-duplicate-title', name),
  })
}

/** Press a row's Duplicate and return the form it opened, in place. */
async function openDuplicate(
  main: HTMLElement,
  name = SOURCE_NAME,
): Promise<HTMLElement> {
  press(duplicateButton(main, name))
  return within(main).findByRole('form', {
    name: en('instance-profile-duplicate-title', name),
  })
}

function primary(form: HTMLElement): HTMLElement {
  return within(form).getByRole('button', {
    name: en('instance-profile-duplicate-button'),
  })
}

/** The text an element shows, its spaces folded: a sentence with a link in it. */
function sentence(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The alert of an unlisted copy (85.10), as 86.13 places it: a paragraph in a
 *  cell spanning the table's columns, in a row of the Models table. */
function unlistedAlert(main: HTMLElement): HTMLElement | null {
  return main.querySelector<HTMLElement>(
    'table.instance-profile-models tr td[colspan="3"] [role="alert"]',
  )
}

/** The row of the source model: the row its Duplicate button sits in. */
function sourceRow(main: HTMLElement): HTMLElement {
  const tr = duplicateButton(main, SOURCE_NAME).closest('tr')
  expect(tr, 'the source has a row of the table').not.toBeNull()
  return tr as HTMLElement
}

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

/** The arrival line of 85.11 as one element: the paragraph in the status slot
 *  whose text is the sentence. Its names are links (86.17), so no single text
 *  node holds the sentence; the match is on the element's text. */
const ARRIVAL = en('instance-profile-duplicated', COPY, SOURCE_NAME)
function arrivalText(_content: string, el: Element | null): boolean {
  return (
    el !== null &&
    el.tagName === 'P' &&
    el.closest('[role="status"]') !== null &&
    sentence(el) === ARRIVAL
  )
}

/** The copy's entry page, after the Duplicate of SOURCE made the copy. */
async function copyArrival() {
  const { main, bff } = await loaded(copyOptions())
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('heading', { level: 1, name: COPY })
  await waitFor(() =>
    expect(
      document.getElementById('instance-profile-entry-summary'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  return { main, bff }
}

// ── 86.13: the alert is a row ───────────────────────────────────────────

test('86.13: the unlisted alert is a paragraph in a row of the Models table, not below it', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  expect(
    unlistedAlert(main),
    'the alert is in a row of the table',
  ).not.toBeNull()
})

test('86.13: the unlisted alert row comes right after the source row', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  const alert = unlistedAlert(main)
  expect(alert, 'the alert is in a row of the table').not.toBeNull()
  const row = alert!.closest('tr')
  expect(row?.previousElementSibling, 'the row follows the source row').toBe(
    sourceRow(main),
  )
})

test('86.13: the unlisted alert row has one cell spanning the table columns', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  const alert = unlistedAlert(main)
  expect(alert, 'the alert is in a row of the table').not.toBeNull()
  const row = alert!.closest('tr') as HTMLTableRowElement
  const table = main.querySelector('table.instance-profile-models')!
  const columns = table.querySelectorAll('thead th').length
  expect(row.cells, 'the row has one cell').toHaveLength(1)
  expect(row.cells[0].colSpan, 'the cell spans the columns').toBe(columns)
  expect(
    row.cells[0].classList.contains('unlisted-cell'),
    'the cell carries unlisted-cell, the class the CSS rule names (86c scope fix)',
  ).toBe(true)
})

test('86.13: the alert keeps its copy link, with its id and the copy as its text', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  const alert = unlistedAlert(main)
  expect(alert, 'the alert is in a row of the table').not.toBeNull()
  const link = alert!.querySelector<HTMLAnchorElement>('a[id$="-copy-link"]')
  expect(link, 'the link keeps its id').not.toBeNull()
  expect(link!.textContent).toBe(COPY)
  expect(link!.getAttribute('href')).toBe(modelProfileHref(NEW))
})

// ── 86.14: the sign-in button ───────────────────────────────────────────

test('86.14: the sign-in button of a lapsed session sits in the alert cell, after the alert paragraph', async () => {
  const { main } = await refusedAdd(401, { key: 'session-required', args: [] })
  const alert = unlistedAlert(main)
  expect(alert, 'the alert is in a row of the table').not.toBeNull()
  const button = main.querySelector<HTMLElement>('button[id$="-copy-sign-in"]')
  expect(button, 'the sign-in button is there').not.toBeNull()
  expect(button!.closest('td'), 'the button is in the alert cell').toBe(
    alert!.closest('td'),
  )
  expect(before(alert!, button!), 'the button follows the paragraph').toBe(true)
})

// ── 86.15: the row leaves when the next Duplicate opens; one such row ───

test('86.15: a Duplicate pressed on another row takes the unlisted alert row away', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  expect(unlistedAlert(main), 'the alert row is up first').not.toBeNull()
  const form = await openDuplicate(main, OTHER_NAME)
  expect(unlistedAlert(main), 'the alert row is gone').toBeNull()
  const cell = form.closest('td')
  expect(cell, 'the duplicate form sits in a row cell').not.toBeNull()
  expect(
    cell!.classList.contains('unlisted-cell'),
    'the duplicate form cell does not carry unlisted-cell (86c scope: it keeps td:last-child)',
  ).toBe(false)
})

test('86.15: only one unlisted alert row exists after a refused add', async () => {
  const { main } = await refusedAdd(409, {
    key: 'instance-profile-model-listed',
    args: [COPY],
  })
  expect(unlistedAlert(main), 'the alert row is up').not.toBeNull()
  expect(
    main.querySelectorAll(
      'table.instance-profile-models tr td[colspan="3"] [role="alert"]',
    ),
    'one such row',
  ).toHaveLength(1)
})

test('86.15: removing the source row leaves the unlisted alert after the table, with its copy link', async () => {
  const removed = { value: false }
  const { main, bff } = await loaded(
    copyOptions({
      instanceProfileModelAdd: () =>
        reply(409, { key: 'instance-profile-model-listed', args: [COPY] }),
      instanceProfile: () =>
        reply(200, removed.value ? docWithoutSource() : doc()),
      instanceProfileModelRemove: () => {
        removed.value = true
        return reply(200, { running: [], notConverged: [] })
      },
    }),
  )
  const form = await openDuplicate(main)
  press(primary(form))
  await within(main).findByRole('alert')
  await quiet(bff)
  press(
    within(main).getByRole('button', {
      name: en('instance-profile-models-remove-row', SOURCE_NAME),
    }),
  )
  const group = await within(main).findByRole('group', {
    name: en('instance-profile-models-remove-question', SOURCE_NAME),
  })
  press(
    within(group).getByRole('button', {
      name: en('instance-profile-models-remove'),
    }),
  )
  await waitFor(() =>
    expect(bff.calls.filter((c) => c.method === 'DELETE')).toHaveLength(1),
  )
  await waitFor(() =>
    expect(
      within(main).queryByRole('button', {
        name: en('instance-profile-duplicate-title', SOURCE_NAME),
      }),
    ).toBeNull(),
  )
  const alert = await within(main).findByRole('alert')
  const table = main.querySelector<HTMLElement>(
    'table.instance-profile-models',
  )!
  expect(table, 'the other row keeps the table').not.toBeNull()
  expect(table.contains(alert), 'the alert is outside the table').toBe(false)
  expect(before(table, alert), 'the alert comes after the table').toBe(true)
  expect(
    alert.previousElementSibling,
    'the alert follows the table, as before 86c',
  ).toBe(table.parentElement)
  const link = alert.querySelector<HTMLAnchorElement>('a[id$="-copy-link"]')
  expect(link, 'the copy link is still there').not.toBeNull()
  expect(link!.textContent).toBe(COPY)
  expect(link!.getAttribute('href')).toBe(modelProfileHref(NEW))
})

// ── 86.16: the arrival notice is first, in an always-mounted slot ───────

test('86.16: the arrival line sits in a status slot that comes before the Summary', async () => {
  const { main } = await copyArrival()
  const line = await within(main).findByText(arrivalText)
  const slot = line.closest('[role="status"]') as HTMLElement
  const summary = document.getElementById('instance-profile-entry-summary')!
  expect(slot, 'the line is announced').not.toBeNull()
  expect(before(slot, summary), 'the slot comes before the Summary').toBe(true)
})

test('86.16: the status slot is a div holding one notice paragraph with its info icon', async () => {
  const { main } = await copyArrival()
  const line = await within(main).findByText(arrivalText)
  const slot = line.closest('[role="status"]') as HTMLElement
  expect(slot.tagName, 'the slot is a div').toBe('DIV')
  expect(slot.children, 'one notice in the slot').toHaveLength(1)
  const notice = slot.children[0]
  expect(notice.tagName, 'the notice is a paragraph').toBe('P')
  expect(notice.classList.contains('notice'), 'the notice class').toBe(true)
  expect(notice.querySelector('svg.icon'), 'the info icon').not.toBeNull()
})

test('86.16: a plain open of an entry page has an empty status slot right before the Summary', async () => {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, doc()),
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, server: 'default' },
        ),
      ),
  })
  startAt(instanceProfileModelHref(PROFILE, SOURCE))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: SOURCE_NAME })
  await waitFor(() =>
    expect(
      document.getElementById('instance-profile-entry-summary'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  const summary = document.getElementById('instance-profile-entry-summary')!
  const slot = summary.previousElementSibling as HTMLElement | null
  expect(slot, 'a slot comes right before the Summary').not.toBeNull()
  expect(slot!.getAttribute('role'), 'the slot is a status').toBe('status')
  expect(slot!.children, 'the slot holds no notice').toHaveLength(0)
  expect(slot!.textContent, 'the slot is empty').toBe('')
})

// ── 86.17: the source is a link ─────────────────────────────────────────

test('86.17: the source name in the arrival line links to the source entry, both times it is named', async () => {
  const { main } = await copyArrival()
  const line = await within(main).findByText(arrivalText)
  const links = within(line).getAllByRole('link', { name: SOURCE_NAME })
  expect(links, 'the source is named twice in the sentence').toHaveLength(2)
  for (const link of links) {
    expect(link.getAttribute('href')).toBe(
      instanceProfileModelHref(PROFILE, SOURCE),
    )
  }
})

test('86.17: the copy name in the arrival line is plain text while the source name links', async () => {
  const { main } = await copyArrival()
  const line = await within(main).findByText(arrivalText)
  expect(
    within(line).getAllByRole('link', { name: SOURCE_NAME }),
    'the source name links (positive control)',
  ).toHaveLength(2)
  expect(
    within(line).queryByRole('link', { name: COPY }),
    'the copy name is not a link',
  ).toBeNull()
  expect(line.textContent, 'the copy is named in the sentence').toContain(COPY)
})

// ── 86c review B: the arrival sentence is one span beside the icon ──────

test('86.16 (86c review B): the arrival notice has exactly two element children, the icon then one span holding the sentence', async () => {
  const { main } = await copyArrival()
  const line = await within(main).findByText(arrivalText)
  expect(line.tagName, 'the notice is a paragraph').toBe('P')
  expect(
    line.children,
    'the notice is the icon and one span: each fragment of the sentence as its own flex item shreds the line into columns',
  ).toHaveLength(2)
  const [icon, text] = [...line.children]
  expect(icon!.tagName.toLowerCase(), 'the first child is the svg icon').toBe(
    'svg',
  )
  expect(icon!.classList.contains('icon'), 'the icon class').toBe(true)
  expect(text!.tagName, 'the second child is a span').toBe('SPAN')
  expect(sentence(text!), 'the span holds the whole sentence').toBe(ARRIVAL)
  const link = within(text as HTMLElement).getAllByRole('link', {
    name: SOURCE_NAME,
  })
  expect(link.length, 'the span holds the source link').toBeGreaterThan(0)
})
