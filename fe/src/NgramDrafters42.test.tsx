// Brief 42 (fe/briefs/42-draft-rows-and-ngram-drafters.md), section B: the
// N-gram drafters editable on the web. "42 NG.n" is the brief's criterion n.
// NG.10 is pai-bff's (a Rust test, not here). NG.12 is the UX check's (the
// layout, the 320 px reflow, axe): jsdom draws no boxes, so it is not pinned.
//
// The texts of the keys the brief adds are read from strings/en_US.json itself,
// so a missing key fails by name (the red of those criteria). Existing keys
// are read from the EN mirror of test/bff.ts through en(). The English of the
// two lines the brief words without a key is a literal, marked where used.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  HF_FILES,
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  MODEL_PROFILE_ID,
  type BffOptions,
  type HfDrafterRow,
  en,
  fakeBff,
  hfFilesBody,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const HF_VALUE = `${HF_REPO}:Q4_K_M`
const DRAFTER = 'gemma-3-1b-it-mtp-draft.gguf'
const DFLASH: HfDrafterRow = {
  file: 'gemma-3-1b-it-dflash-draft.gguf',
  kind: 'dflash',
  specType: 'draft-dflash',
  shards: 1,
  size: 250_000_000,
  sha256: 'a'.repeat(40),
}
const ALLOWED = 'draft-mtp, draft-dflash, draft-simple, ngram-mod, ngram-simple'
const PROFILE = 'office'
const SERVER = 'office-server'
const CARD = en('model-profile-speculative-decoding')
/** The n-gram groups, in the card's order (42 NG.1). */
const NG_TYPES = [
  'ngram-mod',
  'ngram-simple',
  'ngram-map-k',
  'ngram-map-k4v',
  'ngram-cache',
]

/** The text of a en_US.json key, its `{n}` filled. A missing key fails by name. */
function S(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key]
  if (text === undefined) throw new Error(`no en_US.json key ${key} (brief 42)`)
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

type Bff = ReturnType<typeof fakeBff>

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** Opens the Speculative decoding card (a visitor's click on its heading). */
async function openCard(main: HTMLElement) {
  const heading = await within(main).findByRole('heading', {
    level: 3,
    name: CARD,
  })
  const toggle = heading.querySelector('button')!
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
  await within(main).findByRole('group', { name: 'ngram-mod' })
}

/** The page of a file main model with the `values` read (`revision` r1). */
async function form(
  values: Record<string, string>,
  options: BffOptions = {},
): Promise<{ bff: Bff; main: HTMLElement }> {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({ model: LISTED, ...values }, { revision: 'r1' }),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await openCard(main)
  return { bff, main }
}

/** The page of a repo main model, with the listing that holds DFLASH as a drafter. */
async function repoForm(
  values: Record<string, string>,
): Promise<{ bff: Bff; main: HTMLElement }> {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { model: '', 'hf-repo': HF_VALUE, ...values },
          { revision: 'r1' },
        ),
      ),
    hfFiles: () => reply(200, hfFilesBody(HF_FILES, { drafters: [DFLASH] })),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  await flush()
  return { bff, main }
}

const groupOf = (main: HTMLElement, name: string) =>
  within(main).getByRole('group', { name })
/** The In use box of an n-gram group: the checkbox `draft with <type>`. */
const boxOf = (main: HTMLElement, type: string) =>
  within(
    within(groupOf(main, type)).getByRole('group', {
      name: S('model-profile-ngram-in-use'),
    }),
  ).getByRole('checkbox', {
    name: S('model-profile-ngram-use-toggle', type),
  }) as HTMLInputElement
/** A field's control, by the id of its row. */
function control(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}
/** The text of the lines the element's aria-describedby names, joined. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' | ')
const marked = (el: Element) => described(el).includes(S('field-changed'))
const body = () => document.getElementById('model-profile-assets-body')!
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
/** The values the n-th PUT sent (from 1). */
function sentN(bff: Bff, n: number): Record<string, unknown> {
  expect(puts(bff).length, `save ${n} sent`).toBeGreaterThanOrEqual(n)
  return (puts(bff)[n - 1]!.body as { values: Record<string, unknown> }).values
}
/** Clicks Save changes and waits for the one PUT, returning its values. */
async function saveOne(main: HTMLElement, bff: Bff) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  return sentN(bff, 1)
}
const tick = (main: HTMLElement, type: string) =>
  fireEvent.click(boxOf(main, type))

// ── 42 NG.1 ─────────────────────────────────────────────────────────────────

test('42 NG.1: the card has the n-gram groups in order, each with In use and its checkbox as the first field, ngram-cache with no other field, and only the listed type checked', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const headings = within(main)
    .getAllByRole('heading', { level: 4 })
    .map((h) => h.textContent)
  const at = NG_TYPES.map((t) => headings.indexOf(t))
  expect(
    at.every((i) => i >= 0),
    'the five n-gram groups',
  ).toBe(true)
  expect(at).toEqual([...at].sort((a, b) => a - b))
  for (const type of NG_TYPES) {
    const g = groupOf(main, type)
    const box = boxOf(main, type)
    expect(
      g.querySelector('input'),
      `${type}: the box is the first field`,
    ).toBe(box)
    expect(box.checked, `${type} checked`).toBe(type === 'ngram-mod')
  }
  const cache = groupOf(main, 'ngram-cache')
  expect(
    cache.querySelectorAll('input, select, textarea'),
    'ngram-cache: the box alone',
  ).toHaveLength(1)
})

// ── 42 NG.2 ─────────────────────────────────────────────────────────────────

test('42 NG.2: ticking draft with ngram-simple enables its default boxes at once with no request, each input stays disabled while its default box is ticked, the focus stays on the box, no value changes, and the off note is gone', async () => {
  const { bff, main } = await form({ 'spec-type': '' })
  const keys = ['spec-ngram-simple-size-n', 'spec-ngram-simple-size-m']
  const defaultBox = (k: string) => {
    const el = document.getElementById(
      `${fieldId(k)}-box`,
    ) as HTMLInputElement | null
    expect(el, `the default box of ${k}`).not.toBeNull()
    return el!
  }
  const values = keys.map((k) => control(k).value)
  expect(keys.map((k) => control(k).disabled)).toEqual([true, true])
  const calls = bff.calls.length
  const box = boxOf(main, 'ngram-simple')
  box.focus()
  fireEvent.click(box)
  expect(keys.map((k) => defaultBox(k).disabled)).toEqual([false, false])
  expect(keys.map((k) => control(k).disabled)).toEqual(
    keys.map((k) => defaultBox(k).checked),
  )
  expect(document.activeElement).toBe(box)
  expect(keys.map((k) => control(k).value)).toEqual(values)
  expect(bff.calls.length, 'no request').toBe(calls)
  expect(document.body.textContent).not.toContain(
    'Used only when N-gram drafters (Assets) includes',
  )
  fireEvent.click(box)
  expect(keys.map((k) => control(k).disabled)).toEqual([true, true])
  expect(
    document.body.textContent,
    'the Draft model group note stays',
  ).toContain(en('model-profile-draft-group-off'))
})

// ── 42 NG.3 ─────────────────────────────────────────────────────────────────

test('42 NG.3: a box that differs from the read is marked Changed, not saved, and the card toggle counts it when closed; ticking it back clears both', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-simple')
  fireEvent.click(box)
  expect(marked(box), 'the box is marked').toBe(true)
  const toggle = () =>
    [...main.querySelectorAll('h3')]
      .find((h) => h.textContent?.startsWith(CARD))!
      .querySelector('button')!
  within(main)
    .getByRole('heading', { level: 3, name: CARD, hidden: true })
    .querySelector('button')!
  fireEvent.click(toggle())
  expect(toggle().getAttribute('aria-expanded')).toBe('false')
  expect(
    within(main).getByRole('button', {
      name: `${CARD} ${en('card-changed', '1')}`,
    }),
  ).toBeTruthy()
  fireEvent.click(toggle())
  fireEvent.click(boxOf(main, 'ngram-simple'))
  expect(marked(boxOf(main, 'ngram-simple')), 'the mark is gone').toBe(false)
  expect(toggle().textContent).toBe(CARD)
})

// ── 42 NG.4 ─────────────────────────────────────────────────────────────────

const SAVES: Array<{
  read: string
  ticks: Array<[string, boolean]>
  sent: string | null
}> = [
  {
    read: 'draft-mtp',
    ticks: [['ngram-mod', true]],
    sent: 'draft-mtp,ngram-mod',
  },
  {
    read: 'ngram-mod,draft-mtp',
    ticks: [['ngram-mod', false]],
    sent: 'draft-mtp',
  },
  { read: 'ngram-mod', ticks: [['ngram-mod', false]], sent: null },
  {
    read: '',
    ticks: [
      ['ngram-cache', true],
      ['ngram-simple', true],
    ],
    sent: 'ngram-simple,ngram-cache',
  },
  {
    read: 'ngram-map-k,ngram-mod',
    ticks: [['ngram-simple', true]],
    sent: 'ngram-map-k,ngram-mod,ngram-simple',
  },
  { read: 'none', ticks: [['ngram-mod', true]], sent: 'ngram-mod' },
]

for (const c of SAVES) {
  test(`42 NG.4: spec-type "${c.read}" with ${c.ticks.map(([t, on]) => `${on ? 'tick' : 'untick'} ${t}`).join(', ')} saves ${c.sent ?? 'null'}`, async () => {
    const { bff, main } = await form({ 'spec-type': c.read })
    for (const [type, on] of c.ticks) {
      expect(boxOf(main, type).checked).toBe(!on)
      tick(main, type)
    }
    const values = await saveOne(main, bff)
    if (c.sent === null)
      expect(values, 'spec-type').toHaveProperty('spec-type', null)
    else expect(values['spec-type']).toBe(c.sent)
  })
}

test('42 NG.4: a tick then an untick sends no spec-type (an edited field of the group goes, so the save goes)', async () => {
  const { bff, main } = await form({
    'spec-type': '',
    'spec-ngram-mod-n-match': '24',
  })
  tick(main, 'ngram-mod')
  fireEvent.change(control('spec-ngram-mod-n-match'), {
    target: { value: '12' },
  })
  tick(main, 'ngram-mod')
  const values = await saveOne(main, bff)
  expect(values).not.toHaveProperty('spec-type')
  expect(String(values['spec-ngram-mod-n-match'])).toBe('12')
})

// ── 42 NG.5 ─────────────────────────────────────────────────────────────────

test('42 NG.5: a DFlash drafter picked from the repo with ngram-simple ticked saves one spec-type: the draft first, then the n-gram entries held and ticked', async () => {
  const { bff, main } = await repoForm({ 'spec-type': 'draft-mtp,ngram-mod' })
  // Brief 43 1.2: the card's Draft model group shares this name; its radios
  // are the Assets picker's, so the query is scoped to the Assets body.
  fireEvent.click(
    within(
      within(body()).getByRole('group', { name: 'Draft model' }),
    ).getByRole('radio', { name: "From the model's repo" }),
  )
  const row = await waitFor(() => {
    const el = within(
      within(document.body).getByRole('group', {
        name: 'Draft model Repo file',
      }),
    )
      .getAllByRole('radio')
      .find((r) =>
        ((r as HTMLInputElement).labels?.[0]?.textContent ?? '').includes(
          DFLASH.file,
        ),
      )
    expect(el, 'the DFlash row').toBeDefined()
    return el as HTMLInputElement
  })
  fireEvent.click(row)
  tick(main, 'ngram-simple')
  const values = await saveOne(main, bff)
  expect(values['spec-type']).toBe('draft-dflash,ngram-mod,ngram-simple')
})

test('42 NG.5: the draft moved to None and ngram-mod unticked, one save sends spec-type null', async () => {
  const { bff, main } = await repoForm({
    'hf-repo-draft': HF_REPO,
    'model-draft': DRAFTER,
    'spec-type': 'draft-mtp,ngram-mod',
  })
  // Brief 43 1.2: the Assets picker's radios, not the card's Draft model group.
  fireEvent.click(
    within(
      within(body()).getByRole('group', { name: 'Draft model' }),
    ).getByRole('radio', { name: 'None' }),
  )
  tick(main, 'ngram-mod')
  const values = await saveOne(main, bff)
  expect(values).toHaveProperty('spec-type', null)
})

// ── 42 NG.6 ─────────────────────────────────────────────────────────────────

test('42 NG.6: unticking ngram-mod after editing its Match length sends the edited value and the new spec-type', async () => {
  const { bff, main } = await form({
    'spec-type': 'ngram-mod',
    'spec-ngram-mod-n-match': '24',
  })
  fireEvent.change(control('spec-ngram-mod-n-match'), {
    target: { value: '12' },
  })
  tick(main, 'ngram-mod')
  const values = await saveOne(main, bff)
  expect(String(values['spec-ngram-mod-n-match'])).toBe('12')
  expect(values).toHaveProperty('spec-type', null)
})

test('42 NG.6: a check failure on a field of an unticked group focuses draft with ngram-mod and sends nothing', async () => {
  const { bff, main } = await form({
    'spec-type': 'ngram-mod',
    'spec-ngram-mod-n-min': '2',
  })
  fireEvent.change(control('spec-ngram-mod-n-min'), {
    target: { value: '2000' },
  })
  tick(main, 'ngram-mod')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(document.activeElement).toBe(boxOf(main, 'ngram-mod')),
  )
  expect(puts(bff)).toHaveLength(0)
})

// ── 42 NG.7 ─────────────────────────────────────────────────────────────────

test('42 NG.7: the Assets N-gram drafters row follows the edited boxes, (none) when none is left, and the intro reads the new text', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const assets = () => document.getElementById('model-profile-assets-body')!
  expect(document.body.textContent).toContain(
    S('model-profile-assets-read-only'),
  )
  tick(main, 'ngram-simple')
  expect(assets().textContent).toContain('ngram-mod, ngram-simple')
  tick(main, 'ngram-simple')
  tick(main, 'ngram-mod')
  expect(assets().textContent).toContain(en('model-profile-value-none'))
})

// ── 42 NG.8 ─────────────────────────────────────────────────────────────────

test('42 NG.8: an unknown n-gram entry gets its own group after ngram-cache, its box checked, and unticking it then saving drops it', async () => {
  const { bff, main } = await form({ 'spec-type': 'ngram-mod,ngram-foo' })
  const headings = within(main)
    .getAllByRole('heading', { level: 4 })
    .map((h) => h.textContent)
  expect(headings.indexOf('ngram-foo')).toBeGreaterThan(
    headings.indexOf('ngram-cache'),
  )
  const box = boxOf(main, 'ngram-foo')
  expect(box.checked).toBe(true)
  expect(described(box)).toContain(S('model-profile-ngram-unknown-hint'))
  tick(main, 'ngram-foo')
  const values = await saveOne(main, bff)
  expect(values['spec-type']).toBe('ngram-mod')
})

test('42 NG.8: kept ticked and refused with 422 not-one-of on spec-type, the line sits under its box, aria-invalid, focus on it, and the bar says save-refused', async () => {
  const line = S('api-not-one-of', 'spec-type', 'ngram-foo', ALLOWED)
  const { main } = await form(
    { 'spec-type': 'ngram-mod,ngram-foo' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-type', 'ngram-foo', ALLOWED],
          field: 'spec-type',
        }),
    },
  )
  const box = boxOf(main, 'ngram-foo')
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(box.getAttribute('aria-invalid')).toBe('true'))
  expect(document.activeElement).toBe(box)
  expect(within(main).getByRole('alert').textContent).toContain(
    S('save-refused', line),
  )
  expect(described(box)).toContain(line)
})

// ── 42 NG.9 ─────────────────────────────────────────────────────────────────

/**
 * A page read twice: the first read holds `base`, the one after the 409 holds
 * `fresh` (null: a section with no spec-type at all). The user edits (`edit`),
 * saves; the save answers 409; the page reads again.
 */
async function clash(
  base: Record<string, string>,
  fresh: Record<string, string> | null,
  edit: (main: HTMLElement) => void,
  repo = false,
) {
  let reads = 0
  const doc = (values: Record<string, string> | null, revision: string) => {
    const model: Record<string, string> = repo
      ? { model: '', 'hf-repo': HF_VALUE }
      : { model: LISTED }
    if (values === null) return modelProfileDoc({}, { revision, values: model })
    return modelProfileDoc({ ...model, ...values }, { revision })
  }
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () => {
      reads += 1
      return reply(200, reads === 1 ? doc(base, 'r1') : doc(fresh, 'r2'))
    },
    modelProfileSave: () =>
      reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    ...(repo
      ? {
          hfFiles: () =>
            reply(200, hfFilesBody(HF_FILES, { drafters: [DFLASH] })),
        }
      : {}),
  })
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await openCard(main)
  edit(main)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(reads).toBe(2))
  await flush()
  return { bff, main }
}

/** No clash line and no Use this value on any In use box, nor on the Draft model picker. */
function noClashOnBoxes(main: HTMLElement) {
  for (const type of NG_TYPES) {
    const g = groupOf(main, type)
    expect(
      within(g).queryAllByText(/^Changed elsewhere/),
      `${type}: no clash line`,
    ).toHaveLength(0)
    expect(
      within(g).queryAllByRole('button', { name: /^Use this value for/ }),
      `${type}: no Use this value`,
    ).toHaveLength(0)
  }
}

test('42 NG.9 (a): the user adds ngram-simple and the file holds it and ngram-map-k too: no line, the boxes follow the file, none marked', async () => {
  const { main } = await clash(
    { 'spec-type': 'ngram-mod' },
    { 'spec-type': 'ngram-mod,ngram-simple,ngram-map-k' },
    (m) => tick(m, 'ngram-simple'),
  )
  noClashOnBoxes(main)
  for (const type of ['ngram-mod', 'ngram-simple', 'ngram-map-k']) {
    expect(boxOf(main, type).checked, `${type} ticked`).toBe(true)
    expect(marked(boxOf(main, type)), `${type} unmarked`).toBe(false)
  }
})

test('42 NG.9 (b): the user unticks ngram-mod, the file has it still: no line, ngram-mod unticked and marked, ngram-map-k ticked', async () => {
  const { main } = await clash(
    { 'spec-type': 'ngram-mod' },
    { 'spec-type': 'ngram-mod,ngram-map-k' },
    (m) => tick(m, 'ngram-mod'),
  )
  noClashOnBoxes(main)
  expect(boxOf(main, 'ngram-mod').checked).toBe(false)
  expect(marked(boxOf(main, 'ngram-mod'))).toBe(true)
  expect(boxOf(main, 'ngram-map-k').checked).toBe(true)
  expect(marked(boxOf(main, 'ngram-map-k'))).toBe(false)
})

test('42 NG.9 (c): the user unticks ngram-simple, the file has no spec-type: no line, ngram-simple and ngram-mod unticked and unmarked, and a save sends no spec-type', async () => {
  const { bff, main } = await clash(
    { 'spec-type': 'ngram-mod,ngram-simple' },
    null,
    (m) => tick(m, 'ngram-simple'),
  )
  noClashOnBoxes(main)
  expect(boxOf(main, 'ngram-simple').checked).toBe(false)
  expect(marked(boxOf(main, 'ngram-simple'))).toBe(false)
  expect(boxOf(main, 'ngram-mod').checked, 'follows the file').toBe(false)
  expect(marked(boxOf(main, 'ngram-mod'))).toBe(false)
  // The edit equals the file: the form is clean, so Save is inert and sends nothing (41 F1.9).
  expect(saveButton(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(saveButton(main))
  await flush()
  expect(puts(bff)).toHaveLength(1)
})

test('42 NG.9 (d): the user picks another draft row, the file changes only the n-gram entries: no line on the Draft model picker, ngram-mod ticked', async () => {
  const { main } = await clash(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp',
    },
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp,ngram-mod',
    },
    () => {
      fireEvent.click(
        within(
          within(body()).getByRole('group', { name: 'Draft model' }),
        ).getByRole('radio', { name: "From the model's repo" }),
      )
      const rows = within(
        within(document.body).getByRole('group', {
          name: 'Draft model Repo file',
        }),
      ).getAllByRole('radio') as HTMLInputElement[]
      // AMENDED by 46.2 (19e-A): the list holds drafters only, so the Q2_K model row is gone; pick the drafter row.
      fireEvent.click(
        rows.find((r) =>
          (r.labels?.[0]?.textContent ?? '').includes(DFLASH.file),
        )!,
      )
    },
    true,
  )
  noClashOnBoxes(main)
  const picker = within(body()).getByRole('group', { name: 'Draft model' })
  expect(described(picker)).not.toMatch(/Changed elsewhere/)
  expect(boxOf(main, 'ngram-mod').checked).toBe(true)
})

/** The Speculative decoding card's toggle, found by its text (the count moves its name). */
const cardToggle = (main: HTMLElement) =>
  [...main.querySelectorAll('h3')]
    .find((h) => h.textContent?.startsWith(CARD))!
    .querySelector('button')!

test('42 NG.9 round 2 (1): the user ticks only an In use box, the file changes the draft entry: the Draft model picker shows no clash line and no Use this value, the bar does not name it, and the draft follows the file', async () => {
  const { main } = await clash(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp',
    },
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DFLASH.file,
      'spec-type': 'draft-dflash',
    },
    (m) => tick(m, 'ngram-simple'),
    true,
  )
  const picker = within(body()).getByRole('group', { name: 'Draft model' })
  expect(
    described(picker),
    'no clash line on the Draft model picker',
  ).not.toMatch(/Changed elsewhere/)
  expect(
    screen.queryAllByRole('button', { name: /^Use this value for/ }),
    'no Use this value',
  ).toHaveLength(0)
  for (const alert of within(main).queryAllByRole('alert'))
    expect(
      alert.textContent ?? '',
      'the bar names no Draft model',
    ).not.toContain(en('model-profile-draft-model'))
  const dflash = [
    ...within(
      within(body()).getByRole('group', { name: 'Draft model Repo file' }),
    ).getAllByRole('radio'),
  ].find((r) =>
    ((r as HTMLInputElement).labels?.[0]?.textContent ?? '').includes(
      DFLASH.file,
    ),
  ) as HTMLInputElement | undefined
  expect(dflash, 'the DFlash row is listed').toBeDefined()
  expect(dflash!.checked, 'the draft follows the fresh file').toBe(true)
  expect(boxOf(main, 'ngram-simple').checked, 'the user tick stays').toBe(true)
})

test('42 NG.9 round 2 (2): with the Speculative decoding card closed, a 422 on spec-type opens the card, shows the line under its box and focuses the box', async () => {
  const line = S('api-not-one-of', 'spec-type', 'ngram-foo', ALLOWED)
  const { bff, main } = await form(
    { 'spec-type': 'ngram-mod,ngram-foo' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-type', 'ngram-foo', ALLOWED],
          field: 'spec-type',
        }),
    },
  )
  // Dirty the page with the card open, then close it before the save.
  tick(main, 'ngram-simple')
  fireEvent.click(cardToggle(main))
  expect(
    cardToggle(main).getAttribute('aria-expanded'),
    'closed before the save',
  ).toBe('false')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(
      cardToggle(main).getAttribute('aria-expanded'),
      'opened by the 422',
    ).toBe('true'),
  )
  const box = boxOf(main, 'ngram-foo')
  await waitFor(() => expect(document.activeElement).toBe(box))
  expect(box.getAttribute('aria-invalid')).toBe('true')
  expect(described(box)).toContain(line)
  expect(within(main).getByRole('alert').textContent).toContain(
    S('save-refused', line),
  )
})

// ── 42 NG.11 ────────────────────────────────────────────────────────────────

test('42 NG.11: the six new or changed texts are in en_US.json word for word', () => {
  const raw = (key: string) => (strings as Record<string, string>)[key]
  expect(raw('model-profile-ngram-in-use')).toBe('In use')
  expect(raw('model-profile-ngram-use-toggle')).toBe('draft with {0}')
  // Brief 43 1.1: the About of each known In use box is retired with its key.
  expect(
    raw('model-profile-ngram-use-hint'),
    'retired by 43 1.1',
  ).toBeUndefined()
  expect(raw('model-profile-ngram-cache-hint')).toBe(
    "Drafts tokens from the text already in the context through llama.cpp's n-gram cache. It has no settings, and this page sets no cache files, so it learns from the context only.\nDefault: off.\nFlag: --spec-type ngram-cache",
  )
  expect(raw('model-profile-ngram-unknown-hint')).toBe(
    'llama.cpp knows no speculative type of this name, so the model cannot load while spec-type lists it. Untick it and save to remove it.',
  )
  expect(raw('model-profile-assets-read-only')).toBe(
    'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the In use boxes under Speculative decoding.',
  )
  expect(raw('model-profile-ngram-off'), 'the removed note').toBeUndefined()
})

test('42 NG.11: the instance profile model entry page shows no In use group and no n-gram group', async () => {
  startAt(instanceProfileModelHref(PROFILE, MODEL_PROFILE_ID))
  localStorage.setItem('pai-cards:instance-profile-entry', '[]')
  fakeBff({
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { model: LISTED, 'spec-type': 'ngram-mod,draft-mtp' },
          { profile: PROFILE, server: SERVER },
        ),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1 })
  expect(
    within(main).queryByRole('group', {
      name: S('model-profile-ngram-in-use'),
    }),
  ).toBeNull()
  expect(
    within(main).queryByRole('heading', { level: 4, name: 'ngram-mod' }),
  ).toBeNull()
})

// NG.10 (pai-bff: no draft check for an n-gram-only edit) is a Rust test.
// NG.12 (layout, 320 px, axe) is the designer's UX check.
