// Brief 16, slice 17f (fe/briefs/16-server-profiles-and-instances.md): the
// instance's NAME, what every place shows and says for it, and the texts of the
// slice. The whole app renders against a fake bff (mocked fetch); "16 17f.n" is
// the brief's criterion n. The display name form is in
// InstanceNameEdit17f2.test.tsx (17f2 replaces 17f's Rename button) and
// the "not confirmed" rule of every write in WriteOutcome17f.test.tsx; the
// `.instance-id` rule of 17f.8 is in Reflow.test.ts, beside the other CSS
// readers, and the nav's keyboard walk in NodesMenu1.test.tsx.
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  en,
  fakeBff,
  instanceName,
  reply,
  shownText,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

/** The three shapes of a name, in the order the list answers them: a label, an
 * unlabelled instance with a port (named by its engine and port), and one with
 * no port (named by instance-unnamed, never by its id: 28 V2c.1). 16 17f.1. */
const NAMED: Instance[] = [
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

/** The name of one fixture item, as 17f.1 computes it. */
const nameOf = (item: Instance): string => instanceName(item)

/** Answers the list from a function, so a test can answer any shape of `label`. */
function itemsAnswer(items: () => unknown[]): BffOptions['instances'] {
  return () => reply(200, JSON.stringify(items()))
}

/** The tiles list of the Overview, once it is rendered: the one list that is
 * not inside a tile (17b.1 puts a chips list inside every tile). */
async function tilesList(main: HTMLElement): Promise<HTMLElement> {
  const lists = (
    await within(main).findAllByRole('list', { hidden: true })
  ).filter((list) => list.closest('.tile') === null)
  expect(lists.length, 'one list of tiles').toBe(1)
  return lists[0]!
}

/** The app at `hash`, loaded to the point the page shows its content. */
async function open(hash: string, options: BffOptions = {}) {
  startAt(hash)
  const bff = fakeBff({ instances: NAMED, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  return { bff, main }
}

beforeEach(() => {
  startAt('#/')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── 17f.1: the name ───────────────────────────────────────────────────────

test('16 17f.1: the name of an item is its label when it is a non-empty string, instance-name-auto with the engine and the port when the port is above 0, and the id when there is neither', async () => {
  const { main } = await open('#/')
  await screen.findByRole('heading', { level: 2, name: en('instances-title') })
  const links = [
    ...(await tilesList(main)).querySelectorAll<HTMLElement>('a.tile-id'),
  ]
  expect(
    links.map((a) => shownText(a)),
    'the visible text of each tile link is the name of its item, in the list ' +
      'order (17f.3 adds a reader run inside the link, left out here)',
  ).toEqual(NAMED.map(nameOf))
  expect(nameOf(NAMED[0]!), 'a label is shown as the bff gives it').toBe(
    'Coding assistant',
  )
  expect(
    nameOf(NAMED[1]!),
    'no label and a port: the engine and the port, spelled by instance-name-auto',
  ).toBe(en('instance-name-auto', 'llama.cpp', '8580'))
  expect(
    nameOf(NAMED[2]!),
    '28 V2c.1: no label and no port: instance-unnamed, not the id',
  ).toBe(en('instance-unnamed'))
})

test('16 17f.1: the reader takes a label that is missing, null, the empty string, a number or a string of spaces as no label, and a label of one space as a label', async () => {
  const shapes = [
    { id: 'a', engine: 'llama.cpp', state: 'active', port: 9931 },
    { id: 'b', engine: 'llama.cpp', state: 'active', port: 9931, label: null },
    { id: 'c', engine: 'llama.cpp', state: 'active', port: 9931, label: '' },
    { id: 'd', engine: 'llama.cpp', state: 'active', port: 9931, label: 7 },
    { id: 'e', engine: 'llama.cpp', state: 'active', port: 9931, label: ' ' },
  ]
  const { main } = await open('#/', { instances: itemsAnswer(() => shapes) })
  await screen.findByRole('heading', { level: 2, name: en('instances-title') })
  const links = [
    ...(await tilesList(main)).querySelectorAll<HTMLElement>('a.tile-id'),
  ]
  const auto = en('instance-name-auto', 'llama.cpp', '9931')
  expect(
    links.slice(0, 4).map((a) => shownText(a)),
    'missing, null, "" and a number are no label: the engine and the port',
  ).toEqual([auto, auto, auto, auto])
  const space = links[4]!
  expect(
    space.firstChild?.nodeType,
    'a label of one space IS a label: the link opens with the label text',
  ).toBe(Node.TEXT_NODE)
  expect(
    space.firstChild?.textContent,
    'the label is taken as the bff gives it, spaces kept',
  ).toBe(' ')
  expect(shownText(space), 'and not the engine and the port').not.toBe(auto)
})

// ── 17f.2: the nav ────────────────────────────────────────────────────────

test('16 17f.2: the nav link of an instance is the box icon then a span.nav-instance holding the name alone, heard as the name, with no server profile and no id in it', async () => {
  await open('#/')
  const nav = await screen.findByRole('navigation')
  const named = await within(nav).findByRole('link', {
    name: 'Coding assistant',
  })
  expect(named.getAttribute('href'), 'the link is the instance page').toBe(
    '#/instances/default',
  )
  const span = named.querySelector('.nav-instance')
  expect(span, 'the name is in a span.nav-instance').not.toBeNull()
  expect(span!.textContent, 'the span holds the name and nothing else').toBe(
    'Coding assistant',
  )
  expect(
    named.querySelectorAll('.nav-instance [aria-hidden="true"]').length,
    '17f.2: no decorative run beside the name',
  ).toBe(0)
  expect(
    named.querySelectorAll('.nav-instance .visually-hidden').length,
    '17f.2: the link says nothing beside the name',
  ).toBe(0)
  expect(
    named.textContent,
    'the id is not in the entry, and neither is the server profile',
  ).toBe('Coding assistant')
  expect(
    within(nav).getByRole('link', { name: nameOf(NAMED[1]!) }).textContent,
    'an unlabelled instance is named by its engine and port',
  ).toBe(nameOf(NAMED[1]!))
})

test('16 17f.2: two unlabelled instances on one port show the same entry, told apart by their order and their page, and the menu adds no id', async () => {
  const pair = [
    { id: 'one', engine: 'llama.cpp', state: 'active', port: 9931 },
    { id: 'two', engine: 'llama.cpp', state: 'active', port: 9931 },
  ]
  await open('#/', { instances: itemsAnswer(() => pair) })
  const nav = await screen.findByRole('navigation')
  const links = await within(nav).findAllByRole('link', {
    name: en('instance-name-auto', 'llama.cpp', '9931'),
  })
  expect(links.length, 'both entries read the same').toBe(2)
  expect(
    links.map((a) => a.getAttribute('href')),
    'each leads to its own page, where the id shows (17f.4)',
  ).toEqual(['#/instances/one', '#/instances/two'])
})

// ── 17f.3: the tiles ──────────────────────────────────────────────────────

test('16 17f.3 (28 V2c.1: no id on the tiles): the tile link reads the name alone, and no p.instance-id is under the tile head', async () => {
  const { main } = await open('#/')
  await screen.findByRole('heading', { level: 2, name: en('instances-title') })
  const items = within(await tilesList(main)).getAllByRole('listitem')
  expect(items.length, 'one tile per item').toBe(NAMED.length)
  items.forEach((tile, i) => {
    const item = NAMED[i]!
    const link = within(tile).getByRole('link', { name: nameOf(item) })
    expect(link.getAttribute('href'), 'the link is the instance page').toBe(
      `#/instances/${item.id}`,
    )
    expect(link.classList.contains('tile-id'), 'the link is a.tile-id').toBe(
      true,
    )
    expect(tile.querySelector('p.instance-id'), 'no id line').toBeNull()
  })
})

test('16 17f.3 (28 V2c.1): the tile of an instance with no label and no port reads instance-unnamed, with no id line and no id', async () => {
  const { main } = await open('#/')
  await screen.findByRole('heading', { level: 2, name: en('instances-title') })
  const tile = within(await tilesList(main)).getAllByRole('listitem')[2]!
  expect(tile.querySelector('.instance-id'), 'no id line').toBeNull()
  expect(
    within(tile).getByRole('link', { name: en('instance-unnamed') })
      .textContent,
    'the link reads instance-unnamed',
  ).toBe(en('instance-unnamed'))
  expect(tile.textContent, 'no id').not.toContain('embed')
})

// ── 17f.4: the instance page ──────────────────────────────────────────────

// 28 V2c.2: the page has no id line (`instance-id-fixed` is gone) and the
// tiles no id (V2c.1); the name and the route are as 17f.4 pins them.
test('16 17f.4: the instance page h1 reads the name, no id line follows it, the title is the name with the app name, and the route stays #/instances/<id>', async () => {
  const { main } = await open('#/instances/default')
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: 'Coding assistant',
  })
  expect(h1.getAttribute('id'), 'the heading keeps its id').toBe('page-heading')
  // 16 17f2.1: the heading sits in the title row, with the pencil after it, so
  // the id line of 17f2.2 is the row's own next sibling.
  // 28 V2c.2: the id line of 17f2.2 goes from the page: no id on the page.
  expect(main.querySelector('p.instance-id'), 'no id line').toBeNull()
  // The title is set by the heading's own effect, which React runs after the
  // commit that the finder saw: poll, so a fast reply cannot be read as the
  // title lagging behind the name.
  await waitFor(() =>
    expect(document.title, 'the title is the name with the app name').toBe(
      en('page-title', 'Coding assistant'),
    ),
  )
  expect(window.location.hash, 'the route is the id, not the name').toBe(
    '#/instances/default',
  )
})

test('16 17f.4 (28 V2c.1, 28 V2c.2): the page of an instance with no label heads with the engine and the port, and the page of one with no port heads with instance-unnamed, and neither shows an id line', async () => {
  const { main } = await open('#/instances/coder')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-name-auto', 'llama.cpp', '8580'),
  })
  expect(main.querySelector('p.instance-id'), 'no id line').toBeNull()
  cleanup()
  const second = await open('#/instances/embed')
  await within(second.main).findByRole('heading', {
    level: 1,
    name: en('instance-unnamed'),
  })
  expect(second.main.querySelector('p.instance-id'), 'no id line').toBeNull()
  expect(second.main.textContent, 'no id').not.toContain('embed')
})

test('16 17f.4 (28 V2c.2): the page of an id the manager does not have reads instance-gone, with no id', async () => {
  const { main } = await open('#/instances/nosuch', {
    instances: [],
  })
  const text = await within(main).findByText(en('instance-gone'))
  expect(text.textContent, 'no id in the text').not.toContain('nosuch')
})

// 17f.4's Used by links (the instance's name, 22 D4.34 and D4.37) went with
// brief 26.16: both Used by places list instance profiles, named by their ids
// (ServerProfiles1, ServerProfilePage1, ListColumns).

// ── 17f.11: the texts ─────────────────────────────────────────────────────

/** 17f.11: the keys the strings file gains, with the English of section 2.
 *  17f2.10 takes the seven of the Rename form out of the list (`instance-rename`,
 *  `instance-label`, `instance-label-hint`, `instance-label-save`,
 *  `instance-label-saving`, `instance-label-saved`, `instance-label-cleared`):
 *  the form is gone, and its keys are pinned in InstanceNameEdit17f2.test.tsx.
 *  The two refusal texts stay in the list, in the English 17f2.7 gives them. */
const GAINS = [
  'instance-name-auto',
  'instance-label-cancel',
  'api-instance-bad-label',
  'api-instance-label-taken',
  'write-timeout',
  'delete-unknown',
]

test('16 17f.11 (as 17f2.10 trims it): en_US.json gains the keys of section 2 that 17f2 keeps, each with the English of the brief', () => {
  const table: Record<string, string> = strings
  const missing = GAINS.filter((key) => table[key] === undefined)
  expect(missing, 'keys missing from strings/en_US.json').toEqual([])
  const wrong = GAINS.filter((key) => table[key] !== en(key))
  expect(
    wrong,
    'keys whose en_US.json text is not the English of the brief',
  ).toEqual([])
})

test('16 17f.11: en_US.json loses nav-instance-profile and nav-instance-profile-shown, the two keys 17f.2 retires', () => {
  const table: Record<string, string> = strings
  expect(
    table['nav-instance-profile'],
    'the nav entry is the name only: the reader phrase is gone',
  ).toBeUndefined()
  expect(
    table['nav-instance-profile-shown'],
    'the nav entry is the name only: the shown profile is gone',
  ).toBeUndefined()
})
