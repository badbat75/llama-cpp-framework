// Brief 28, slice V2d, the rename in place on the server and instance profile
// pages (fe/briefs/28-names.md, section 3, 28 V2d.1 to V2d.6). The pencil after
// the h1 is the instance page's (17f2) pattern, extracted as NameEdit.tsx. The
// model profile page is NamesPagesV2dModel.test.tsx. Test names cite the
// criterion first, `28 V2d.n`; a criterion that runs on both pages is a loop
// over the two kinds, the kind in the title.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  deferred,
  fakeBff,
  reply,
  serverProfileDoc,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { instanceProfileHref, serverProfileHref } from './route.ts'

const SERVER_ID = 'a1b2c3d4'
const PROFILE_ID = '9a8b7c6d'
const SERVER_NAME = 'Edge rig'
const SERVER_NEW = 'Garage box'
const PROFILE_NAME = 'Night profile'
const PROFILE_NEW = 'Day profile'

type Kind = 'server' | 'instance'
type Names = {
  server: Record<string, string | null>
  instance: Record<string, string | null>
  model: Record<string, string | null>
}

const KINDS: Kind[] = ['server', 'instance']
const ID: Record<Kind, string> = { server: SERVER_ID, instance: PROFILE_ID }
const HASH: Record<Kind, string> = {
  server: serverProfileHref(SERVER_ID),
  instance: instanceProfileHref(PROFILE_ID),
}
const PUT: Record<Kind, string> = {
  server: `/api/profiles/server/${SERVER_ID}/name`,
  instance: `/api/profiles/instance/${PROFILE_ID}/name`,
}
const NOT_FOUND: Record<Kind, string> = {
  server: 'no-server-profile-named',
  instance: 'no-instance-profile-named',
}

/** The production text of `key` in the strings file, `{N}` filled by position.
 *  A key the file lacks throws, so the red names it. */
function s(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key]
  if (text === undefined) throw new Error(`no string ${key} in en_US.json`)
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

function newNames(): Names {
  return {
    server: { [SERVER_ID]: SERVER_NAME },
    instance: { [PROFILE_ID]: PROFILE_NAME },
    model: {},
  }
}

/** The page's own read of its profile, named as `names` holds it (28 V2b.1). */
function doc(kind: Kind, names: Names, revision = 'r1', values = {}) {
  if (kind === 'server')
    return reply(
      200,
      serverProfileDoc(values, {
        name: names.server[SERVER_ID],
        instance: null,
        usedBy: [],
        revision,
      }),
    )
  return reply(200, {
    id: PROFILE_ID,
    name: names.instance[PROFILE_ID],
    server: SERVER_ID,
    models: [],
    usedBy: [],
    revision,
  })
}

/** The app at the page of `kind`. The names store and the page's read follow
 *  `names`, and a rename writes it, as the manager does. */
function ops(kind: Kind, names = newNames(), options: BffOptions = {}) {
  startAt(HASH[kind])
  const bff = fakeBff({
    profileNames: () => reply(200, structuredClone(names)),
    serverProfile: () => doc('server', names),
    instanceProfile: () => doc('instance', names),
    profileRename: (k, body, id) => {
      names[k][id] = (body as { name: string }).name
      return reply(204)
    },
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main'), names }
}

/** Waits for the h1 to show the name `kind` has in `names`. */
async function ready(main: HTMLElement, kind: Kind, names: Names) {
  return within(main).findByRole('heading', {
    level: 1,
    name: names[kind][ID[kind]]!,
  })
}

/** The pencil, by its accessible name (28 V2d.1). */
function pencil(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: s('profile-name-edit') })
}

/** Opens the form by pressing the pencil and returns its box. */
async function openForm(main: HTMLElement): Promise<HTMLInputElement> {
  fireEvent.click(pencil(main))
  return within(main).findByRole('textbox', {
    name: s('profile-name-label'),
  })
}

/** Types `text` in the box. */
function typeIn(box: HTMLElement, text: string): void {
  fireEvent.change(box, { target: { value: text } })
}

/** The renames the bff saw. */
const renames = (bff: ReturnType<typeof fakeBff>, kind: Kind) =>
  bff.to('PUT', PUT[kind])

/** A keyed refusal of `status`, with the reply's `field` when it names one. */
function refused(
  status: number,
  key: string,
  args: string[] = [],
  field?: string,
) {
  return () => reply(status, { key, args, ...(field ? { field } : {}) })
}

// ── 28 V2d.1: the pencil ────────────────────────────────────────────────

for (const kind of KINDS) {
  test(`28 V2d.1: ${kind} profile: the pencil is a button named Edit name, after the h1, collapsed`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    const h1 = await ready(main, kind, names)
    const edit = pencil(main)
    expect(
      h1.compareDocumentPosition(edit) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
    expect(edit.getAttribute('aria-expanded')).toBe('false')
  })

  test(`28 V2d.1: ${kind} profile: the pencil's aria-controls names the form it opens`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    const controls = pencil(main).getAttribute('aria-controls')
    expect(controls, 'aria-controls is set').toBeTruthy()
    expect(box.closest('form')?.id, 'it names the open form').toBe(controls)
    expect(pencil(main).getAttribute('aria-expanded')).toBe('true')
  })

  test(`28 V2d.1: ${kind} profile: no pencil while the name is null`, async () => {
    const names = newNames()
    names[kind][ID[kind]] = null
    const { main } = ops(kind, names)
    await within(main).findByRole('heading', {
      level: 1,
      name: s(`${kind}-profile-heading`),
    })
    await within(main).findByText(s('names-failed'))
    expect(
      within(main).queryByRole('button', { name: s('profile-name-edit') }),
    ).toBeNull()
  })

  test(`28 V2d.1: ${kind} profile: no pencil when the page is not found`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, {
      serverProfile: () => reply(404, { key: NOT_FOUND.server, args: [] }),
      instanceProfile: () => reply(404, { key: NOT_FOUND.instance, args: [] }),
    })
    await within(main).findByText(s(`${kind}-profile-gone`))
    expect(
      within(main).queryByRole('button', { name: s('profile-name-edit') }),
    ).toBeNull()
  })
}

// ── 28 V2d.2: the form ──────────────────────────────────────────────────

for (const kind of KINDS) {
  test(`28 V2d.2: ${kind} profile: opening the form selects the name and focuses its box`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    expect(box.value).toBe(names[kind][ID[kind]])
    expect(document.activeElement).toBe(box)
    expect(box.selectionStart).toBe(0)
    expect(box.selectionEnd).toBe(box.value.length)
  })

  test(`28 V2d.2: ${kind} profile: Enter sends the typed name`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(renames(bff, kind)).toHaveLength(1))
    expect(renames(bff, kind)[0]!.body).toEqual({ name: SERVER_NEW })
  })

  test(`28 V2d.2: ${kind} profile: Save sends the typed name`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.click(
      within(main).getByRole('button', { name: s('profile-name-save') }),
    )
    await waitFor(() => expect(renames(bff, kind)).toHaveLength(1))
    expect(renames(bff, kind)[0]!.body).toEqual({ name: SERVER_NEW })
  })

  test(`28 V2d.2: ${kind} profile: Escape closes the form, sends nothing and returns the focus to the pencil`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Escape' })
    await waitFor(() =>
      expect(
        within(main).queryByRole('textbox', { name: s('profile-name-label') }),
      ).toBeNull(),
    )
    expect(document.activeElement).toBe(pencil(main))
    expect(renames(bff, kind)).toHaveLength(0)
  })

  test(`28 V2d.2: ${kind} profile: Cancel closes the form, sends nothing and returns the focus to the pencil`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.click(
      within(main).getByRole('button', { name: s('profile-name-cancel') }),
    )
    await waitFor(() =>
      expect(
        within(main).queryByRole('textbox', { name: s('profile-name-label') }),
      ).toBeNull(),
    )
    expect(document.activeElement).toBe(pencil(main))
    expect(renames(bff, kind)).toHaveLength(0)
  })

  test(`28 V2d.2: ${kind} profile: while a rename is sent, Save and Cancel are aria-disabled and Escape, Cancel and the pencil do nothing`, async () => {
    const names = newNames()
    const pending = deferred()
    const { bff, main } = ops(kind, names, {
      profileRename: () => pending.promise,
    })
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(renames(bff, kind)).toHaveLength(1))
    const save = within(main).getByRole('button', {
      name: s('profile-name-save'),
    })
    const cancel = within(main).getByRole('button', {
      name: s('profile-name-cancel'),
    })
    expect(save.getAttribute('aria-disabled')).toBe('true')
    expect(cancel.getAttribute('aria-disabled')).toBe('true')
    fireEvent.keyDown(box, { key: 'Escape' })
    fireEvent.click(cancel)
    fireEvent.click(pencil(main))
    expect(
      within(main).getByRole('textbox', { name: s('profile-name-label') }),
    ).toBe(box)
    expect(renames(bff, kind), 'nothing else is sent').toHaveLength(1)
    pending.resolve(reply(204))
  })
}

// ── 28 V2d.3: the text ──────────────────────────────────────────────────

for (const kind of KINDS) {
  test(`28 V2d.3: ${kind} profile: spaces and tabs at the ends are trimmed before the name is sent`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, ` \t${SERVER_NEW}\t `)
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() => expect(renames(bff, kind)).toHaveLength(1))
    expect(renames(bff, kind)[0]!.body).toEqual({ name: SERVER_NEW })
  })

  test(`28 V2d.3: ${kind} profile: an empty name shows field-error-required under the box and sends nothing`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, ' \t ')
    fireEvent.keyDown(box, { key: 'Enter' })
    const error = await within(main).findByText(s('field-error-required'))
    const described = (box.getAttribute('aria-describedby') ?? '').split(' ')
    expect(
      described.some((id) => document.getElementById(id) === error),
      'the error describes the box',
    ).toBe(true)
    expect(renames(bff, kind)).toHaveLength(0)
  })

  test(`28 V2d.3: ${kind} profile: an unchanged name closes the form and sends nothing`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, `  ${names[kind][ID[kind]]}  `)
    fireEvent.keyDown(box, { key: 'Enter' })
    await waitFor(() =>
      expect(
        within(main).queryByRole('textbox', { name: s('profile-name-label') }),
      ).toBeNull(),
    )
    expect(renames(bff, kind)).toHaveLength(0)
  })
}

// ── 28 V2d.4: a saved name ──────────────────────────────────────────────

for (const kind of KINDS) {
  test(`28 V2d.4: ${kind} profile: a 204 moves the h1 and the page title to the new name`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, PROFILE_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByRole('heading', { level: 1, name: PROFILE_NEW })
    await waitFor(() =>
      expect(document.title).toBe(s('page-title', PROFILE_NEW)),
    )
  })

  test(`28 V2d.4: ${kind} profile: a 200 moves the h1 to the new name the same way`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, {
      profileRename: (k, body, id) => {
        names[k][id] = (body as { name: string }).name
        return reply(200, {})
      },
    })
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, PROFILE_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByRole('heading', { level: 1, name: PROFILE_NEW })
  })

  test(`28 V2d.4: ${kind} profile: the line after the title row says the name is saved, in a status`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, PROFILE_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    const line = await within(main).findByText(
      s('profile-name-saved', PROFILE_NEW),
    )
    expect(line.closest('[role="status"]'), 'a status region').not.toBeNull()
  })

  test(`28 V2d.4: ${kind} profile: after the save the focus is on the pencil`, async () => {
    const names = newNames()
    const { main } = ops(kind, names)
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, PROFILE_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByText(s('profile-name-saved', PROFILE_NEW))
    await waitFor(() => expect(document.activeElement).toBe(pencil(main)))
  })

  test(`28 V2d.4: ${kind} profile: the names are read again after the save, so the store follows`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names)
    await ready(main, kind, names)
    const reads = bff.to('GET', '/api/profiles/names').length
    const box = await openForm(main)
    typeIn(box, PROFILE_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByRole('heading', { level: 1, name: PROFILE_NEW })
    expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(reads)
  })
}

// ── 28 V2d.5: the refusals ──────────────────────────────────────────────

for (const kind of KINDS) {
  for (const [what, answer, text] of [
    [
      '422 profile-bad-name',
      refused(422, 'profile-bad-name', [], 'name'),
      () => s('api-profile-bad-name'),
    ],
    [
      '422 comment-markers',
      refused(422, 'comment-markers', ['a;b'], 'name'),
      () => s('api-comment-markers', 'a;b'),
    ],
    [
      '409 profile-name-taken',
      refused(409, 'profile-name-taken', [SERVER_NEW], 'name'),
      () => s('api-profile-name-taken', SERVER_NEW),
    ],
  ] as const) {
    test(`28 V2d.5: ${kind} profile: a ${what} shows its text under the box, marks it aria-invalid, and keeps the form open with the focus in it`, async () => {
      const names = newNames()
      const { main } = ops(kind, names, { profileRename: answer })
      await ready(main, kind, names)
      const box = await openForm(main)
      typeIn(box, SERVER_NEW)
      fireEvent.keyDown(box, { key: 'Enter' })
      const shown = await within(main).findByText(text())
      const described = (box.getAttribute('aria-describedby') ?? '').split(' ')
      expect(
        described.some((id) => document.getElementById(id) === shown),
      ).toBe(true)
      expect(box.getAttribute('aria-invalid')).toBe('true')
      await waitFor(() => expect(document.activeElement).toBe(box))
      expect(box.value).toBe(SERVER_NEW)
    })
  }

  test(`28 V2d.5: ${kind} profile: a 503 client-unavailable goes to the alert, not under the box`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, {
      profileRename: refused(503, 'client-unavailable'),
    })
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    const alert = await within(main).findByRole('alert')
    expect(alert.textContent).toContain(s('api-client-unavailable'))
    expect(box.getAttribute('aria-invalid')).toBeNull()
  })

  test(`28 V2d.5: ${kind} profile: a 401 goes to the alert with session-ended-retry and a Sign in after it`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, {
      profileRename: refused(401, 'session-required'),
    })
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    const alert = await within(main).findByText(s('session-ended-retry'))
    const signIn = within(main).getByRole('button', {
      name: s('session-sign-in'),
    })
    expect(
      alert.compareDocumentPosition(signIn) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
  })

  test(`28 V2d.5: ${kind} profile: a 504 client-timeout goes to the alert with write-timeout and reads the names again`, async () => {
    const names = newNames()
    const { bff, main } = ops(kind, names, {
      profileRename: refused(504, 'client-timeout'),
    })
    await ready(main, kind, names)
    const reads = bff.to('GET', '/api/profiles/names').length
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByText(s('write-timeout'))
    expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(reads)
  })

  test(`28 V2d.5: ${kind} profile: a 404 on the rename shows the page's gone state`, async () => {
    const names = newNames()
    let gone = false
    const { main } = ops(kind, names, {
      profileRename: () => {
        gone = true
        return reply(404, { key: NOT_FOUND[kind], args: [] })
      },
      serverProfile: () =>
        gone
          ? reply(404, { key: NOT_FOUND.server, args: [] })
          : doc('server', names),
      instanceProfile: () =>
        gone
          ? reply(404, { key: NOT_FOUND.instance, args: [] })
          : doc('instance', names),
    })
    await ready(main, kind, names)
    const box = await openForm(main)
    typeIn(box, SERVER_NEW)
    fireEvent.keyDown(box, { key: 'Enter' })
    await within(main).findByText(s(`${kind}-profile-gone`))
  })
}

// ── 28 V2d.6: what a rename leaves alone (the server page holds a revision) ─

test('28 V2d.6: server profile: a rename keeps the unsaved edit and its dirty mark, and asks nothing to leave', async () => {
  const names = newNames()
  const { main } = ops('server', names)
  await ready(main, 'server', names)
  const threads = within(main).getByRole('textbox', {
    name: s('server-batch-threads'),
  }) as HTMLInputElement
  fireEvent.change(threads, { target: { value: '17' } })
  const box = await openForm(main)
  typeIn(box, SERVER_NEW)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NEW })
  expect(threads.value, 'the edit is kept').toBe('17')
  expect(main.textContent ?? '', 'still dirty').toContain(s('save-unsaved'))
  expect(screen.queryByRole('dialog'), 'nothing asks to leave').toBeNull()
})

test('28 V2d.6: server profile: a fresh read with the same values adopts its new revision, and the next save sends it', async () => {
  const names = newNames()
  let revision = 'r1'
  const { bff, main } = ops('server', names, {
    serverProfile: () => doc('server', names, revision),
    profileRename: (k, body, id) => {
      names[k][id] = (body as { name: string }).name
      revision = 'r2'
      return reply(204)
    },
  })
  await ready(main, 'server', names)
  const box = await openForm(main)
  typeIn(box, SERVER_NEW)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NEW })
  const threads = within(main).getByRole('textbox', {
    name: s('server-batch-threads'),
  })
  fireEvent.change(threads, { target: { value: '17' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  await waitFor(() =>
    expect(bff.to('PUT', '/api/profiles/server/' + SERVER_ID)).toHaveLength(1),
  )
  expect(
    (
      bff.to('PUT', '/api/profiles/server/' + SERVER_ID)[0]!.body as {
        revision: string
      }
    ).revision,
  ).toBe('r2')
})

test('28 V2d.6: server profile: a fresh read with other values keeps the old revision, so the next save sends it and gets the 409', async () => {
  const names = newNames()
  let revision = 'r1'
  let threadsNow = 16
  const { bff, main } = ops('server', names, {
    serverProfile: () =>
      reply(
        200,
        serverProfileDoc(
          { ThreadsBatch: threadsNow },
          {
            name: names.server[SERVER_ID],
            instance: null,
            usedBy: [],
            revision,
          },
        ),
      ),
    profileRename: (k, body, id) => {
      names[k][id] = (body as { name: string }).name
      revision = 'r2'
      threadsNow = 8
      return reply(204)
    },
    serverProfileSave: (body) =>
      (body as { revision: string }).revision === 'r2'
        ? reply(200, { revision: 'r3', running: false })
        : reply(409, { key: 'stale-revision', args: [] }),
  })
  await ready(main, 'server', names)
  const box = await openForm(main)
  typeIn(box, SERVER_NEW)
  fireEvent.keyDown(box, { key: 'Enter' })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NEW })
  const threads = within(main).getByRole('textbox', {
    name: s('server-batch-threads'),
  })
  fireEvent.change(threads, { target: { value: '17' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  await waitFor(() =>
    expect(bff.to('PUT', '/api/profiles/server/' + SERVER_ID)).toHaveLength(1),
  )
  expect(
    (
      bff.to('PUT', '/api/profiles/server/' + SERVER_ID)[0]!.body as {
        revision: string
      }
    ).revision,
  ).toBe('r1')
})

// ── N1: a rename accepted, its re-read not (28 V2d) ─────────────────────

const UNREAD = (): Response =>
  reply(503, { key: 'client-unavailable', args: [] })
const MALFORMED = (): Response => reply(200, { nope: true })
const GONE = (kind: Kind): Response =>
  reply(404, { key: NOT_FOUND[kind], args: [] })

/** The page's first read answers its document, every later read (a rename's
 *  re-read) answers `after`. */
function readOnceThen(
  kind: Kind,
  names: Names,
  after: () => Response,
): BffOptions {
  let reads = 0
  const answer = (): Response => {
    reads += 1
    return reads === 1 ? doc(kind, names) : after()
  }
  return kind === 'server'
    ? { serverProfile: answer }
    : { instanceProfile: answer }
}

/** The page's reads answer its document until `state.gone`, then 404. */
function vanishing(
  kind: Kind,
  names: Names,
  state: { gone: boolean },
): BffOptions {
  return kind === 'server'
    ? {
        serverProfile: () =>
          state.gone ? GONE('server') : doc('server', names),
      }
    : {
        instanceProfile: () =>
          state.gone ? GONE('instance') : doc('instance', names),
      }
}

/** Opens the form, types `text` and presses Enter (28 V2d.2). */
async function renameTo(main: HTMLElement, text: string): Promise<void> {
  const box = await openForm(main)
  typeIn(box, text)
  fireEvent.keyDown(box, { key: 'Enter' })
}

for (const kind of KINDS) {
  for (const [what, after] of [
    ['503', UNREAD],
    ['a malformed body', MALFORMED],
  ] as const) {
    test(`N1 28 V2d: ${kind} profile: a rename accepted whose re-read answers ${what} keeps the h1 and the title on the sent name`, async () => {
      const names = newNames()
      const { main } = ops(kind, names, readOnceThen(kind, names, after))
      await ready(main, kind, names)
      await renameTo(main, SERVER_NEW)
      await within(main).findByRole('heading', {
        level: 1,
        name: SERVER_NEW,
      })
      await waitFor(() =>
        expect(document.title).toBe(s('page-title', SERVER_NEW)),
      )
    })
  }

  test(`N1 28 V2d: ${kind} profile: a rename accepted whose re-read answers 503 says Name saved`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, readOnceThen(kind, names, UNREAD))
    await ready(main, kind, names)
    await renameTo(main, SERVER_NEW)
    await within(main).findByText(s('profile-name-saved', SERVER_NEW))
  })

  test(`N1 28 V2d: ${kind} profile: a rename accepted whose re-read answers 503 leaves the focus on the pencil`, async () => {
    const names = newNames()
    const { main } = ops(kind, names, readOnceThen(kind, names, UNREAD))
    await ready(main, kind, names)
    await renameTo(main, SERVER_NEW)
    await within(main).findByText(s('profile-name-saved', SERVER_NEW))
    await waitFor(() => expect(document.activeElement).toBe(pencil(main)))
  })
}

test('N1 28 V2d: server profile: a rename accepted whose re-read answers 503 keeps the unsaved edit and its dirty mark', async () => {
  const names = newNames()
  const { main } = ops('server', names, readOnceThen('server', names, UNREAD))
  await ready(main, 'server', names)
  const threads = within(main).getByRole('textbox', {
    name: s('server-batch-threads'),
  }) as HTMLInputElement
  fireEvent.change(threads, { target: { value: '17' } })
  await renameTo(main, SERVER_NEW)
  await within(main).findByText(s('profile-name-saved', SERVER_NEW))
  expect(threads.isConnected, 'the page keeps its form').toBe(true)
  expect(threads.value, 'the edit is kept').toBe('17')
  expect(main.textContent ?? '', 'still dirty').toContain(s('save-unsaved'))
})

// ── N2: a fresh read adopts its revision (28 V2d.6, key order) ──────────

/** The document with its values in the reverse key order: the same values. */
function reversedValues<T extends { values: Record<string, unknown> }>(
  body: T,
): T {
  return {
    ...body,
    values: Object.fromEntries(Object.entries(body.values).reverse()),
  }
}

test('N2 28 V2d: server profile: a fresh read whose values are in another key order counts as equal, so its revision is adopted and the next save sends it', async () => {
  const names = newNames()
  let revision = 'r1'
  let moved = false
  const { bff, main } = ops('server', names, {
    serverProfile: () => {
      const body = serverProfileDoc(
        {},
        {
          name: names.server[SERVER_ID],
          instance: null,
          usedBy: [],
          revision,
        },
      )
      return reply(200, moved ? reversedValues(body) : body)
    },
    profileRename: (k, body, id) => {
      names[k][id] = (body as { name: string }).name
      moved = true
      revision = 'r2'
      return reply(204)
    },
  })
  await ready(main, 'server', names)
  await renameTo(main, SERVER_NEW)
  await within(main).findByRole('heading', { level: 1, name: SERVER_NEW })
  const threads = within(main).getByRole('textbox', {
    name: s('server-batch-threads'),
  })
  fireEvent.change(threads, { target: { value: '17' } })
  fireEvent.click(within(main).getByRole('button', { name: s('save-button') }))
  const saves = '/api/profiles/server/' + SERVER_ID
  await waitFor(() => expect(bff.to('PUT', saves)).toHaveLength(1))
  expect((bff.to('PUT', saves)[0]!.body as { revision: string }).revision).toBe(
    'r2',
  )
})

// ── N3: a 404 is the gone state, with the focus on the h1 (28 V2d) ─────

for (const kind of KINDS) {
  test(`N3 28 V2d: ${kind} profile: a 404 on the rename shows the gone state, with the focus on the h1`, async () => {
    const names = newNames()
    const state = { gone: false }
    const { main } = ops(kind, names, {
      ...vanishing(kind, names, state),
      profileRename: () => {
        state.gone = true
        return GONE(kind)
      },
    })
    await ready(main, kind, names)
    await renameTo(main, SERVER_NEW)
    await within(main).findByText(s(`${kind}-profile-gone`))
    const h1 = within(main).getByRole('heading', { level: 1 })
    await waitFor(() => expect(document.activeElement).toBe(h1))
  })

  test(`N3 28 V2d: ${kind} profile: a 404 on the re-read after a rename shows the gone state, with the focus on the h1`, async () => {
    const names = newNames()
    const state = { gone: false }
    const { main } = ops(kind, names, {
      ...vanishing(kind, names, state),
      profileRename: (k, body, id) => {
        names[k][id] = (body as { name: string }).name
        state.gone = true
        return reply(204)
      },
    })
    await ready(main, kind, names)
    await renameTo(main, SERVER_NEW)
    await within(main).findByText(s(`${kind}-profile-gone`))
    const h1 = within(main).getByRole('heading', { level: 1 })
    await waitFor(() => expect(document.activeElement).toBe(h1))
  })
}

// ── P3: a page answer that is no document closes the open form ─────────

for (const kind of KINDS) {
  test(`P3 28 V2d: ${kind} profile: a re-read that answers no document closes the open form`, async () => {
    const names = newNames()
    const state = { gone: false }
    const { main } = ops(kind, names, {
      ...vanishing(kind, names, state),
      profileRename: () => {
        state.gone = true
        return reply(504, { key: 'client-timeout', args: [] })
      },
    })
    await ready(main, kind, names)
    await renameTo(main, SERVER_NEW)
    await within(main).findByText(s(`${kind}-profile-gone`))
    expect(
      within(main).queryByRole('textbox', { name: s('profile-name-label') }),
      'the form is closed',
    ).toBeNull()
  })
}
