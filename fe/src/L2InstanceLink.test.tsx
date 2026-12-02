// Brief 22, slice L2 (fe/briefs/22-model-sources.md, "L2 acceptance list for
// the tester" item 11): 22 D4.37, the instance link of a Used by cell. The link
// is the instance's name and nothing else; the id shows beside it only when
// another instance carries the same name, where the name alone would send the
// reader to the wrong page. Two places show it: the Server profiles list's Used
// by cell (16 17f.4) and the server profile page's Used by row (16 17b.9).
//
// The rule is pinned through what the two places show, not through the props of
// Instances.tsx's InstanceLink: the link gets the name of an id today, so how
// it learns that a name is shared is the coder's choice (a name-of that knows
// the whole list, a second helper of useInstanceNames, a prop).
//
// What D4.37 does NOT touch is pinned as a guard: the Overview tile keeps its
// id line (16 17f.3), which is where the id of the instance is the reader's
// way to tell two tiles apart, and the list's link stays a plain link to the
// instance page.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  reply,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

// ── The fixtures ──────────────────────────────────────────────────────────
/** One instance, named by its label, and the name it shows. */
const NAMED: Instance[] = [
  {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    port: 9931,
    label: 'Coding assistant',
  },
]

// ── The harness ───────────────────────────────────────────────────────────
/** The app at `hash`, mounted on `NAMED` unless the test gives other
 * instances. */
function app(hash: string, options: BffOptions = {}) {
  startAt(hash)
  fakeBff({ instances: NAMED, ...options })
  render(<App />)
  return screen.getByRole('main')
}

beforeEach(() => {
  startAt('#/')
})

afterEach(() => {
  cleanup()
  startAt('')
})

// ── The Server profiles list ──────────────────────────────────────────────

// The Used by cell of the Server profiles list and the Used by row of its page
// named instances until brief 26.16, which makes them instance profile links
// named by their ids: the five tests of D4.37's name-only link there went with
// it (the new cells are pinned in ServerProfiles1, ServerProfilePage1 and
// ListColumns). What stays is the tile's guard below.

test('22 L2 D4.37 (28 V2c.1: the tile id line goes): the Overview tile of one instance of a name has no id line either', async () => {
  const main = app('#/')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('instances-title'),
  })
  const tiles = (
    await within(main).findAllByRole('list', { hidden: true })
  ).filter((list) => list.closest('.tile') === null)
  expect(tiles.length, 'one list of tiles').toBe(1)
  const tile = within(tiles[0]!).getAllByRole('listitem')[0]!
  const id = tile.querySelector('p.instance-id')
  // 28 V2c.1: the tile shows no id line (the Overview names it alone).
  expect(id, 'no id line on the tile').toBeNull()
})

// 28 V2c.1: the Used by links of an instance profile's page are named by the
// instance name, and an id is shown beside a shared name nowhere.
test('28 V2c.1: the Used by links of an instance profile name two instances that share a name by that name alone, and no id is shown beside them', async () => {
  startAt('#/profiles/instance/office')
  fakeBff({
    serverProfiles: [{ id: 'default', tags: [] }],
    instanceProfiles: [
      { id: 'office', server: 'default', models: [], usedBy: [] },
    ],
    instanceProfile: () =>
      reply(200, {
        id: 'office',
        server: 'default',
        models: [],
        usedBy: ['box-a', 'box-b'],
        revision: 'r1',
      }),
    instances: [
      {
        id: 'box-a',
        engine: 'llama.cpp',
        state: 'active',
        port: 9931,
        label: 'Box',
      },
      {
        id: 'box-b',
        engine: 'llama.cpp',
        state: 'active',
        port: 9932,
        label: 'Box',
      },
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  const links = await within(main).findAllByRole('link', { name: 'Box' })
  expect(
    links.map((a) => a.getAttribute('href')),
    'one link per instance, to its page',
  ).toEqual(['#/instances/box-a', '#/instances/box-b'])
  expect(
    main.querySelector('.instance-id'),
    'no id span beside the shared name',
  ).toBeNull()
  expect(main.textContent, 'no id in the page').not.toContain('box-a')
})

// 28 ruling 1: a name lookup never falls back to the id.
test('28 ruling 1: a Used by link to an instance the list lacks is named instance-unnamed, never by its id', async () => {
  startAt('#/profiles/instance/office')
  fakeBff({
    serverProfiles: [{ id: 'default', tags: [] }],
    instanceProfiles: [
      { id: 'office', server: 'default', models: [], usedBy: [] },
    ],
    instanceProfile: () =>
      reply(200, {
        id: 'office',
        server: 'default',
        models: [],
        usedBy: ['ghost'],
        revision: 'r1',
      }),
    instances: [],
  })
  render(<App />)
  const main = screen.getByRole('main')
  const link = await within(main).findByRole('link', {
    name: en('instance-unnamed'),
  })
  expect(link.getAttribute('href'), 'the link is the page of the id').toBe(
    '#/instances/ghost',
  )
  expect(main.textContent, 'the id is not text').not.toContain('ghost')
})
