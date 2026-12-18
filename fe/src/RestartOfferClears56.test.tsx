// Brief 56 (fe/briefs/56-restart-offer-clears.md, sections 0 to 2): the restart
// offer (`RestartOffer.tsx`) and the restart sentence of each Save bar, the
// rename and the instance profile section drop each button once its restart is
// sent, the sentence shrinks to the instances still to restart, and the offer
// leaves one paragraph once the last one has restarted. RO.1 to RO.12, one
// test per behaviour. The instance page's two lines (RO.13 to RO.16) are in
// InstancePageRestartLines56.test.tsx. The strings are read from
// strings/en_US.json (`words`), since the brief's new key is not in the
// harness's EN mirror and no test here needs it there.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import App from './App.tsx'
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileHref, modelProfileHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  deferred,
  fakeBff,
  modelProfileDoc,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

/** The strings file's text of `key`, `{n}` filled; `[key]` when it has none,
 *  so a key the brief asks for and the file lacks reads as a red. */
function words(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key] ?? `[${key}]`
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

const INSTANCES: Instance[] = [
  { id: 'alpha', engine: 'llama.cpp', state: 'inactive', label: 'Alpha rig' },
  { id: 'beta', engine: 'llama.cpp', state: 'inactive', label: 'Beta rig' },
  { id: 'gamma', engine: 'llama.cpp', state: 'inactive', label: 'Gamma rig' },
]

const SERVER_PUT = '/api/profiles/server/default'
const MODEL_ID = 'Qwen3-27B'
const MODEL_PUT = `/api/profiles/model/${MODEL_ID}`
const RENAME_ID = 'e5f6a7b8'
const RENAME_PUT = `/api/profiles/model/${RENAME_ID}/name`
const NEW_NAME = 'Qwen garden'
const PROFILE = 'office'
const SWITCH_PUT = `/api/profiles/instance/${PROFILE}/server`

afterEach(() => {
  cleanup()
  startAt('')
})

// ── Helpers every group shares ──────────────────────────────────────────

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

function inactive(el: HTMLElement): boolean {
  return (
    (el as HTMLButtonElement).disabled ||
    el.getAttribute('aria-disabled') === 'true'
  )
}

/** The offer's buttons on screen, in DOM order. */
function offerButtons(root: HTMLElement): HTMLButtonElement[] {
  return within(root).queryAllByRole('button', {
    name: /^Restart /,
  }) as HTMLButtonElement[]
}

function offerNames(root: HTMLElement): string[] {
  return offerButtons(root).map((b) => text(b))
}

function offerButton(root: HTMLElement, name: string): HTMLButtonElement {
  return within(root).getByRole('button', {
    name: words('restart-offer-button', name),
  }) as HTMLButtonElement
}

function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').not.toBeNull()
  return el as HTMLElement
}

/** The Save bar's own status line (the offer's status is another role=status). */
function barStatus(main: HTMLElement): string {
  const el = bar(main).querySelector('.save-status')
  expect(el, 'the bar has its status line').not.toBeNull()
  return text(el)
}

function saveButton(main: HTMLElement): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: words('save-button'),
  }) as HTMLButtonElement
}

/** The paragraph the offer leaves (RO.3), by its text. */
function leftParagraph(main: HTMLElement, wanted: string): HTMLElement {
  const [p] = wholeAll(main, wanted, 'p:not([role])')
  if (p === undefined) throw new Error(`no paragraph says: ${wanted}`)
  return p
}

/** The elements of `root` whose whole text is `wanted`, the deepest ones: a name
 *  inside a link splits the sentence over text nodes, so a text query no longer
 *  finds it (118 RC118.3). */
function wholeAll(
  root: HTMLElement,
  wanted: string,
  selector = '*',
): HTMLElement[] {
  const norm = (el: Element) =>
    (el.textContent ?? '').replace(/\s+/g, ' ').trim()
  return [...root.querySelectorAll<HTMLElement>(selector)].filter(
    (el) =>
      norm(el) === wanted && ![...el.children].some((c) => norm(c) === wanted),
  )
}

/** The links of an element: their text and href, in order. */
function linksOf(el: Element): [string, string | null][] {
  return [...el.querySelectorAll('a')].map((a) => [
    a.textContent ?? '',
    a.getAttribute('href'),
  ])
}

/** The rename's outcome line: the status that starts with its words. */
function renameLine(main: HTMLElement): string | undefined {
  return within(main)
    .queryAllByRole('status')
    .map((el) => text(el))
    .find((t) => t.startsWith('Name saved:'))
}

/** The status and alert lines of `root` (live regions) that hold `wanted`. */
function liveTexts(root: HTMLElement): string[] {
  return [
    ...within(root).queryAllByRole('status'),
    ...within(root).queryAllByRole('alert'),
  ].map((el) => text(el))
}

// ── The server profile page's Save bar (ServerForm), RO.1 to RO.9, RO.11 ─

async function serverSave(
  answer: NonNullable<BffOptions['serverProfileSave']>,
  options: BffOptions = {},
) {
  startAt('#/profiles/server/default')
  const bff = fakeBff({
    instances: INSTANCES,
    serverProfileSave: answer,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: words('server-network'),
  })
  await within(main).findByRole('button', { name: words('save-button') })
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '17')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', SERVER_PUT)).toHaveLength(1))
  await waitFor(() =>
    expect(barStatus(main), 'the save answered').not.toBe(words('save-saving')),
  )
  return { bff, main }
}

const THREE = {
  revision: 'r-2',
  running: ['alpha', 'beta', 'gamma'],
  notConverged: [],
}

test('56 RO.8: a restart refused 409 leaves both buttons enabled, the sentence naming both, and the refusal in the alert', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    {
      run: () =>
        reply(409, { key: 'instance-no-model-profiles', args: ['alpha'] }),
    },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      text(
        within(main)
          .getByText(words('api-instance-no-model-profiles', 'Alpha rig'))
          .closest('[role="alert"]'),
      ),
    ).toBe(words('api-instance-no-model-profiles', 'Alpha rig')),
  )
  expect(offerNames(main), 'both buttons stay').toEqual([
    words('restart-offer-button', 'Alpha rig'),
    words('restart-offer-button', 'Beta rig'),
  ])
  expect(
    offerButtons(main).map((b) => inactive(b)),
    'both enabled again',
  ).toEqual([false, false])
  expect(barStatus(main), 'the sentence keeps every name').toBe(
    words('save-saved-restart-ids', 'Alpha rig, Beta rig'),
  )
})

test('56 RO.8: a restart answered 504 client-timeout keeps its button, shows write-timeout, and reads the instance list again', async () => {
  const { bff, main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  const reads = bff.to('GET', '/api/instances').length
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      text(
        within(main)
          .getByText(words('write-timeout'))
          .closest('[role="alert"]'),
      ),
    ).toBe(words('write-timeout')),
  )
  expect(offerNames(main), 'the button stays').toContain(
    words('restart-offer-button', 'Alpha rig'),
  )
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/instances').length,
      'the list read again',
    ).toBeGreaterThan(reads),
  )
})

test('56 RO.8: a restart answered 401 keeps the buttons and the sentence with every name, and the Sign in shows', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(401, { key: 'session-required', args: [] }) },
  )
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(
      within(main).queryByText(words('session-ended-retry')),
    ).not.toBeNull(),
  )
  expect(offerNames(main), 'both buttons stay').toHaveLength(2)
  expect(barStatus(main), 'the sentence keeps both names').toBe(
    words('save-saved-restart-ids', 'Alpha rig, Beta rig'),
  )
  expect(
    within(main).queryByRole('button', { name: words('session-sign-in') }),
    'the Sign in shows',
  ).not.toBeNull()
})

test('56 RO.8: after a refusal, the same button restarts and its button goes (RO.1)', async () => {
  let n = 0
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    {
      run: () => {
        n += 1
        return n === 1
          ? reply(409, { key: 'instance-no-model-profiles', args: ['alpha'] })
          : reply(204)
      },
    },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() => expect(n).toBe(1))
  await waitFor(() =>
    expect(
      within(main).queryByText(
        words('api-instance-no-model-profiles', 'Alpha rig'),
      ),
    ).not.toBeNull(),
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(offerNames(main), 'the restarted instance’s button goes').toEqual([
      words('restart-offer-button', 'Beta rig'),
    ]),
  )
})

test('56 RO.1: a restart answered 204 removes its button only, the other buttons keep their order and are enabled, and the instance list is read again', async () => {
  const { bff, main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(204),
  })
  const reads = bff.to('GET', '/api/instances').length
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(offerNames(main), 'Beta’s button goes').toEqual([
      words('restart-offer-button', 'Alpha rig'),
      words('restart-offer-button', 'Gamma rig'),
    ]),
  )
  expect(
    offerButtons(main).map((b) => inactive(b)),
    'the others are enabled',
  ).toEqual([false, false])
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/instances').length,
      'the list read again',
    ).toBeGreaterThan(reads),
  )
})

test('56 RO.2: with one of two restarted, the Save bar sentence names only the instance still to restart', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(barStatus(main), 'the sentence shrinks in the same render').toBe(
      words('save-saved-restart-ids', 'Beta rig'),
    ),
  )
})

test('56 RO.3: the last instance restarted removes the offer’s buttons, empties the sentence, and leaves the paragraph naming it', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      wholeAll(main, words('restart-offer-sent', 'Alpha rig'))[0] ?? null,
    ).not.toBeNull(),
  )
  expect(offerButtons(main), 'no button left').toEqual([])
  expect(barStatus(main), 'the sentence is empty').toBe('')
  expect(
    leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    'the paragraph is in the bar',
  ).toBeTruthy()
  expect(
    bar(main).contains(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ),
  ).toBe(true)
  expect(
    linksOf(leftParagraph(main, words('restart-offer-sent', 'Alpha rig'))),
    'the name is a link to the instance page (118 RC118.1)',
  ).toEqual([['Alpha rig', '#/instances/alpha']])
})

test('56 RO.3: the last paragraph is not a live region: no status or alert holds it (RO.7)', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  const p = await waitFor(() =>
    leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
  )
  expect(p.closest('[role="status"], [role="alert"]'), 'not live').toBeNull()
  expect(liveTexts(main), 'no live line holds it').not.toContain(
    words('restart-offer-sent', 'Alpha rig'),
  )
})

test('56 RO.3 (and RO.11): the paragraph uses the offer’s status class and sits in the bar where the offer was', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  const p = await waitFor(() =>
    leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
  )
  expect(p.classList.contains('restart-offer-status')).toBe(true)
  expect(p.getAttribute('tabindex'), 'focusable by script').toBe('-1')
  expect(bar(main).contains(p), 'inside the Save bar').toBe(true)
})

test('56 RO.3: with the last two restarted, the paragraph says restart-offer-sent-many with both names in the offer’s order', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Alpha rig'),
    ]),
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      leftParagraph(
        main,
        words('restart-offer-sent-many', 'Alpha rig, Beta rig'),
      ),
    ).toBeTruthy(),
  )
  expect(
    linksOf(
      leftParagraph(
        main,
        words('restart-offer-sent-many', 'Alpha rig, Beta rig'),
      ),
    ),
    'two links in the offer’s order (118 RC118.1)',
  ).toEqual([
    ['Alpha rig', '#/instances/alpha'],
    ['Beta rig', '#/instances/beta'],
  ])
})

test('56 RO.4: after the last restart the Save bar stays, and its Save button stays aria-disabled while the form is clean', async () => {
  const { bff, main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/alpha/restart')).toHaveLength(1),
  )
  await quiet(bff)
  expect(bar(main), 'the bar stays').toBeTruthy()
  expect(inactive(saveButton(main)), 'Save switched off while clean').toBe(true)
})

test('56 RO.5: after the last restart an edit removes the paragraph', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ).toBeTruthy(),
  )
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '18')
  await waitFor(() =>
    expect(
      wholeAll(main, words('restart-offer-sent', 'Alpha rig'))[0] ?? null,
    ).toBeNull(),
  )
})

test('56 RO.5: after the last restart an edit then an undo brings back neither the sentence, the offer nor the paragraph', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ).toBeTruthy(),
  )
  const box = within(main).getByRole('textbox', { name: 'Batch threads' })
  type(box, '18')
  type(box, '17')
  expect(offerButtons(main), 'no button').toEqual([])
  expect(barStatus(main), 'no sentence').not.toContain('restart')
  expect(
    wholeAll(main, words('restart-offer-sent', 'Alpha rig'))[0] ?? null,
    'no paragraph',
  ).toBeNull()
})

test('56 RO.5: after one of two restarted, an edit then an undo never brings back the restarted instance’s button', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Beta rig'),
    ]),
  )
  const box = within(main).getByRole('textbox', { name: 'Batch threads' })
  type(box, '18')
  type(box, '17')
  expect(offerNames(main)).not.toContain(
    words('restart-offer-button', 'Alpha rig'),
  )
})

test('56 RO.9: clicks in the order B, A, C: each follows RO.1 and RO.2, and the last paragraph names A, B, C in the offer’s order', async () => {
  const { main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(204),
  })
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Alpha rig'),
      words('restart-offer-button', 'Gamma rig'),
    ]),
  )
  expect(barStatus(main)).toBe(
    words('save-saved-restart-ids', 'Alpha rig, Gamma rig'),
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Gamma rig'),
    ]),
  )
  expect(barStatus(main)).toBe(words('save-saved-restart-ids', 'Gamma rig'))
  press(offerButton(main, 'Gamma rig'))
  await waitFor(() =>
    expect(
      leftParagraph(
        main,
        words('restart-offer-sent-many', 'Alpha rig, Beta rig, Gamma rig'),
      ),
    ).toBeTruthy(),
  )
})

test('56 RO.5: before the last restart, an edit then an undo brings back the remaining buttons and the shrunk sentence, never the restarted instance’s button', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Beta rig'),
    ]),
  )
  const box = within(main).getByRole('textbox', { name: 'Batch threads' })
  type(box, '18')
  type(box, '17')
  expect(offerNames(main), 'the remaining button is back').toEqual([
    words('restart-offer-button', 'Beta rig'),
  ])
  expect(barStatus(main), 'the sentence is shrunk').toBe(
    words('save-saved-restart-ids', 'Beta rig'),
  )
})

test('56 RO.6: a focused button that goes moves the focus to the next remaining button in the offer’s order', async () => {
  const { main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(204),
  })
  const [, beta] = offerButtons(main) as [HTMLButtonElement, HTMLButtonElement]
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() => {
    expect(offerNames(main)).not.toContain(
      words('restart-offer-button', 'Alpha rig'),
    )
    expect(document.activeElement, 'the focus on the next button').toBe(beta)
  })
})

test('56 RO.6: a focused last button that goes moves the focus to the previous remaining button', async () => {
  const { main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(204),
  })
  const [, beta] = offerButtons(main) as [HTMLButtonElement, HTMLButtonElement]
  press(offerButton(main, 'Gamma rig'))
  await waitFor(() => {
    expect(offerNames(main)).not.toContain(
      words('restart-offer-button', 'Gamma rig'),
    )
    expect(document.activeElement, 'the focus on the previous button').toBe(
      beta,
    )
  })
})

test('56 RO.6: the focused only button that goes moves the focus to the paragraph, which is focusable by script', async () => {
  const { main } = await serverSave(
    () => reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the paragraph').toBe(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ),
  )
})

test('56 RO.6: a focus elsewhere is not moved when a button goes', async () => {
  const { main } = await serverSave(() => reply(200, THREE), {
    run: () => reply(204),
  })
  const save = saveButton(main)
  save.focus()
  fireEvent.click(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(offerNames(main)).not.toContain(
      words('restart-offer-button', 'Beta rig'),
    ),
  )
  expect(document.activeElement, 'the focus stays on Save').toBe(save)
})

test('56 RO.7: after one of several restarted, the offer’s own status line says restart-offer-sent for it', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    { run: () => reply(204) },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      within(main)
        .queryAllByRole('status')
        .map((el) => text(el)),
    ).toContain(words('restart-offer-sent', 'Alpha rig')),
  )
})

test('56 RO.9: a refused instance and a sent one: the sent button goes, the refused one stays and the sentence still names it', async () => {
  const { main } = await serverSave(
    () =>
      reply(200, {
        revision: 'r-2',
        running: ['alpha', 'beta'],
        notConverged: [],
      }),
    {
      run: (_action, id) =>
        id === 'alpha'
          ? reply(409, { key: 'instance-no-model-profiles', args: ['alpha'] })
          : reply(204),
    },
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      within(main).queryByText(
        words('api-instance-no-model-profiles', 'Alpha rig'),
      ),
    ).not.toBeNull(),
  )
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Alpha rig'),
    ]),
  )
  expect(barStatus(main)).toBe(words('save-saved-restart-ids', 'Alpha rig'))
})

test('56 RO.10 (Save bar, the model profile page): the last success empties the sentence and leaves the paragraph', async () => {
  startAt(`#/profiles/model/${MODEL_ID}`)
  const bff = fakeBff({
    instances: INSTANCES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          { revision: 'r1', values: { embeddings: 'true', pooling: 'mean' } },
        ),
      ),
    modelProfileSave: () =>
      reply(200, { revision: 'r2', running: true, restart: ['alpha'] }),
    run: () => reply(204),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL_ID })
  await within(main).findByRole('button', { name: words('save-button') })
  fireEvent.change(
    within(main).getByRole('combobox', {
      name: words('model-profile-pooling'),
    }),
    { target: { value: 'rank' } },
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', MODEL_PUT)).toHaveLength(1))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Alpha rig'),
    ]),
  )
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ).toBeTruthy(),
  )
  expect(barStatus(main), 'the sentence is empty').toBe('')
})

test('56 RO.4 (Settings not applied Notice): the notice of the save stays after the restart of its instance', async () => {
  startAt(`#/profiles/model/${MODEL_ID}`)
  const bff = fakeBff({
    instances: INSTANCES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          { revision: 'r1', values: { embeddings: 'true', pooling: 'mean' } },
        ),
      ),
    modelProfileSave: () =>
      reply(200, {
        revision: 'r2',
        running: true,
        restart: ['alpha'],
        notConverged: [{ instance: 'alpha', key: 'device', args: [] }],
      }),
    run: () => reply(204),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL_ID })
  await within(main).findByRole('button', { name: words('save-button') })
  fireEvent.change(
    within(main).getByRole('combobox', {
      name: words('model-profile-pooling'),
    }),
    { target: { value: 'rank' } },
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', MODEL_PUT)).toHaveLength(1))
  const alerts = () =>
    within(bar(main))
      .queryAllByRole('alert')
      .map((el) => text(el))
      .filter((t) => t.includes('Alpha rig'))
  await waitFor(() => expect(alerts()).toHaveLength(1))
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/alpha/restart')).toHaveLength(1),
  )
  await quiet(bff)
  expect(alerts(), 'the notice still stands').toHaveLength(1)
})

// ── The rename (ModelProfilePage's pencil), RO.2 and RO.3 ─────────────────

async function renameWith(answer: NonNullable<BffOptions['profileRename']>) {
  startAt(modelProfileHref(RENAME_ID))
  const bff = fakeBff({
    instances: INSTANCES,
    profileNames: () =>
      reply(200, {
        server: {},
        instance: {},
        model: { [RENAME_ID]: 'Qwen chat' },
      }),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {},
          { id: RENAME_ID, name: 'Qwen chat', usedBy: [], revision: 'r1' },
        ),
      ),
    profileRename: answer,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: 'Qwen chat' })
  fireEvent.click(
    within(main).getByRole('button', { name: words('profile-name-edit') }),
  )
  const box = await within(main).findByRole('textbox', {
    name: words('profile-name-label'),
  })
  fireEvent.change(box, { target: { value: NEW_NAME } })
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() => expect(bff.to('PUT', RENAME_PUT)).toHaveLength(1))
  return { bff, main }
}

// 91.9 (amends 56 RO.2, RO.3 and RO.7 of the rename): a rename's outcome is
// profile-name-saved whatever runs; its restart line and its restart offer are
// retired, so these pins read the outcome only.
const RENAME_LINE = () => words('profile-name-saved', NEW_NAME)

test('56 RO.2 (amended by 91.9): a rename answering two running instances offers no restart and says only the name saved', async () => {
  const { main } = await renameWith(() =>
    reply(200, { running: ['alpha', 'beta'], notConverged: [] }),
  )
  await waitFor(() => expect(renameLine(main)).toBe(RENAME_LINE()))
  expect(offerButtons(main), 'no restart offer (91.9)').toHaveLength(0)
})

test('56 RO.3 (amended by 91.9): a rename with two running instances leaves no restart button and no restart sentence', async () => {
  const { main } = await renameWith(() =>
    reply(200, { running: ['alpha', 'beta'], notConverged: [] }),
  )
  await waitFor(() => expect(renameLine(main)).toBe(RENAME_LINE()))
  expect(offerNames(main), 'no restart button (91.9)').toEqual([])
  expect(main.textContent ?? '', 'no restart sentence (91.9)').not.toContain(
    'Alpha rig, Beta rig',
  )
})

test('56 RO.7 (review, amended by 91.9): the outcome shows once, after the answer, in a status of its own', async () => {
  const answer = deferred()
  const { main } = await renameWith(() => answer.promise)
  answer.resolve(reply(200, { running: ['alpha'], notConverged: [] }))
  await waitFor(() => expect(renameLine(main)).toBe(RENAME_LINE()))
  const lines = within(main)
    .queryAllByRole('status')
    .filter((el) => text(el).startsWith('Name saved:'))
  expect(lines, 'the outcome shows once').toHaveLength(1)
})

// ── The instance profile section's switch (InstanceProfilePage), RO.1-3 ───

const SERVERS: ServerProfile[] = [
  { id: 'default', tags: [], port: 8080 },
  { id: 'fast', tags: [], port: 8081 },
]

const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: ['default'],
  },
]

function profileDoc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [{ id: 'Qwen3-27B', keys: 0 }],
    usedBy: ['default'],
    revision: 'r1',
  }
}

async function switchLoaded(
  answer: NonNullable<BffOptions['instanceProfileServerSet']>,
) {
  startAt(instanceProfileHref(PROFILE))
  const bff = fakeBff({
    instances: INSTANCES,
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, profileDoc()),
    serverProfiles: SERVERS,
    instanceProfileServerSet: answer,
    run: () => reply(204),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: words('instance-profile-server-title'),
  })
  const s = (h2.closest('section') ?? h2.parentElement) as HTMLElement
  fireEvent.change(
    within(s).getByRole('combobox', {
      name: words('instance-profile-server-switch-label'),
    }),
    { target: { value: 'fast' } },
  )
  press(
    within(s).getByRole('button', {
      name: words('instance-profile-server-switch'),
    }),
  )
  await waitFor(() => expect(bff.to('PUT', SWITCH_PUT)).toHaveLength(1))
  return { bff, main, s }
}

test('56 RO.1: on the instance profile section, a restart sent removes its button and leaves the others enabled', async () => {
  const { main } = await switchLoaded(() =>
    reply(200, { running: ['alpha', 'beta'], notConverged: [] }),
  )
  await waitFor(() => expect(offerButtons(main)).toHaveLength(2))
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(offerNames(main)).toEqual([
      words('restart-offer-button', 'Beta rig'),
    ]),
  )
  expect(inactive(offerButtons(main)[0]!), 'enabled again').toBe(false)
})

test('56 RO.2: on the instance profile section, the status line keeps its switched words while the offer shrinks', async () => {
  const { main, s } = await switchLoaded(() =>
    reply(200, { running: ['alpha', 'beta'], notConverged: [] }),
  )
  await waitFor(() => expect(offerButtons(main)).toHaveLength(2))
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() => expect(offerButtons(main)).toHaveLength(1))
  expect(
    within(s).queryByText(words('instance-profile-server-switched', 'fast')),
    'the section’s own line is unchanged',
  ).not.toBeNull()
})

test('56 RO.3: on the instance profile section, the last restart leaves the paragraph naming both and no button', async () => {
  const { main } = await switchLoaded(() =>
    reply(200, { running: ['alpha', 'beta'], notConverged: [] }),
  )
  await waitFor(() => expect(offerButtons(main)).toHaveLength(2))
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() => expect(offerButtons(main)).toHaveLength(1))
  press(offerButton(main, 'Beta rig'))
  await waitFor(() =>
    expect(
      leftParagraph(
        main,
        words('restart-offer-sent-many', 'Alpha rig, Beta rig'),
      ),
    ).toBeTruthy(),
  )
  expect(offerButtons(main)).toEqual([])
})

// ── The entry page's Save bar: one test, the last success empties it (RO.10) ─

test('56 RO.10 (Save bar, the instance profile entry page): the last success empties the sentence', async () => {
  startAt(
    `#/profiles/instance/${PROFILE}/models/${encodeURIComponent('Qwen3-27B')}`,
  )
  const entry = `/api/profiles/instance/${PROFILE}/models/Qwen3-27B`
  const bff = fakeBff({
    instances: INSTANCES,
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'default',
        models: [{ id: 'Qwen3-27B', keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-2', running: ['alpha'], notConverged: [] }),
    run: () => reply(204),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: 'Qwen3-27B' })
  await quiet(bff)
  const save = within(main).getByRole('button', { name: words('save-button') })
  const box = document.getElementById(
    `${fieldId('ctx-size')}-control`,
  ) as HTMLInputElement
  type(box, '16384')
  press(save)
  await waitFor(() => expect(bff.to('PUT', entry)).toHaveLength(1))
  press(offerButton(main, 'Alpha rig'))
  await waitFor(() =>
    expect(
      leftParagraph(main, words('restart-offer-sent', 'Alpha rig')),
    ).toBeTruthy(),
  )
  const status = bar(main).querySelector('.save-status')
  expect(text(status), 'the sentence is empty').toBe('')
})

// ── The strings file (RO.12) ───────────────────────────────────────────────

test('56 RO.12: strings/en_US.json holds restart-offer-sent-many with the brief’s English', () => {
  expect((strings as Record<string, string>)['restart-offer-sent-many']).toBe(
    '{0} are restarting: their pages show when they are running again.',
  )
})

test('56 RO.6 (designer review): a focus the user moves elsewhere while a restart is in flight stays there when the button goes', async () => {
  const gate = deferred()
  const { main } = await serverSave(() => reply(200, THREE), {
    run: () => gate.promise,
  })
  press(offerButton(main, 'Alpha rig'))
  const field = within(main).getByRole('textbox', { name: 'Batch threads' })
  field.focus()
  gate.resolve(reply(204))
  await waitFor(() =>
    expect(offerNames(main)).not.toContain(
      words('restart-offer-button', 'Alpha rig'),
    ),
  )
  await waitFor(() =>
    expect(
      document.activeElement,
      'the focus stays where the user put it',
    ).toBe(field),
  )
})

test('56 RO.5 (coordinator ruling): with two instances none restarted, an edit hides the offer and the sentence, and an undo to the saved values brings back both buttons and the full sentence', async () => {
  const { main } = await serverSave(() =>
    reply(200, {
      revision: 'r-2',
      running: ['alpha', 'beta'],
      notConverged: [],
    }),
  )
  expect(offerNames(main)).toHaveLength(2)
  const box = within(main).getByRole('textbox', { name: 'Batch threads' })
  type(box, '18')
  await waitFor(() =>
    expect(offerButtons(main), 'the offer hides on the edit').toEqual([]),
  )
  expect(barStatus(main), 'the sentence hides on the edit').not.toContain(
    'restart',
  )
  type(box, '17')
  expect(offerNames(main), 'both buttons come back').toEqual([
    words('restart-offer-button', 'Alpha rig'),
    words('restart-offer-button', 'Beta rig'),
  ])
  expect(barStatus(main), 'the full sentence comes back').toBe(
    words('save-saved-restart-ids', 'Alpha rig, Beta rig'),
  )
})
