// Brief 91 (fe/briefs/91-rename-configuration.md), slice 34c: a configuration's
// name is a field on its entry page (the instance profile's model entry), saved
// by the page's own Save with the other edits. Criteria 91.1 to 91.10; the test
// names cite them. The model profile page's amended tests are in
// NamesPagesV2dModel.test.tsx and NamesPagesV2eModel.test.tsx, and the UX states
// in fe/ux/check.js (Shadows88cUx.test.ts pins them).
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the 320 px and
// 200 % layout of 91.1, 91.5 and 91.7, the focus scrolled above the Save bar,
// and the copy panel's and "reinit" behaviour, which need a browser (UX check).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import { instanceProfileModelHref } from './route.ts'
import {
  DEVICES,
  INSTANCES,
  deferred,
  en,
  fakeBff,
  instanceName,
  instanceProfileModelEntryDoc,
  navigate,
  quiet,
  reply,
  serverDoc,
  startAt,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture (Shadows88c's: `coder` holds Qwen3-27B_cp01) ────────────

const PROFILE = 'coder'
/** The configuration under test, named Qwen3-27B_cp01, a Shadow of SOURCE. */
const SHADOW = '9c0d1e2f'
const NAME = 'Qwen3-27B_cp01'
/** The model profile the configuration serves, named Qwen3-27B. */
const SOURCE = '1ffa699d'
/** The pool's other configuration, named Qwen3-27B (a taken name for 91.5). */
const OTHER_SHADOW = '5e6f7a8b'

const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${SHADOW}`

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B' },
}

/** The page's read of the instance profile: its rows, the Shadows among them. */
function profileDoc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: [
      {
        id: OTHER_SHADOW,
        name: 'Qwen3-27B',
        shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
        keys: 0,
      },
      {
        id: SHADOW,
        name: NAME,
        shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
        keys: 0,
      },
    ],
    usedBy: [],
    revision: 'r1',
  }
}

type Save = (body: unknown, n: number) => Response | Promise<Response>

type Setup = {
  /** The name the entry holds when the page reads it. */
  name?: string
  /** Where the page is opened (the id form by default). */
  hash?: string
  /** The running instance ids the save answers. */
  running?: string[]
  /** The save's answer, given the parsed body and the save's number. */
  save?: Save
}

/** The mounted app on the entry. The read and the save keep the entry's name
 *  and revision as the bff does: a save that sends `display-name` renames it,
 *  and every save takes a new revision. */
async function open(setup: Setup = {}) {
  const state = { name: setup.name ?? NAME, revision: 'r-1' }
  const hash = setup.hash ?? instanceProfileModelHref(PROFILE, SHADOW)
  startAt(hash)
  const bff = fakeBff({
    devices: DEVICES,
    instances: INSTANCES,
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, profileDoc()),
    profileNames: () => reply(200, NAMES),
    serverProfiles: SERVERS,
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: (_profile: string, model: string) =>
      model === SHADOW || model === state.name
        ? reply(
            200,
            instanceProfileModelEntryDoc(
              {},
              {
                profile: PROFILE,
                server: 'default',
                model: SHADOW,
                name: state.name,
                shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
                revision: state.revision,
              },
            ),
          )
        : reply(404, { key: 'no-instance-profile-model', args: [] }),
    instanceProfileModelSave: (
      body: unknown,
      _p: string,
      _m: string,
      n: number,
    ) => {
      if (setup.save !== undefined) return setup.save(body, n)
      const sent = (body as { values?: Record<string, string> }).values ?? {}
      if (sent['display-name'] !== undefined) state.name = sent['display-name']
      state.revision = `r-${n + 1}`
      return reply(200, {
        revision: state.revision,
        running: setup.running ?? [],
        notConverged: [],
      })
    },
  })
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      main.querySelector('#instance-profile-entry-summary'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main, state }
}

beforeEach(() => startAt(''))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The text of an element, folded. */
function text(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The elements the field describes, in the order its aria-describedby names them. */
function describedBy(el: Element): Element[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id))
    .filter((x): x is HTMLElement => x !== null)
}

function describedText(el: Element): string[] {
  return describedBy(el).map((x) => text(x))
}

/** The name field: the textbox the label Name clients select names. */
function nameField(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  }) as HTMLInputElement
}

async function findNameField(main: HTMLElement): Promise<HTMLInputElement> {
  return (await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })) as HTMLInputElement
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

/** The warning the name gets while `typed` is a valid new name for `loaded`. */
function warningOf(loaded: string, typed: string): string {
  return en('instance-profile-entry-name-warning', loaded, typed)
}

/** The start of the warning, whatever the typed name: absent when none shows. */
function warningHead(loaded: string): string {
  return warningOf(loaded, '').split(' must be changed')[0]!
}

function type(field: HTMLInputElement, value: string): void {
  fireEvent.change(field, { target: { value } })
}

/** The save requests the page sent to this entry. */
const puts = (bff: { to: (m: string, p: string) => { body: unknown }[] }) =>
  bff.to('PUT', ENTRY_PATH)

// ── 91.1: the field, under the Summary ──────────────────────────────────

test('91.1: the name is a text field labelled Name clients select, holding the loaded name', async () => {
  const { main } = await open()
  const field = await findNameField(main)
  expect(field.value).toBe(NAME)
  expect(field.type).toBe('text')
  expect(field.className).toContain('mono')
})

test('91.1: the field is described by the hint that says the name is clients select and the rule for it', async () => {
  const { main } = await open()
  const field = await findNameField(main)
  expect(describedText(field)).toContain(en('instance-profile-entry-name-hint'))
})

test('91.1: the field sits under the Summary and above the paragraph that says what the page sets', async () => {
  const { main } = await open()
  const field = await findNameField(main)
  const summary = main.querySelector('#instance-profile-entry-summary')!
  const split = main.querySelector('#instance-profile-entry-split')!
  expect(
    summary.compareDocumentPosition(field) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the field follows the Summary',
  ).toBeTruthy()
  expect(
    field.compareDocumentPosition(split) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the paragraph follows the field',
  ).toBeTruthy()
})

test('91.1: the field keeps the input attributes of a name: no spellcheck, no autocapitalize, autocorrect or autocomplete', async () => {
  const { main } = await open()
  const field = await findNameField(main)
  expect(field.getAttribute('spellcheck')).toBe('false')
  expect(field.getAttribute('autocapitalize')).toBe('off')
  expect(field.getAttribute('autocorrect')).toBe('off')
  expect(field.getAttribute('autocomplete')).toBe('off')
})

test('91.1: an entry with no name has no name field, the page still shows its summary', async () => {
  // Positive control (red today): the same test first finds the field of a named entry.
  const named = await open()
  await findNameField(named.main)
  cleanup()
  const { main } = await open({ name: '' })
  expect(
    within(main).queryByRole('textbox', {
      name: en('instance-profile-shadow-name'),
    }),
    'no field for an entry without a name',
  ).toBeNull()
})

// ── 91.2: the field is part of the page's form ──────────────────────────

test('91.2: a letter-case change alone makes the form dirty and shows the unsaved line', async () => {
  const { main } = await open()
  type(nameField(main), 'qwen3-27b_cp01')
  await within(main).findByText(en('save-unsaved'))
})

test('91.2: Discard puts the loaded name back and clears the warning', async () => {
  const { main } = await open()
  type(nameField(main), 'qwen3-27b_cp01')
  await within(main).findByText(warningOf(NAME, 'qwen3-27b_cp01'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  await waitFor(() => expect(nameField(main).value).toBe(NAME))
  expect(main.textContent ?? '').not.toContain(warningHead(NAME))
})

test('91.2: a save that changes only a card sends no display-name', async () => {
  const { bff, main } = await open()
  // Positive control (red today): the name field the card save must leave out.
  await findNameField(main)
  await waitFor(() =>
    expect(
      main.querySelector('#model-profile-ctx-size-control'),
    ).not.toBeNull(),
  )
  fireEvent.change(main.querySelector('#model-profile-ctx-size-control')!, {
    target: { value: '2048' },
  })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = (puts(bff)[0]!.body as { values: Record<string, string> })
    .values
  expect(values['ctx-size']).toBe('2048')
  expect(Object.keys(values), 'no name sent').not.toContain('display-name')
})

test('91.2: a save that changes only the name sends the loaded values with display-name, and the revision the page read', async () => {
  const { bff, main } = await open()
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const body = puts(bff)[0]!.body as {
    values: Record<string, unknown>
    revision: string
  }
  expect(
    body.values,
    'the whole entry is saved, so the placement stays',
  ).toMatchObject({
    'display-name': 'Qwen3-27B_cp02',
    'ctx-size': '8192',
    device: 'CUDA0,ROCm0',
  })
  expect(body.revision).toBe('r-1')
})

test('91.2: the name sent is trimmed of spaces and tabs', async () => {
  const { bff, main } = await open()
  type(nameField(main), '  Qwen3-27B_cp02\t')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(
    (puts(bff)[0]!.body as { values: Record<string, string> }).values,
  ).toMatchObject({ 'display-name': 'Qwen3-27B_cp02', 'ctx-size': '8192' })
})

test('91.2: a name that equals the loaded one once trimmed is not a change: no unsaved line', async () => {
  const { main } = await open()
  type(nameField(main), `  ${NAME}\t`)
  expect(main.textContent ?? '').not.toContain(en('save-unsaved'))
})

test('91.2: a stale revision re-reads, and the typed name stays on top of the re-read', async () => {
  const { bff, main, state } = await open({
    save: (_body, n) => {
      if (n === 1) {
        state.revision = 'r-2'
        return reply(409, { key: 'stale-revision', args: [] })
      }
      return reply(200, { revision: 'r-3', running: [], notConverged: [] })
    },
  })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-rebased'))
  expect(nameField(main).value, 'the typed name is kept').toBe('Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(puts(bff)[1]!.body).toEqual({
    values: expect.objectContaining({
      'display-name': 'Qwen3-27B_cp02',
      'ctx-size': '8192',
    }),
    revision: 'r-2',
  })
})

// ── 91.3: the warning while a valid new name is typed ───────────────────

test('91.3: a valid new name shows the warning with the loaded and the typed name, described by the field, not a live region', async () => {
  const { main } = await open()
  const field = nameField(main)
  type(field, 'Qwen3-27B_cp02')
  const warning = await within(main).findByText(
    warningOf(NAME, 'Qwen3-27B_cp02'),
  )
  expect(describedBy(field), 'the field describes the warning').toContain(
    warning,
  )
  expect(
    warning.closest('[aria-live],[role="status"],[role="alert"]'),
    'the warning is not a live region',
  ).toBeNull()
})

test('91.3: the warning quotes the typed name trimmed', async () => {
  const { main } = await open()
  type(nameField(main), '  Qwen3-27B_cp02  ')
  await within(main).findByText(warningOf(NAME, 'Qwen3-27B_cp02'))
})

test('91.3: no warning shows for the untouched name', async () => {
  const { main } = await open()
  // Positive control (red today): the field whose untouched state has no warning.
  await findNameField(main)
  expect(main.textContent ?? '').not.toContain(warningHead(NAME))
})

test('91.3: no warning shows for an empty or a refused name', async () => {
  const { main } = await open()
  const field = nameField(main)
  type(field, '')
  expect(main.textContent ?? '', 'empty: no warning').not.toContain(
    warningHead(NAME),
  )
  type(field, 'Qwen garden')
  expect(main.textContent ?? '', 'refused: no warning').not.toContain(
    warningHead(NAME),
  )
})

test('91.3: the warning goes once the name is put back to the loaded one', async () => {
  const { main } = await open()
  const field = nameField(main)
  type(field, 'Qwen3-27B_cp02')
  await within(main).findByText(warningOf(NAME, 'Qwen3-27B_cp02'))
  type(field, NAME)
  expect(main.textContent ?? '').not.toContain(warningHead(NAME))
})

// ── 91.4: the client checks on the press of Save, nothing sent ──────────

test('91.4: an empty name is refused on the press of Save with field-error-required, nothing sent, focus in the input', async () => {
  const { bff, main } = await open()
  const field = nameField(main)
  type(field, '   ')
  expect(describedText(field), 'no error before the press').not.toContain(
    en('field-error-required'),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(field)).toContain(en('field-error-required')),
  )
  expect(field.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(field))
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('91.4: a name the rules refuse is refused on the press of Save with api-invalid-model-profile-id naming it, nothing sent', async () => {
  const { bff, main } = await open()
  const field = nameField(main)
  type(field, 'Qwen garden')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(field)).toContain(
      en('api-invalid-model-profile-id', 'Qwen garden'),
    ),
  )
  expect(field.getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('91.4: a refused name keeps the other edits and sends nothing', async () => {
  const { bff, main } = await open()
  await waitFor(() =>
    expect(
      main.querySelector('#model-profile-ctx-size-control'),
    ).not.toBeNull(),
  )
  const ctx = main.querySelector<HTMLInputElement>(
    '#model-profile-ctx-size-control',
  )!
  fireEvent.change(ctx, { target: { value: '2048' } })
  type(nameField(main), 'Qwen garden')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(nameField(main))).toContain(
      en('api-invalid-model-profile-id', 'Qwen garden'),
    ),
  )
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  expect(ctx.value, 'the card edit stays').toBe('2048')
})

test('91.4: the error clears when the name changes', async () => {
  const { main } = await open()
  const field = nameField(main)
  type(field, 'Qwen garden')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(field)).toContain(
      en('api-invalid-model-profile-id', 'Qwen garden'),
    ),
  )
  type(field, 'Qwen3-27B_cp02')
  expect(describedText(field)).not.toContain(
    en('api-invalid-model-profile-id', 'Qwen garden'),
  )
  expect(field.getAttribute('aria-invalid')).not.toBe('true')
})

// ── 91.5 and 91.6: the manager's refusals of the name, and the other answers

test('91.5: a 409 profile-name-taken shows the taken text with the sent name under the field, aria-invalid, focus in the input', async () => {
  const { main } = await open({
    save: () =>
      reply(409, { key: 'profile-name-taken', args: [], field: 'name' }),
  })
  const field = nameField(main)
  type(field, 'Qwen3-27B')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(field)).toContain(
      en('instance-profile-shadow-name-taken', 'Qwen3-27B'),
    ),
  )
  expect(field.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(field))
})

test('91.6: after a taken refusal, another name saves with the same revision and no re-read of the entry', async () => {
  const { bff, main } = await open({
    save: (_body, n) =>
      n === 1
        ? reply(409, { key: 'profile-name-taken', args: [], field: 'name' })
        : reply(200, { revision: 'r-2', running: [], notConverged: [] }),
  })
  type(nameField(main), 'Qwen3-27B')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await quiet(bff)
  const reads = bff.to('GET', ENTRY_PATH).length
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect((puts(bff)[1]!.body as { revision: string }).revision).toBe('r-1')
  expect(bff.to('GET', ENTRY_PATH), 'no re-read').toHaveLength(reads)
})

test('91.5: a 422 invalid-model-profile-id from the manager shows its text with the sent name under the field', async () => {
  const { main } = await open({
    save: () =>
      reply(422, { key: 'invalid-model-profile-id', args: [], field: 'name' }),
  })
  const field = nameField(main)
  type(field, 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(describedText(field)).toContain(
      en('api-invalid-model-profile-id', 'Qwen3-27B_cp02'),
    ),
  )
  expect(field.getAttribute('aria-invalid')).toBe('true')
})

test('91.6: a 401 keeps the typed name', async () => {
  const { bff, main } = await open({
    save: () => reply(401, { key: 'session-required', args: [] }),
  })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(nameField(main).value).toBe('Qwen3-27B_cp02')
})

test('91.6: a timed-out save says save-timeout and keeps the typed name', async () => {
  const { bff, main } = await open({
    save: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-timeout'))
  expect(puts(bff)).toHaveLength(1)
  expect(nameField(main).value).toBe('Qwen3-27B_cp02')
})

test('91.7: while the save runs the name input is read only and aria-disabled, never disabled', async () => {
  const pending = deferred()
  const { main } = await open({ save: () => pending.promise })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByRole('button', { name: en('save-saving') })
  const field = nameField(main)
  expect(field.readOnly, 'read only').toBe(true)
  expect(field.disabled, 'not disabled, so it keeps its Tab place').toBe(false)
  expect(field.getAttribute('aria-disabled')).toBe('true')
  pending.resolve(
    reply(200, { revision: 'r-2', running: [], notConverged: [] }),
  )
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
})

// ── 91.6: after a 2xx ───────────────────────────────────────────────────

test('91.6: after a save the h1 and the title show the saved name, the field holds it clean, and the warning goes', async () => {
  const { main } = await open()
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  await waitFor(() =>
    expect(document.title).toBe(en('page-title', 'Qwen3-27B_cp02')),
  )
  expect(nameField(main).value).toBe('Qwen3-27B_cp02')
  expect(main.textContent ?? '', 'no warning left').not.toContain(
    warningHead(NAME),
  )
  expect(main.textContent ?? '', 'no unsaved mark left').not.toContain(
    en('save-unsaved'),
  )
})

test('91.6: the Summary still names the original model profile, which a rename does not change (assumed, see the report)', async () => {
  const { main } = await open()
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  expect(text(main.querySelector('#instance-profile-entry-summary'))).toBe(
    en('instance-profile-entry-summary', 'Qwen3-27B', 'Coder', 'Default'),
  )
})

test('91.6: a page opened at a hand-typed name saves to the id and moves its hash to the id, with no history entry', async () => {
  const { bff, main } = await open({
    hash: instanceProfileModelHref(PROFILE, NAME),
  })
  const historyBefore = window.history.length
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(window.location.hash).toBe(
      instanceProfileModelHref(PROFILE, SHADOW),
    ),
  )
  expect(window.history.length, 'no history entry').toBe(historyBefore)
})

test('91.6: a save of a page opened at a hand-typed name is addressed by the id, never by the name', async () => {
  const { bff, main } = await open({
    hash: instanceProfileModelHref(PROFILE, NAME),
  })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(
    bff.to('PUT', `/api/profiles/instance/${PROFILE}/models/${NAME}`),
    'no save to the name path',
  ).toHaveLength(0)
})

test('91.6: after a save the page addresses the entry by its model id, so a second save goes to the same path', async () => {
  const { bff, main } = await open()
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  type(nameField(main), 'Qwen3-27B_cp03')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(bff.to('PUT', ENTRY_PATH), 'both saves go to the id').toHaveLength(2)
})

test('91.6: after a 2xx rename no further read of the entry is sent, and a reload by the id still reads it', async () => {
  // Opened at the typed name: the save moves the address to the id, which must not re-read.
  const { bff, main } = await open({
    hash: instanceProfileModelHref(PROFILE, NAME),
  })
  const readsOf = () =>
    bff.to('GET', ENTRY_PATH).length +
    bff.to('GET', `/api/profiles/instance/${PROFILE}/models/${NAME}`).length
  await quiet(bff)
  const readsBefore = readsOf()
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  await quiet(bff)
  expect(
    readsOf(),
    'the save does not make the page read the entry again',
  ).toBe(readsBefore)
  // A reload by the id reads the saved entry, and shows its saved name.
  cleanup()
  const reloaded = await open({
    name: 'Qwen3-27B_cp02',
    hash: instanceProfileModelHref(PROFILE, SHADOW),
  })
  expect(
    reloaded.bff.to('GET', ENTRY_PATH).length,
    'the reload reads the entry by its id',
  ).toBeGreaterThan(0)
  await within(reloaded.main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
})

test('91.6: after a rename in one instance profile, a route change to the same name in another reads that one by its name, not by the first id', async () => {
  const OTHER_PROFILE = 'office'
  const OTHER_NAME_PATH = `/api/profiles/instance/${OTHER_PROFILE}/models/${NAME}`
  const OTHER_ID_PATH = `/api/profiles/instance/${OTHER_PROFILE}/models/${SHADOW}`
  const state = { name: NAME, revision: 'r-1' }
  startAt(instanceProfileModelHref(PROFILE, NAME))
  const bff = fakeBff({
    devices: DEVICES,
    instances: INSTANCES,
    instanceProfiles: [
      ...POOL,
      { id: OTHER_PROFILE, server: 'default', models: [SOURCE], usedBy: [] },
    ],
    instanceProfile: () => reply(200, profileDoc()),
    profileNames: () => reply(200, NAMES),
    serverProfiles: SERVERS,
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    instanceProfileModelEntry: (profile: string, model: string) => {
      if (profile === PROFILE && (model === SHADOW || model === state.name))
        return reply(
          200,
          instanceProfileModelEntryDoc(
            {},
            {
              profile: PROFILE,
              server: 'default',
              model: SHADOW,
              name: state.name,
              shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
              revision: state.revision,
            },
          ),
        )
      if (profile === OTHER_PROFILE && model === NAME)
        return reply(
          200,
          instanceProfileModelEntryDoc(
            {},
            {
              profile: OTHER_PROFILE,
              server: 'default',
              model: '4a5b6c7d',
              name: NAME,
              shadowOf: { id: SOURCE, name: 'Qwen3-27B' },
              revision: 'r-other',
            },
          ),
        )
      return reply(404, { key: 'no-instance-profile-model', args: [] })
    },
    instanceProfileModelSave: (body: unknown) => {
      const sent = (body as { values?: Record<string, string> }).values ?? {}
      if (sent['display-name'] !== undefined) state.name = sent['display-name']
      return reply(200, { revision: 'r-2', running: [], notConverged: [] })
    },
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: NAME })
  await quiet(bff)
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  await quiet(bff)
  // The same mounted app: the route moves to the other profile's entry of NAME.
  navigate(instanceProfileModelHref(OTHER_PROFILE, NAME))
  await waitFor(() =>
    expect(
      bff.to('GET', OTHER_NAME_PATH).length +
        bff.to('GET', OTHER_ID_PATH).length,
    ).toBeGreaterThan(0),
  )
  expect(
    bff.to('GET', OTHER_ID_PATH),
    'the other profile is not read by the first id',
  ).toHaveLength(0)
  await within(main).findByRole('heading', { level: 1, name: NAME })
})

test('91.6: a save answering a running instance says save-saved-restart-ids with its name and offers its restart', async () => {
  const { main } = await open({ running: [INSTANCES[0]!.id] })
  type(nameField(main), 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('save-saved-restart-ids', instanceName(INSTANCES[0]!)),
  )
  await within(main).findByRole('button', {
    name: en('restart-offer-button', instanceName(INSTANCES[0]!)),
  })
})

test('91.6: after a save the focus stays on Save changes', async () => {
  const { main } = await open()
  type(nameField(main), 'Qwen3-27B_cp02')
  saveButton(main).focus()
  fireEvent.click(saveButton(main))
  await within(main).findByRole('heading', {
    level: 1,
    name: 'Qwen3-27B_cp02',
  })
  await waitFor(() => expect(document.activeElement).toBe(saveButton(main)))
})

// ── 91.8 to 91.10: the words, and the model profile's rename is a save ──

const WORDS: Array<[string, string]> = [
  [
    'instance-profile-entry-name-hint',
    "Clients ask for this configuration by this name. Letters, digits, '.', '-' and '_'; no other configuration of this instance profile may have the same name, whatever the letter case.",
  ],
  [
    'instance-profile-entry-name-warning',
    'Clients that ask for {0} must be changed to {1}. A running instance keeps serving {0} until it is restarted.',
  ],
  [
    'instance-profile-shadow-name-hint',
    "Clients ask for the model by this name. Letters, digits, '.', '-' and '_'. You can change it later on the configuration's page.",
  ],
  [
    'model-profile-name-edit-hint',
    "Letters, digits, '.', '-' and '_'. This names the model profile in lists and on this page. Clients select the name of a configuration, set in its instance profile.",
  ],
  [
    'model-profile-name-hint',
    "Letters, digits, '.', '-' and '_'. This names the model profile in lists. Clients select the name of a configuration of it, asked when one is added.",
  ],
]

test.each(WORDS)(
  '91.10: en_US.json holds the brief words of %s',
  (key, words) => {
    const table: Record<string, string> = strings
    expect(table[key], 'the words of the brief').toBe(words)
  },
)

// ── 91.3 and 91.5: the warning waits while the name is refused ─────────

test('91.3: while the manager refuses the name as taken, no warning is drawn or described, and it comes back for a valid new name', async () => {
  const { main } = await open({
    save: () =>
      reply(409, { key: 'profile-name-taken', args: [], field: 'name' }),
  })
  const field = nameField(main)
  type(field, 'Qwen3-27B')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('instance-profile-shadow-name-taken', 'Qwen3-27B'),
  )
  expect(
    main.textContent ?? '',
    'no warning while the refusal shows',
  ).not.toContain(warningHead(NAME))
  expect(
    describedText(field).some((t) => t.startsWith(warningHead(NAME))),
    'the field describes no warning',
  ).toBe(false)
  type(field, 'Qwen3-27B_cp03')
  await within(main).findByText(warningOf(NAME, 'Qwen3-27B_cp03'))
})

test('91.5: while the manager refuses the name as invalid, no warning is drawn or described, and it comes back for a valid new name', async () => {
  const { main } = await open({
    save: () =>
      reply(422, { key: 'invalid-model-profile-id', args: [], field: 'name' }),
  })
  const field = nameField(main)
  type(field, 'Qwen3-27B_cp02')
  fireEvent.click(saveButton(main))
  await within(main).findByText(
    en('api-invalid-model-profile-id', 'Qwen3-27B_cp02'),
  )
  expect(
    main.textContent ?? '',
    'no warning while the refusal shows',
  ).not.toContain(warningHead(NAME))
  expect(
    describedText(field).some((t) => t.startsWith(warningHead(NAME))),
    'the field describes no warning',
  ).toBe(false)
  type(field, 'Qwen3-27B_cp03')
  await within(main).findByText(warningOf(NAME, 'Qwen3-27B_cp03'))
})

// ── 91.1 (width): the name input is capped like the page's other inputs ─

test('91.1 (width): the name input carries a class of its own, and index.css caps that class at about 28rem', async () => {
  const { main } = await open()
  const field = await findNameField(main)
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const own = [...field.classList].filter((c) => c !== 'mono')
  expect(own, 'the name input carries a class of its own').not.toEqual([])
  expect(
    own.some((c) =>
      new RegExp(`\\.${c}\\s*\\{[^}]*max-width:\\s*(24|26|28|30|32)rem`).test(
        css,
      ),
    ),
    'a rule of index.css caps the class at about 28rem',
  ).toBe(true)
})

test('91.1 and 91.8 to 91.10: the retired keys leave en_US.json', () => {
  const table: Record<string, string> = strings
  const retired = [
    'instance-profile-entry-name-locked',
    'model-profile-name-warning',
    'model-profile-name-warning-empty',
    'model-profile-name-saved-restart',
    'model-profile-name-saved-unfit',
  ]
  expect(
    retired.filter((k) => k in table),
    'no retired key is left',
  ).toEqual([])
})
