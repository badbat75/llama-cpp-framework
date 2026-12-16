// Brief 93, "Used by" on the model profile page (fe/briefs/93-model-profile-used-by.md):
// the section that says where each configuration of the model is set. Criteria
// 93.1 to 93.5, 93.8 and 93.9 are pinned here, 93.3 and 93.4 first (the failure
// paths). 93.6 and 93.10 read the sheet as text in ModelProfileUsedBy93Css.test.ts.
// 93.7 (the measurements at 320 px and 200 %) is the UX check's: jsdom draws no boxes.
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
import strings from './strings/en_US.json'
import { instanceProfileHref, instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  INSTANCES,
  MODEL_PROFILE_ID,
  modelProfileDoc,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const MODEL = MODEL_PROFILE_ID

const PROFILE_NAMES = {
  server: {},
  instance: { coder: 'Coder', edge: 'Edge' },
  model: { [MODEL]: 'Qwen3-27B' },
}

/** One configuration of the model, as GET /api/profiles/model/{id} lists it (93.2). */
function shadow(
  profile: string,
  profileName: string,
  id: string,
  name: string,
) {
  return { profile, profileName, id, name }
}

const TWO_OF_CODER = [
  shadow('coder', 'Coder', '5e6f7a8b', 'Qwen3-27B'),
  shadow('coder', 'Coder', '9c0d1e2f', 'Qwen3-27B_cp01'),
]
const THREE = [...TWO_OF_CODER, shadow('edge', 'Edge', '4a5b6c7d', 'Qwen3-27B')]

beforeEach(() => startAt(`#/profiles/model/${MODEL}`))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page, read from the stub, with `shadows` as its reply lists them. */
async function page(
  options: BffOptions = {},
  shadows: unknown = [],
  usedBy: string[] = [],
) {
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: PROFILE_NAMES,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc({}, { revision: 'r1', usedBy, shadows }),
        enabled: undefined,
      }),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', { level: 1 })
  await waitFor(() =>
    expect(
      sectionOf(main),
      'the Used by section of the model page',
    ).not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main, section: sectionOf(main)! }
}

function sectionOf(main: HTMLElement): HTMLElement | null {
  return main.querySelector<HTMLElement>(
    'section[aria-labelledby="model-profile-used-by-title"]',
  )
}

function folded(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The Delete button of the page's Save bar. */
function deleteButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('model-profile-delete') })
}

// ── 93.3: no configuration (the failure path first) ─────────────────────

test('93.3: with no configuration the section holds its heading and the sentence of model-profile-placement-none, with its link, and no table', async () => {
  const { section } = await page({}, [], [])
  expect(
    [...section.children].map((c) => c.tagName),
    'the section is the heading, then one paragraph',
  ).toEqual(['H2', 'P'])
  expect(section.querySelector('table'), 'no table').toBeNull()
  expect(section.querySelector('ul'), 'no list').toBeNull()
  const intro = section.querySelector('p.intro')
  expect(folded(intro)).toBe(
    en('model-profile-placement-none', en('nav-instance-profiles')),
  )
  expect(intro?.querySelector('a')?.getAttribute('href')).toBe(
    '#/profiles/instance',
  )
  expect(
    folded(section),
    'the configurations intro does not show with none',
  ).not.toContain(en('model-profile-used-by-intro'))
})

// ── 93.4: names unread and a reread ─────────────────────────────────────

test('93.4: with the names unread the section still draws from the reply: the configuration named by the reply, an unread instance profile as name-unread with its link', async () => {
  const { main } = await page({
    profileNames: { server: {}, instance: {}, model: {} },
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {},
          {
            revision: 'r1',
            name: null,
            usedBy: ['coder'],
            shadows: [shadow('coder', '', '5e6f7a8b', 'Qwen3-27B_cp01')],
          },
        ),
        enabled: undefined,
      }),
  })
  const rows = sectionOf(main)!.querySelectorAll('table.used-by tbody tr')
  expect(rows, 'the one configuration is a row').toHaveLength(1)
  const config = rows[0].querySelector('td:first-child > a')
  expect(config?.textContent, 'the configuration is named by the reply').toBe(
    'Qwen3-27B_cp01',
  )
  const profile = rows[0].querySelector('td:nth-child(2) a')
  expect(profile?.textContent, 'an unread profile name').toBe(en('name-unread'))
  expect(profile?.getAttribute('href')).toBe(instanceProfileHref('coder'))
})

test('93.4: the section takes no live region: the table is not an alert or a status', async () => {
  const { section } = await page({}, THREE, ['coder', 'edge'])
  expect(section.querySelector('table'), 'the table is drawn').not.toBeNull()
  expect(
    section.closest('[aria-live]') ??
      section.querySelector('[aria-live], [role="alert"], [role="status"]'),
    'no live region in or around the section',
  ).toBeNull()
})

test('93.4: a read again after a refused Delete redraws the section with the new rows', async () => {
  let fresh = false
  const { main } = await page({
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc(
          {},
          {
            revision: 'r1',
            usedBy: fresh ? ['coder', 'edge'] : [],
            shadows: fresh ? THREE : [],
          },
        ),
        enabled: undefined,
      }),
    modelProfileDelete: () =>
      reply(409, { key: 'model-profile-assigned', args: [MODEL, 'Coder'] }),
  })
  expect(
    sectionOf(main)?.querySelector('table'),
    'the page starts with no configuration',
  ).toBeNull()
  fresh = true
  fireEvent.click(deleteButton(main))
  const group = await within(main).findByRole('group', {
    name: en('model-profile-delete-question', MODEL),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() =>
    expect(
      sectionOf(main)?.querySelectorAll('table.used-by tbody tr'),
      'the reread lists the three configurations',
    ).toHaveLength(3),
  )
})

// ── 93.1: where the section sits and what it is ─────────────────────────

test('93.1: the Used by section is an h2 section labelled by its heading, after the summary line, before the settings', async () => {
  const { main, section } = await page({}, THREE, ['coder', 'edge'])
  const h2 = document.getElementById('model-profile-used-by-title')
  expect(h2?.tagName, 'the heading is an h2').toBe('H2')
  expect(h2?.textContent, 'the heading reads Used by').toBe(
    en('model-profiles-column-used-by'),
  )
  expect(
    h2?.classList.contains('visually-hidden'),
    'the heading is shown, not visually hidden',
  ).toBe(false)
  expect(h2?.closest('section')).toBe(section)
  const after = (a: Element, b: Element) =>
    (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
  const summary = main.querySelector('.model-profile-summary')!
  const settings = within(main)
    .getByRole('heading', {
      level: 2,
      name: en('model-profile-settings-title'),
    })
    .closest('section')!
  expect(after(summary, section), 'after the summary line').toBe(true)
  expect(after(section, settings), 'before the settings section').toBe(true)
  // The Assets list is pinned by Origin48d (48.34): a page with no origin draws
  // none, and a bare `dl.assets` query would hit the settings card's list.
})

test('93.1: the head row Used by and the placement sentence are gone from the page', async () => {
  const { main } = await page({}, THREE, ['coder', 'edge'])
  const labels = [...main.querySelectorAll('dl.assets dt')].map((dt) =>
    folded(dt),
  )
  expect(
    labels,
    'the head row Used by is replaced by the section',
  ).not.toContain(en('model-profiles-column-used-by'))
  expect(
    main.textContent,
    'the sentence the section replaces is gone',
  ).not.toContain(
    'Context, GPUs, layers, batch and cache are set for each configuration of this model, in the instance profile that holds it:',
  )
})

// ── 93.2: with configurations ───────────────────────────────────────────

test('93.2: with configurations the section holds the intro sentence, then one table of two columns, Configuration then Instance profile', async () => {
  const { section } = await page({}, THREE, ['coder', 'edge'])
  expect(
    [...section.children].map((c) => c.tagName),
    'heading, intro, table',
  ).toEqual(['H2', 'P', 'TABLE'])
  expect(folded(section.querySelector('p.intro'))).toBe(
    en('model-profile-used-by-intro'),
  )
  const table = section.querySelector('table')!
  expect(table.classList.contains('used-by'), 'the table is used-by').toBe(true)
  expect(table.getAttribute('aria-labelledby')).toBe(
    'model-profile-used-by-title',
  )
  expect(table.querySelector('caption'), 'no caption').toBeNull()
  expect(
    table.closest('.table-scroll'),
    'no scroll box: two short columns fold at 640 px',
  ).toBeNull()
  expect(
    [...table.querySelectorAll('thead th')].map((th) => [
      folded(th),
      th.getAttribute('scope'),
    ]),
    'the two column heads, in the user order, scope col',
  ).toEqual([
    [en('instance-profile-models-column-name'), 'col'],
    [en('model-profile-used-by-column-profile'), 'col'],
  ])
})

test('93.2: each row links its configuration to its entry and its instance profile to its page, one row per configuration in the reply order', async () => {
  const { section } = await page({}, THREE, ['coder', 'edge'])
  const table = section.querySelector('table')!
  const configs = [
    ...table.querySelectorAll<HTMLAnchorElement>('tbody td:first-child > a'),
  ]
  expect(
    configs.map((a) => [a.textContent, a.getAttribute('href')]),
    'the configuration links, in the order of the reply',
  ).toEqual([
    ['Qwen3-27B', instanceProfileModelHref('coder', '5e6f7a8b')],
    ['Qwen3-27B_cp01', instanceProfileModelHref('coder', '9c0d1e2f')],
    ['Qwen3-27B', instanceProfileModelHref('edge', '4a5b6c7d')],
  ])
  expect(
    configs.every((a) => a.classList.contains('mono')),
    'the configuration is set in monospace',
  ).toBe(true)
  expect(
    [
      ...table.querySelectorAll<HTMLAnchorElement>('tbody td:nth-child(2) a'),
    ].map((a) => [a.textContent, a.getAttribute('href')]),
    'the Instance profile column: one row per configuration, two rows for one profile',
  ).toEqual([
    ['Coder', instanceProfileHref('coder')],
    ['Coder', instanceProfileHref('coder')],
    ['Edge', instanceProfileHref('edge')],
  ])
})

test('93.2: the Instance profile cell takes the name the names store has when the reply names none, and name-unread when neither does', async () => {
  const { section } = await page(
    { profileNames: { server: {}, instance: { coder: 'Coder' }, model: {} } },
    [
      shadow('coder', '', '5e6f7a8b', 'Qwen3-27B'),
      shadow('zed', '', '9c0d1e2f', 'Qwen3-27B'),
    ],
    ['coder', 'zed'],
  )
  const cells = [
    ...section.querySelectorAll<HTMLAnchorElement>('tbody td:nth-child(2) a'),
  ].map((a) => a.textContent)
  expect(cells, 'the store names coder, nobody names zed').toEqual([
    'Coder',
    en('name-unread'),
  ])
})

test('93.2: a reply that names an instance profile wins over the names store for the Instance profile cell', async () => {
  const { section } = await page(
    {},
    [shadow('coder', 'Coder renamed', '5e6f7a8b', 'Qwen3-27B')],
    ['coder'],
  )
  expect(
    section.querySelector('tbody td:nth-child(2) a')?.textContent,
    'the reply profileName is the first choice',
  ).toBe('Coder renamed')
})

// ── 93.5: keyboard order and the screen reader ──────────────────────────

test('93.5: the section holds no tab stop but its links, in reading order: each configuration link, then its instance profile link', async () => {
  const { section } = await page({}, THREE, ['coder', 'edge'])
  // The line in the first cell repeats the profile link for the fold (93.6);
  // the layout hides it from 640 px, so the wide layout's tab stops are the
  // column's: the links outside `.used-by-inline`.
  const stops = [
    ...section.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter((el) => !el.closest('.used-by-inline'))
  expect(
    stops.map((el) => el.tagName),
    'only links are stops',
  ).toEqual(['A', 'A', 'A', 'A', 'A', 'A'])
  expect(
    stops.map((el) => folded(el)),
    'configuration then profile, row by row',
  ).toEqual([
    'Qwen3-27B',
    'Coder',
    'Qwen3-27B_cp01',
    'Coder',
    'Qwen3-27B',
    'Edge',
  ])
  expect(
    section.querySelectorAll('[tabindex]').length,
    'no tabindex in the section',
  ).toBe(0)
})

// ── 93.6: the line of the fold (jsdom sees the markup, not the sheet) ───

test('93.6: each row’s first cell holds the muted Instance profile line after its configuration link, filled with the profile link', async () => {
  const { section } = await page({}, THREE, ['coder', 'edge'])
  const lines = [
    ...section.querySelectorAll<HTMLElement>(
      'tbody td:first-child span.used-by-inline',
    ),
  ]
  expect(
    lines.map((l) => folded(l)),
    'the words of the line, one per row',
  ).toEqual([
    en('model-profile-used-by-inline', 'Coder'),
    en('model-profile-used-by-inline', 'Coder'),
    en('model-profile-used-by-inline', 'Edge'),
  ])
  expect(
    lines.map((l) => l.querySelector('a')?.getAttribute('href')),
    'the line links the same profile as the column',
  ).toEqual([
    instanceProfileHref('coder'),
    instanceProfileHref('coder'),
    instanceProfileHref('edge'),
  ])
  expect(
    lines.every((l) => l.classList.contains('muted')),
    'the line is muted',
  ).toBe(true)
  expect(
    lines.every((l) => l.previousElementSibling?.tagName === 'A'),
    'the line follows the configuration link',
  ).toBe(true)
})

// ── 93.8: the strings ───────────────────────────────────────────────────

const WORDS: Array<[string, string]> = [
  [
    'model-profile-used-by-intro',
    'Context, GPUs, layers, batch and cache are set in each configuration, not on this page.',
  ],
  ['model-profile-used-by-column-profile', 'Instance profile'],
  ['model-profile-used-by-inline', 'Instance profile: {0}'],
  [
    'model-profile-delete-blocked',
    'Cannot be deleted while it has configurations: remove each from its instance profile first, as listed under Used by.',
  ],
]

test.each(WORDS)(
  '93.8: en_US.json holds the brief words of %s',
  (key, words) => {
    const table: Record<string, string> = strings
    expect(table[key], 'the words of the brief').toBe(words)
  },
)

test('93.8: en_US.json holds neither retired key, model-profile-placement-elsewhere nor model-profile-shadows-item', () => {
  const table: Record<string, string> = strings
  expect(
    Object.keys(table).filter((k) =>
      [
        'model-profile-placement-elsewhere',
        'model-profile-shadows-item',
      ].includes(k),
    ),
  ).toEqual([])
})

// ── 93.9: the Delete's reason names the section ─────────────────────────

test('93.9: the Delete is described by the reason, which names the Used by section', async () => {
  const { main } = await page({}, TWO_OF_CODER, ['coder'])
  const del = deleteButton(main)
  expect(del.getAttribute('aria-disabled'), 'Delete waits').toBe('true')
  const reason = document.getElementById(
    del.getAttribute('aria-describedby') ?? '',
  )
  expect(reason?.textContent, 'the reason says where to look').toBe(
    'Cannot be deleted while it has configurations: remove each from its instance profile first, as listed under Used by.',
  )
})
