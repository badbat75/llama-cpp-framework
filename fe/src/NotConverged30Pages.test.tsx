// Brief 30 (fe/briefs/30-not-converged.md), slice N2, criteria N2.5 and N2.6:
// the model profile page and the model entry page take the rows of a save as
// the server profile page does (NotConverged30Server.test.tsx): N2.2 (the
// status and the rows in the bar), N2.3 (no rows, as today) and N2.4 (the rows
// stay until an edit, the next Save or a Reload). The same five checks run on
// both pages, from one table. "30 N2.n" is the brief's criterion n. The whole
// app renders against the fake bff (mocked fetch).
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
import { instanceHref, instanceProfileModelHref } from './route.ts'
import { fieldId } from './ModelProfileCards.tsx'
import {
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  MODEL_PROFILE_ID,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const NAME = 'Edge'
const MODEL = MODEL_PROFILE_ID
const PROFILE = 'office'
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const MODEL_PUT = `/api/profiles/model/${MODEL}`

/** A row the manager sends for the instance `id`: the memory reason of brief 11. */
function row(id: string) {
  return {
    instance: id,
    key: 'model-profile-over-memory',
    args: [MODEL, id, '2048', '1024'],
  }
}

/** The words the bar shows for the instances `names`, each once, in order (30 N3.2). */
function barWords(...names: string[]): string {
  return en('unfit-bar', names.join(', '))
}

const INSTANCES = [
  { id: 'default', engine: 'llama.cpp', state: 'active', label: NAME },
  { id: 'coder', engine: 'llama.cpp', state: 'inactive', label: 'Coder' },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]

/** One page under test: where it lives, the write it sends and how an edit is made. */
type Page = {
  name: string
  hash: string
  /** The route of the save, and the fake's option that answers it. */
  put: string
  answerWith: (
    answer: (body: unknown, n: number) => ReturnType<typeof reply>,
  ) => BffOptions
  /** The page's read, once, for the page to be loaded. */
  load: BffOptions
  /** Two values an edit can set, each unlike the other and the read's. */
  values: [string, string]
  /** Sets the page's value to `to`. */
  edit: (main: HTMLElement, to: string) => void
  /** The page's own loaded mark: the heading the read renders. */
  ready: (main: HTMLElement) => Promise<unknown>
}

const PAGES: Page[] = [
  {
    name: 'the model profile page (N2.5)',
    hash: `#/profiles/model/${MODEL}`,
    put: MODEL_PUT,
    values: ['rank', 'none'],
    answerWith: (answer) => ({
      modelProfileSave: (body, _id, n) => answer(body, n),
    }),
    load: {
      modelProfile: () =>
        reply(
          200,
          modelProfileDoc(
            {},
            {
              revision: 'r1',
              values: { embeddings: 'true', pooling: 'mean' },
            },
          ),
        ),
    },
    edit: (main, to) =>
      fireEvent.change(
        within(main).getByRole('combobox', {
          name: en('model-profile-pooling'),
        }),
        { target: { value: to } },
      ),
    ready: (main) =>
      within(main).findByRole('button', { name: en('save-button') }),
  },
  {
    name: 'the model entry page (N2.6)',
    hash: instanceProfileModelHref(PROFILE, MODEL),
    put: ENTRY,
    values: ['16384', '4096'],
    answerWith: (answer) => ({
      instanceProfileModelSave: (body, _profile, _model, n) => answer(body, n),
    }),
    load: {
      instanceProfiles: POOL,
      instanceProfile: () =>
        reply(200, {
          id: PROFILE,
          server: SERVER,
          models: [{ id: MODEL, keys: 10 }],
          usedBy: ['default'],
          revision: 'r1',
        }),
      instanceProfileModelEntry: () =>
        reply(200, instanceProfileModelEntryDoc()),
      modelProfile: () =>
        reply(200, modelProfileDoc({}, { enabled: undefined })),
      serverProfiles: SERVERS,
      modelProfiles: MODEL_POOL,
    },
    edit: (_main, to) =>
      fireEvent.change(
        document.getElementById(`${fieldId('ctx-size')}-control`)!,
        { target: { value: to } },
      ),
    ready: (main) =>
      within(main).findByRole('button', { name: en('save-button') }),
  },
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

/** The Save bar of the page. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the Save bar').not.toBeNull()
  return el as HTMLElement
}

/** The bar's status line. */
function statusEl(main: HTMLElement): HTMLElement {
  const el = bar(main).querySelector<HTMLElement>('p.save-status')
  expect(el, 'the status line').not.toBeNull()
  return el!
}

function statusText(main: HTMLElement): string {
  return statusEl(main).textContent ?? ''
}

function rowBoxes(main: HTMLElement): HTMLElement[] {
  return Array.from(
    bar(main).querySelectorAll<HTMLElement>('div[role="alert"]'),
  )
}

function rowLines(main: HTMLElement): string[] {
  return rowBoxes(main).flatMap((box) =>
    Array.from(box.querySelectorAll('p.notice > span')).map(
      (p) => p.textContent ?? '',
    ),
  )
}

function saveButton(main: HTMLElement): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: en('save-button'),
  }) as HTMLButtonElement
}

/** Opens the page with `options`, its read in, and returns the parts a test uses. */
async function open(page: Page, options: BffOptions) {
  startAt(page.hash)
  const bff = fakeBff({ instances: INSTANCES, ...page.load, ...options })
  render(<App />)
  const main = screen.getByRole('main')
  await page.ready(main)
  return { bff, main }
}

/** Edits the page, presses Save and waits for the one more write of `page`. */
async function save(
  page: Page,
  main: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
  to: string,
) {
  page.edit(main, to)
  const n = bff.to('PUT', page.put).length
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', page.put)).toHaveLength(n + 1))
}

for (const page of PAGES) {
  test(`30 N2.2 (as 30 N3.2 and N3.3 amend it): ${page.name}: a 200 with rows and no running reads save-saved with class saved-unfit, and the rows are one line of the bar`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, {
          revision: `r-${n}`,
          running: [],
          notConverged: [row('default')],
        }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
    expect(statusEl(main).classList.contains('saved-unfit'), 'the class').toBe(
      true,
    )
    expect(
      rowBoxes(main)[0]!.classList.contains('not-converged-rows'),
      'the rows box',
    ).toBe(true)
    expect(rowLines(main)).toEqual([barWords(NAME)])
  })

  test(`30 N3.2: ${page.name}: a name the list has is a link to its instance page, and one it lacks reads name-unread as plain text`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, {
          revision: `r-${n}`,
          running: [],
          notConverged: [row('default'), row('deadbeef')],
        }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() => expect(rowLines(main)).toHaveLength(1))
    const links = within(bar(main)).getAllByRole('link')
    expect(
      links.map((l) => l.textContent),
      'the one link',
    ).toEqual([NAME])
    expect(links[0]!.getAttribute('href')).toBe(instanceHref('default'))
    expect(rowLines(main)).toEqual([barWords(NAME, en('name-unread'))])
    expect(bar(main).textContent, 'no id in the bar').not.toContain('deadbeef')
  })

  test(`30 N2.2: ${page.name}: with running too, the status is save-saved-restart-ids and the rows stand above the Restart offer`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, {
          revision: `r-${n}`,
          running: ['coder'],
          notConverged: [row('default')],
        }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() =>
      expect(statusText(main)).toBe(en('save-saved-restart-ids', 'Coder')),
    )
    expect(rowLines(main)).toEqual([barWords(NAME)])
    expect(
      within(bar(main)).getByRole('button', {
        name: en('restart-offer-button', 'Coder'),
      }),
    ).toBeTruthy()
  })

  test(`30 N2.3: ${page.name}: a 200 with an empty notConverged reads save-saved and shows no rows`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, { revision: `r-${n}`, running: [], notConverged: [] }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
    expect(rowBoxes(main)).toHaveLength(0)
  })

  test(`30 N2.4: ${page.name}: an edit takes the rows away with the status`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, {
          revision: `r-${n}`,
          running: [],
          notConverged: [row('default')],
        }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() => expect(rowLines(main)).toHaveLength(1))
    page.edit(main, page.values[1])
    expect(statusText(main)).toBe(en('save-unsaved'))
    expect(rowBoxes(main)).toHaveLength(0)
  })

  test(`30 N2.4: ${page.name}: the next Save takes the rows away when its answer has none`, async () => {
    let saves = 0
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        ++saves === 1
          ? reply(200, {
              revision: `r-${n}`,
              running: [],
              notConverged: [row('default')],
            })
          : reply(200, { revision: `r-${n}`, running: [], notConverged: [] }),
      ),
    )
    await save(page, main, bff, page.values[0])
    await waitFor(() => expect(rowLines(main)).toHaveLength(1))
    await save(page, main, bff, page.values[1])
    await waitFor(() => expect(statusText(main)).toBe(en('save-saved')))
    expect(rowBoxes(main)).toHaveLength(0)
  })

  test(`30 N2.4: ${page.name}: the save counts as done: the form is clean, the focus stays on Save changes, and the rows stay until an edit`, async () => {
    const { bff, main } = await open(
      page,
      page.answerWith((_b, n) =>
        reply(200, {
          revision: `r-${n}`,
          running: [],
          notConverged: [row('default')],
        }),
      ),
    )
    const button = saveButton(main)
    page.edit(main, page.values[0])
    button.focus()
    fireEvent.click(button)
    await waitFor(() => expect(rowLines(main)).toHaveLength(1))
    expect(
      button.getAttribute('aria-disabled'),
      'clean: the save is held',
    ).toBe('true')
    expect(document.activeElement, 'the focus stays on Save changes').toBe(
      button,
    )
    expect(bff.to('PUT', page.put), 'one write').toHaveLength(1)
  })
}
