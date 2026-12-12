// Brief 43 (fe/briefs/43-ngram-card-follow-ups.md): the Speculative decoding
// card's follow-ups after brief 42. "43.n" is the brief's criterion n. 43.11
// and 43.12 are the UX check's (fe/ux/check.js, states and probes of its
// section 5): jsdom draws no boxes, so they are not pinned here.
//
// The texts of the keys the brief adds are read from strings/en_US.json itself
// (the EN mirror of test/bff.ts is not the reference for them). Existing keys
// are read through en(). The brief's literal texts are written out here.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
import { fieldId } from './ModelProfileCards.tsx'
import strings from './strings/en_US.json'
import {
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  flushEffects,
  modelProfileDoc,
  reply,
  settled,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const CARD = en('model-profile-speculative-decoding')
const CARD_BODY = 'model-profile-card-speculative-decoding-body'
const SIZE_N = 'spec-ngram-simple-size-n'
const RANGE_1_1024 = en('field-error-number', '1', '1024')
/** The fields of each known n-gram group (the keys its rows write). */
const FIELDS_OF: Record<string, string[]> = {
  'ngram-mod': [
    'spec-ngram-mod-n-match',
    'spec-ngram-mod-n-min',
    'spec-ngram-mod-n-max',
  ],
  'ngram-simple': ['spec-ngram-simple-size-n', 'spec-ngram-simple-size-m'],
  'ngram-map-k': ['spec-ngram-map-k-size-n', 'spec-ngram-map-k-size-m'],
  'ngram-map-k4v': [
    'spec-ngram-map-k4v-size-n',
    'spec-ngram-map-k4v-size-m',
    'spec-ngram-map-k4v-min-hits',
  ],
}
const KNOWN = Object.keys(FIELDS_OF)

/** The text of an en_US.json key, read from the file itself. */
function S(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key]
  if (text === undefined) throw new Error(`no en_US.json key ${key} (brief 43)`)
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

/** A file main model page with the `values` read, the card open. */
async function form(values: Record<string, string>, options: BffOptions = {}) {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff: Bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({ model: LISTED, ...values }, { revision: 'r1' }),
      ),
    ...options,
  })
  const view = render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await openCard(main)
  const rerender = () => view.rerender(<App />)
  return { bff, main, rerender }
}

/** The page of a model whose read changes once the save answers 409 (42 NG.9). */
async function clash(
  base: Record<string, string>,
  fresh: Record<string, string>,
  edit: (main: HTMLElement) => void,
) {
  let reads = 0
  const doc = (values: Record<string, string>, revision: string) =>
    modelProfileDoc({ model: LISTED, ...values }, { revision })
  const bff: Bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () => {
      reads += 1
      return reply(200, reads === 1 ? doc(base, 'r1') : doc(fresh, 'r2'))
    },
    modelProfileSave: () =>
      reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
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
  return { bff, main }
}

/** The box of an n-gram group: the checkbox named `<type>` in its h4
 * (AMENDED by 74 NP.1: was `draft with <type>` in an `In use` fieldset). */
const boxOf = (main: HTMLElement, type: string) =>
  within(main).getByRole('checkbox', { name: type }) as HTMLInputElement
/** The head line of a box (74 NP.1): the `.group-head` its control sits in
 * (AMENDED: was the box's fieldset). */
const boxField = (type: string) =>
  control(`spec-type:${type}`).closest('.group-head') as HTMLElement
/** The wrapper of a group's fields (43 4), which must exist. */
function wrapOf(type: string): HTMLElement {
  const el = document.getElementById(`model-profile-group-${type}-fields`)
  expect(el, `#model-profile-group-${type}-fields`).not.toBeNull()
  return el as HTMLElement
}
/** A field's control, by key. */
function control(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}
/** A field's default box, by key. */
function defaultBox(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-box`)
  expect(el, `the default box of ${key}`).not.toBeNull()
  return el as HTMLInputElement
}
/** The text of the lines the element's aria-describedby names, joined. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' | ')
const bodyEl = () => document.getElementById(CARD_BODY)!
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

// ── 43.1 ────────────────────────────────────────────────────────────────────

test('43.1: the card body opens with the intro as its first paragraph, the card heading has no About toggle, and the first group reads Draft model', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  const first = bodyEl().querySelector('p') as HTMLElement | null
  expect(first?.className, 'the first paragraph of the body is p.intro').toBe(
    'intro',
  )
  expect(first!.textContent).toBe(en('model-profile-speculative-intro'))
  const heading = within(main).getByRole('heading', { level: 3, name: CARD })
  expect(
    [...heading.querySelectorAll('button')].map((b) => b.id),
    'the heading holds the card toggle only',
  ).toEqual([`${CARD_BODY}-toggle`])
  expect(bodyEl().querySelector('h4')!.textContent).toBe('Draft model')
})

// ── 43.2 ────────────────────────────────────────────────────────────────────

test.each(KNOWN.map((type) => ({ type })))(
  '43.2: the $type box has no About button on its head line and no hint id in its aria-describedby',
  async ({ type }) => {
    const { main } = await form({ 'spec-type': 'ngram-mod' })
    const box = boxOf(main, type)
    expect(
      within(boxField(type)).queryAllByRole('button'),
      'no About button',
    ).toEqual([])
    expect(
      box.getAttribute('aria-describedby') ?? '',
      'no -hint id',
    ).not.toMatch(/-hint\b/)
    expect(
      document.getElementById(`${fieldId(`spec-type:${type}`)}-hint`),
    ).toBeNull()
  },
)

test('43.2: the ngram-cache box keeps its About, and its aria-describedby names model-profile-ngram-cache-hint', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-cache')
  expect(
    // AMENDED by 74 NP.3: the About is on the head line, named for the type.
    within(boxField('ngram-cache')).getByRole('button', {
      name: `${en('field-about')} ngram-cache`,
    }),
  ).toBeTruthy()
  // The hint's first line: the rest of its text is drawn on lines of its own.
  expect(described(box)).toContain(
    en('model-profile-ngram-cache-hint').split('\n')[0]!,
  )
})

// ── 43.3 ────────────────────────────────────────────────────────────────────

test('43.3 (amended by 74 NP.4): an unknown entry shows its note as a p.note after its head line (the box is in its h4), the box names the note first, and its head line has no About', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,ngram-foo' })
  const h4 = within(main).getByRole('heading', { level: 4, name: 'ngram-foo' })
  const note = document.getElementById('model-profile-group-ngram-foo-note')!
  expect(note, 'the note').not.toBeNull()
  expect(note.tagName, 'a paragraph').toBe('P')
  expect(note.className, 'p.note').toBe('note')
  expect(note.textContent).toBe(S('model-profile-ngram-unknown-hint'))
  const box = boxOf(main, 'ngram-foo')
  expect(
    h4.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the note after the h4',
  ).toBeTruthy()
  expect(h4.contains(box), 'the box is inside the h4').toBe(true)
  expect(
    box.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the note after the box (the box is in the h4)',
  ).toBeTruthy()
  expect(
    (box.getAttribute('aria-describedby') ?? '').split(/\s+/)[0],
    'the box names the note first',
  ).toBe(note.id)
  expect(box.checked, 'the held entry is ticked').toBe(true)
  expect(
    within(boxField('ngram-foo')).queryAllByRole('button'),
    'no About',
  ).toEqual([])
})

// ── 43.4 ────────────────────────────────────────────────────────────────────

test('43.4: with ngram-mod ticked and draft-mtp listed, the ticked group shows its wrapper, each unticked known group hides its wrapper, and each box says so', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const shown = wrapOf('ngram-mod')
  expect(shown.hidden, 'ngram-mod wrapper shown').toBe(false)
  expect(boxOf(main, 'ngram-mod').getAttribute('aria-expanded')).toBe('true')
  expect(boxOf(main, 'ngram-mod').getAttribute('aria-controls')).toBe(
    'model-profile-group-ngram-mod-fields',
  )
  for (const type of ['ngram-simple', 'ngram-map-k', 'ngram-map-k4v']) {
    expect(wrapOf(type).hidden, `${type} wrapper hidden`).toBe(true)
    expect(boxOf(main, type).getAttribute('aria-expanded')).toBe('false')
    expect(boxOf(main, type).getAttribute('aria-controls')).toBe(
      `model-profile-group-${type}-fields`,
    )
  }
})

test('43.4: a hidden group keeps all its fields inside its wrapper and no role query reaches them', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const reachable = [
    ...within(main).queryAllByRole('textbox'),
    ...within(main).queryAllByRole('spinbutton'),
  ]
  for (const type of ['ngram-simple', 'ngram-map-k', 'ngram-map-k4v']) {
    for (const key of FIELDS_OF[type]!) {
      expect(
        control(key).closest('[id$="-fields"]'),
        `${key} is in the ${type} wrapper`,
      ).toBe(wrapOf(type))
      expect(reachable, `${key} is not reachable`).not.toContain(control(key))
    }
  }
})

test('43.4: with ngram-cache and an unknown entry, neither box has aria-expanded or aria-controls, and neither has a wrapper', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,ngram-foo' })
  for (const type of ['ngram-cache', 'ngram-foo']) {
    const box = boxOf(main, type)
    expect(box.hasAttribute('aria-expanded'), `${type} aria-expanded`).toBe(
      false,
    )
    expect(box.hasAttribute('aria-controls'), `${type} aria-controls`).toBe(
      false,
    )
  }
  expect(
    document.getElementById('model-profile-group-ngram-cache-fields'),
  ).toBeNull()
  expect(
    document.getElementById('model-profile-group-ngram-foo-fields'),
  ).toBeNull()
})

test('43.4: the Draft model group keeps its off note and disabled fields when no drafter is picked', async () => {
  await form({ 'spec-type': 'ngram-mod' })
  const note = within(bodyEl()).getByText(en('model-profile-draft-group-off'))
  expect(
    note.closest('[role="group"]'),
    'the note is in the Draft model group',
  ).toContain(control('spec-draft-n-max'))
  expect(control('spec-draft-n-max').disabled).toBe(true)
})

// ── 43.5 ────────────────────────────────────────────────────────────────────

test('43.5: ticking the ngram-simple box shows its wrapper and sets aria-expanded true, unticking hides it again; the focus stays on the box both times and no request is sent', async () => {
  const { bff, main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-simple')
  const wrap = wrapOf('ngram-simple')
  expect(wrap.hidden).toBe(true)
  const calls = bff.calls.length
  box.focus()
  flushEffects(rerender)
  fireEvent.click(box)
  expect(wrap.hidden, 'shown once ticked').toBe(false)
  expect(box.getAttribute('aria-expanded')).toBe('true')
  await settled(rerender, () =>
    expect(document.activeElement, 'focus after tick').toBe(box),
  )
  flushEffects(rerender)
  fireEvent.click(box)
  expect(wrap.hidden, 'hidden once unticked').toBe(true)
  expect(box.getAttribute('aria-expanded')).toBe('false')
  await settled(rerender, () =>
    expect(document.activeElement, 'focus after untick').toBe(box),
  )
  expect(bff.calls.length, 'no request').toBe(calls)
})

// ── 43.6 ────────────────────────────────────────────────────────────────────

test('43.6: a value typed into a field of an unticked group is sent on save, and spec-type is not sent when the boxes are back to the read', async () => {
  const { bff, main } = await form({ 'spec-type': 'ngram-mod' })
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  tick(main, 'ngram-simple')
  const values = await saveOne(main, bff)
  expect(String(values[SIZE_N]), 'the typed value').toBe('20')
  expect(values, 'spec-type as the read composes it').not.toHaveProperty(
    'spec-type',
  )
})

test('43.6: ticking again before saving shows the field with 20 and its default box clear', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  tick(main, 'ngram-simple')
  tick(main, 'ngram-simple')
  expect(control(SIZE_N).value).toBe('20')
  expect(defaultBox(SIZE_N).checked, 'default box clear').toBe(false)
})

// ── 43.7 ────────────────────────────────────────────────────────────────────

test('43.7: after the untick the closed card toggle counts the changed field: 1 changed', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  tick(main, 'ngram-simple')
  const toggle = within(main)
    .getByRole('heading', { level: 3, name: CARD })
    .querySelector('button')!
  fireEvent.click(toggle)
  expect(
    within(main).getByRole('button', {
      name: `${CARD} ${en('card-changed', '1')}`,
    }),
  ).toBeTruthy()
})

// ── 43.8 ────────────────────────────────────────────────────────────────────

test('43.8: a range failure on a hidden field shows its group, keeps the box unticked, puts the error under the field and names it on the box, sends nothing, and moves the focus to the box', async () => {
  const { bff, main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-simple')
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '0' } })
  flushEffects(rerender)
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  await settled(rerender, () =>
    expect(document.activeElement, 'focus on the box').toBe(box),
  )
  expect(wrapOf('ngram-simple').hidden, 'the group is shown').toBe(false)
  expect(box.getAttribute('aria-expanded')).toBe('true')
  expect(box.checked, 'the box stays unticked').toBe(false)
  const error = document.getElementById(`${fieldId(SIZE_N)}-error`)
  expect(error?.textContent, 'the range text under the field').toBe(
    RANGE_1_1024,
  )
  expect(control(SIZE_N).getAttribute('aria-invalid')).toBe('true')
  expect(box.getAttribute('aria-describedby')?.split(/\s+/)).toContain(
    `${fieldId(SIZE_N)}-error`,
  )
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('43.8: a 422 on a hidden field shows its group, puts the line under the box, and the bar says save-refused', async () => {
  const line = S('api-not-a-number', SIZE_N, '20')
  const { main, rerender } = await form(
    { 'spec-type': 'ngram-mod' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-a-number',
          args: [SIZE_N, '20'],
          field: SIZE_N,
        }),
    },
  )
  const box = boxOf(main, 'ngram-simple')
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  flushEffects(rerender)
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(control(SIZE_N).getAttribute('aria-invalid')).toBe('true'),
  )
  expect(wrapOf('ngram-simple').hidden, 'the group is shown').toBe(false)
  expect(box.getAttribute('aria-expanded')).toBe('true')
  await settled(rerender, () =>
    expect(document.activeElement, 'focus on the box').toBe(box),
  )
  expect(described(box), 'the box speaks the error').toContain(line)
  expect(within(main).getByRole('alert').textContent).toContain(
    S('save-refused', line),
  )
})

// ── 43.9 ────────────────────────────────────────────────────────────────────

test('43.9 (a): after the read again, a group the file now lists (ngram-map-k) has no hidden wrapper', async () => {
  await clash(
    { 'spec-type': 'ngram-mod' },
    { 'spec-type': 'ngram-mod,ngram-simple,ngram-map-k' },
    (m) => tick(m, 'ngram-simple'),
  )
  await waitFor(() => expect(wrapOf('ngram-map-k').hidden).toBe(false))
})

test('43.9 (b): after the read again, a group the file no longer lists (ngram-mod) has hidden', async () => {
  await clash(
    { 'spec-type': 'ngram-mod' },
    { 'spec-type': 'ngram-simple' },
    (m) => tick(m, 'ngram-simple'),
  )
  await waitFor(() => expect(wrapOf('ngram-mod').hidden).toBe(true))
})

// ── 43.10 ───────────────────────────────────────────────────────────────────

test('43.10: the three keys of brief section 3 have the brief texts in en_US.json, and Draft model is the heading text', () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-draft-model-group']).toBe('Draft model')
  // AMENDED by 46.11 (19e-A): the intro's first sentence names the drafters.
  // Was: "...the draft model or drafter picked in Assets (draft-mtp, draft-dflash, draft-dspark, draft-simple)."
  // AMENDED by 74 NP.6: the drafter list and "In use" are gone.
  expect(table['model-profile-speculative-intro']).toBe(
    'Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.',
  )
  expect(table['model-profile-ngram-unknown-hint']).toBe(
    'llama.cpp knows no speculative type of this name, so the model cannot load while spec-type lists it. Untick it and save to remove it.',
  )
})

test('43.10: model-profile-ngram-use-hint is gone from en_US.json and from the page code', () => {
  expect(
    (strings as Record<string, string>)['model-profile-ngram-use-hint'],
    'the key in en_US.json',
  ).toBeUndefined()
  for (const file of ['ModelProfileCards.tsx', 'ModelProfilePage.tsx']) {
    const code = readFileSync(join(import.meta.dirname, file), 'utf8')
    expect(code, `${file} asks for the key`).not.toContain(
      'model-profile-ngram-use-hint',
    )
  }
})

test('43.10: no em-dash in the strings file or in the page code (the brief adds none)', () => {
  const EM = '\u2014'
  expect(JSON.stringify(strings), 'en_US.json').not.toContain(EM)
  for (const file of ['ModelProfileCards.tsx', 'ModelProfilePage.tsx']) {
    const code = readFileSync(join(import.meta.dirname, file), 'utf8')
    expect(code, file).not.toContain(EM)
  }
})
