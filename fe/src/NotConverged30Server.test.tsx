// Brief 30 (fe/briefs/30-not-converged.md), slices N2 and N3, the server profile
// page. The rows a save answers (`notConverged`, each `{instance, key, args}`)
// show in the Save bar as one `role="alert"` div of class `not-converged-rows`
// holding one notice that names the instances, each once, in the answer's order
// (N3.2, which replaces N2.1's line per row); the status reads `save-saved` with
// class `saved-unfit` when the answer has rows and no running instance (N3.3),
// and keeps `save-saved-restart-ids` with its class when one runs (N2.2); a save
// with no rows is as today (N2.3); the rows stay until an edit, the next Save or
// a Reload takes them away, the save counting as done (N2.4). N2.10: an instance
// the list does not name reads `name-unread`. "30 N2.n" and "30 N3.n" are the
// brief's criteria. The whole app renders against the fake bff (mocked fetch).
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
import { Icon } from './Icon.tsx'
import { instanceHref } from './route.ts'
import {
  before,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

const HASH = '#/profiles/server/default'
const PUT = '/api/profiles/server/default'
const MODEL = 'qwen-27b'
/** The names the list gives the two instances; the rows name them by id. */
const INSTANCES: Instance[] = [
  { id: 'default', engine: 'llama.cpp', state: 'active', label: 'Edge' },
  { id: 'coder', engine: 'llama.cpp', state: 'inactive', label: 'Coder' },
]

/** A row the manager sends for an instance: the memory reason of brief 11. */
function row(instance: string) {
  return {
    instance,
    key: 'model-profile-over-memory',
    args: [MODEL, instance, '2048', '1024'],
  }
}

/** The words the bar shows for the instances `names`, each once, in order (N3.2). */
function barWords(...names: string[]): string {
  return en('unfit-bar', names.join(', '))
}

/** The markup of the triangle-alert icon, as `Icon` draws it. */
function triangleMarkup(): string {
  const probe = render(<Icon name="triangle-alert" />)
  const markup = probe.container.innerHTML
  probe.unmount()
  return markup
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(HASH)
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

/** The page, with its Server form loaded and the names of the list. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({ instances: INSTANCES, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

/** The Save bar. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the Save bar').not.toBeNull()
  return el as HTMLElement
}

/** The bar's one status line. */
function statusEl(main: HTMLElement): HTMLElement {
  const el = bar(main).querySelector<HTMLElement>('p.save-status')
  expect(el, 'the status line').not.toBeNull()
  return el!
}

/** The bar's one status line, its text. */
function statusText(main: HTMLElement): string {
  return statusEl(main).textContent ?? ''
}

/** The rows' alert divs of the bar: none, or the one the save left. */
function rowBoxes(main: HTMLElement): HTMLElement[] {
  return Array.from(
    bar(main).querySelectorAll<HTMLElement>('div[role="alert"]'),
  )
}

/** The rows' words, one per notice of the bar, in the order the answer gave. */
function rowLines(main: HTMLElement): string[] {
  return rowBoxes(main).flatMap((box) =>
    Array.from(box.querySelectorAll('p.notice > span')).map(
      (s) => s.textContent ?? '',
    ),
  )
}

function box(main: HTMLElement, label: string): HTMLInputElement {
  const g = within(main).queryByRole('group', { name: label })
  return (
    g
      ? within(g).getByRole('textbox', { name: label })
      : within(main).getByRole('textbox', { name: label })
  ) as HTMLInputElement
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function saveButton(main: HTMLElement): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: en('save-button'),
  }) as HTMLButtonElement
}

/** Edits the page and presses Save, then waits for the one more write. */
async function edit(
  main: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
  value: string,
) {
  type(box(main, 'Batch threads'), value)
  const n = bff.to('PUT', PUT).length
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(n + 1))
}

/** The answer of a save that wrote the file and has these rows. */
function answer(rows: unknown, running: string[] = [], revision = 'r2') {
  return () => reply(200, { revision, running, notConverged: rows })
}

// ── 30 N2.1 (as N3.2 amends it): the rows of a save ────────────────────────

test('30 N2.1: a save answering a malformed notConverged shows no rows and reads save-saved', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer('default'),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(rowBoxes(main), 'no div').toHaveLength(0)
})

test('30 N2.1: a malformed row is no row: the well-formed one still shows, alone', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([
      row('default'),
      { instance: 'coder', key: 3, args: [] },
      { instance: 'coder', key: 'model-profile-over-memory', args: [1] },
    ]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  expect(rowLines(main)).toEqual([barWords('Edge')])
})

test('30 N2.1: a row with no instance is no row: the answer with only that one shows no div', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([
      {
        key: 'model-profile-over-memory',
        args: [MODEL, 'coder', '2048', '1024'],
      },
    ]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(rowBoxes(main), 'no div').toHaveLength(0)
})

test('30 N3.2 (as N2.1 amends it): a save answering two rows shows one notice naming both instances, in the answer order', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default'), row('coder')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  expect(rowBoxes(main), 'one alert div').toHaveLength(1)
  expect(rowLines(main)).toEqual([barWords('Edge', 'Coder')])
})

test('30 N3.2: two rows of one instance name it once', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([
      row('default'),
      {
        instance: 'default',
        key: 'load-on-startup-unlimited',
        args: ['2', 'default'],
      },
    ]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  expect(rowLines(main)).toEqual([barWords('Edge')])
})

test('30 N2.1: a save answering no rows shows no alert div at all', async () => {
  const { bff, main } = await loaded({ serverProfileSave: answer([]) })
  await edit(main, bff, '17')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(rowBoxes(main), 'no div').toHaveLength(0)
})

test('30 N3.2: the rows are one div of class not-converged-rows, with one notice: the triangle-alert icon and one span of the words', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowBoxes(main)).toHaveLength(1))
  const alert = rowBoxes(main)[0]!
  expect(alert.classList.contains('not-converged-rows'), 'the class').toBe(true)
  const notices = alert.querySelectorAll('p.notice')
  expect(notices, 'one notice').toHaveLength(1)
  expect(notices[0]!.innerHTML, 'the triangle-alert icon').toContain(
    triangleMarkup(),
  )
  expect(notices[0]!.querySelector('span')?.textContent).toBe(barWords('Edge'))
  expect(
    alert.querySelectorAll('p.save-alert'),
    'no line per row',
  ).toHaveLength(0)
  expect(alert.textContent, 'no reason in the bar').not.toContain(
    'does not fit',
  )
})

test('30 N3.2: a name the list has is a link to its instance page, and a name the list lacks is plain text', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default'), row('deadbeef')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  const links = within(bar(main)).getAllByRole('link')
  expect(
    links.map((l) => l.textContent),
    'the one link',
  ).toEqual(['Edge'])
  expect(links[0]!.getAttribute('href')).toBe(instanceHref('default'))
  expect(rowLines(main)).toEqual([barWords('Edge', en('name-unread'))])
  expect(bar(main).textContent, 'no id in the bar').not.toContain('deadbeef')
})

test('30 N3.2: the links come after Save and before the Restart offer, in the Tab order', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('coder')], ['default']),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  const link = within(bar(main)).getByRole('link', { name: 'Coder' })
  const offer = within(bar(main)).getByRole('button', {
    name: en('restart-offer-button', 'Edge'),
  })
  expect(before(saveButton(main), link), 'after Save').toBe(true)
  expect(before(link, offer), 'before the Restart offer').toBe(true)
})

test('30 N3.2: following a link after a save leaves the clean form with no question', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  fireEvent.click(within(bar(main)).getByRole('link', { name: 'Edge' }))
  await waitFor(() =>
    expect(window.location.hash).toBe(instanceHref('default')),
  )
  expect(screen.queryByRole('dialog'), 'nothing asked').toBeNull()
})

// ── 30 N2.2 and N3.3: the status and the place of the rows ─────────────────

test('30 N2.2: a 200 with rows and no running reads save-saved, and the rows are in the bar', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(rowLines(main)).toEqual([barWords('Edge')])
  expect(
    within(main).queryAllByRole('button', { name: /^Restart / }),
    'no restart offer: nothing runs',
  ).toHaveLength(0)
})

test('30 N3.3: a 200 with rows and no running gives the status the class saved-unfit', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(statusEl(main).classList.contains('saved-unfit'), 'the class').toBe(
    true,
  )
})

test('30 N3.3: with running too, the status keeps save-saved-restart-ids with its class and no saved-unfit', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('coder')], ['default']),
  })
  await edit(main, bff, '17')
  await waitFor(() =>
    expect(statusText(main)).toBe(en('save-saved-restart-ids', 'Edge')),
  )
  expect(statusEl(main).classList.contains('saved-restart-ids')).toBe(true)
  expect(statusEl(main).classList.contains('saved-unfit')).toBe(false)
})

test('30 N2.2: with running too, the status is save-saved-restart-ids, and the rows stand in the bar above the Restart offer', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('coder')], ['default']),
  })
  await edit(main, bff, '17')
  await waitFor(() =>
    expect(statusText(main)).toBe(en('save-saved-restart-ids', 'Edge')),
  )
  expect(rowLines(main)).toEqual([barWords('Coder')])
  const offer = within(bar(main)).getByRole('button', {
    name: en('restart-offer-button', 'Edge'),
  })
  expect(
    before(rowBoxes(main)[0]!, offer),
    'the rows come before the offer',
  ).toBe(true)
})

// ── 30 N2.3: a save with no rows is as today ───────────────────────────────

for (const [what, body] of [
  ['an empty notConverged', { revision: 'r2', running: [], notConverged: [] }],
  ['no notConverged', { revision: 'r2', running: [] }],
] as const) {
  test(`30 N2.3: a 200 with ${what} reads save-saved and shows no rows`, async () => {
    const { bff, main } = await loaded({
      serverProfileSave: () => reply(200, body),
    })
    await edit(main, bff, '17')
    await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
    expect(rowBoxes(main), 'no div').toHaveLength(0)
  })
}

// ── 30 N2.4: the rows stay with the status, and the save counts as done ────

test('30 N2.4: an edit after the rows takes them away with the status', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  type(box(main, 'Batch threads'), '18')
  expect(statusText(main), 'the status is unsaved').toBe(en('save-unsaved'))
  expect(rowBoxes(main), 'the rows are gone').toHaveLength(0)
})

test('30 N2.4: the next Save takes the rows away when its answer has none', async () => {
  let saves = 0
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      ++saves === 1
        ? reply(200, {
            revision: 'r2',
            running: [],
            notConverged: [row('default')],
          })
        : reply(200, { revision: 'r3', running: [], notConverged: [] }),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  await edit(main, bff, '18')
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(rowBoxes(main), 'gone with the next save').toHaveLength(0)
})

test('30 N2.4: a Reload takes the rows away: a save answered 409 leaves the Reload button, and pressing it leaves no rows', async () => {
  let saves = 0
  const { bff, main } = await loaded({
    serverProfileSave: () =>
      ++saves === 1
        ? reply(200, {
            revision: 'r2',
            running: [],
            notConverged: [row('default')],
          })
        : reply(409, { key: 'server-changed-elsewhere', args: [] }),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  // The rows are on screen before the failing save (the teeth of the pin).
  expect(rowLines(main), 'seen before the 409').toEqual([barWords('Edge')])
  await edit(main, bff, '18')
  const reload = await within(bar(main)).findByRole('button', {
    name: en('save-reload'),
  })
  expect(rowBoxes(main), 'the failed save took them already').toHaveLength(0)
  // The form is dirty, so Reload asks first; Discard changes takes the rows away.
  fireEvent.click(reload)
  const ask = screen.getByRole('dialog', { name: en('discard-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(ask)
  fireEvent.click(
    within(ask).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() =>
    expect(
      within(bar(main)).queryByRole('button', { name: en('save-reload') }),
    ).toBeNull(),
  )
  expect(rowBoxes(main), 'no rows after Reload').toHaveLength(0)
})

test('30 N2.4: the save counts as done: the form is clean, the next save sends the new revision, and the focus stays on Save changes', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('default')], [], 'r7'),
  })
  const save = saveButton(main)
  type(box(main, 'Batch threads'), '17')
  save.focus()
  fireEvent.click(save)
  await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
  expect(statusEl(main).classList.contains('saved-unfit')).toBe(true)
  expect(save.getAttribute('aria-disabled'), 'clean: the save is held').toBe(
    'true',
  )
  expect(document.activeElement, 'the focus stays on Save changes').toBe(save)
  type(box(main, 'Batch threads'), '18')
  fireEvent.click(save)
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(2))
  const body = bff.to('PUT', PUT)[1]!.body as { revision: string }
  expect(body.revision, 'the revision the answer gave').toBe('r7')
})

// ── 30 N2.10: the name of an instance the list does not hold ───────────────

test('30 N2.10: a row for an instance the list does not name shows name-unread, and no id', async () => {
  const { bff, main } = await loaded({
    serverProfileSave: answer([row('deadbeef')]),
  })
  await edit(main, bff, '17')
  await waitFor(() => expect(rowLines(main)).toHaveLength(1))
  expect(rowLines(main)).toEqual([barWords(en('name-unread'))])
  expect(bar(main).textContent, 'no id in the bar').not.toContain('deadbeef')
})
