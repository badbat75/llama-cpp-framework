// Brief 74 (fe/briefs/74-ngram-card-polish.md): the n-gram groups' polish.
// "NP.n" is the brief's criterion n. NP.11 is the UX check's (fe/ux/check.js,
// the probe `ngram`): jsdom draws no boxes, so it is not pinned here; neither
// is NP.3's 4 px vertical alignment (geometry).
//
// The texts the brief names are written out here as literals (the brief is the
// reference); the page reads them from strings/en_US.json, the coder's file.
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
const KNOWN = ['ngram-mod', 'ngram-simple', 'ngram-map-k', 'ngram-map-k4v']
const FIVE = [...KNOWN, 'ngram-cache']
const INTRO =
  'Draft model applies to the drafter picked in Assets. An n-gram drafter drafts from the context, needs no draft model and can run beside one: tick it to run it and show its settings; unticked, they are hidden and saved as they are.'
const REFUSED_KEY = 'A setting below was refused: tick {0} to correct it.'
const refusedText = (type: string) => REFUSED_KEY.replace('{0}', type)
const READ_ONLY =
  'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the boxes beside their names under Speculative decoding.'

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

async function openCard(main: HTMLElement) {
  const heading = await within(main).findByRole('heading', {
    level: 3,
    name: CARD,
  })
  const toggle = heading.querySelector('button')!
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
  await within(main).findByRole('group', { name: 'ngram-mod' })
}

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

/** The box of an n-gram group: the checkbox named exactly `<type>`. */
const boxOf = (main: HTMLElement, type: string) =>
  within(main).getByRole('checkbox', { name: type }) as HTMLInputElement
const h4Of = (main: HTMLElement, type: string) =>
  within(main).getByRole('heading', { level: 4, name: type })
const groupOf = (main: HTMLElement, type: string) =>
  within(main).getByRole('group', { name: type })
const wrapOf = (type: string) =>
  document.getElementById(`model-profile-group-${type}-fields`) as HTMLElement
const refusedOf = (type: string) =>
  document.getElementById(`model-profile-group-${type}-refused`)
function control(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-control`)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}
function defaultBox(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-box`)
  expect(el, `the default box of ${key}`).not.toBeNull()
  return el as HTMLInputElement
}
const ids = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const bodyEl = () => document.getElementById(CARD_BODY)!
const tick = (main: HTMLElement, type: string) =>
  fireEvent.click(boxOf(main, type))

/** `0` typed into ngram-simple's Lookup n-gram, then the group unticked. */
function breakSimple(main: HTMLElement, rerender: () => void) {
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '0' } })
  flushEffects(rerender)
  tick(main, 'ngram-simple')
}

// ── NP.1 ────────────────────────────────────────────────────────────────────

test.each(KNOWN.map((type) => ({ type })))(
  'NP.1: the $type h4 holds one checkbox in a label, named exactly $type, and the h4 and its group are named $type',
  async ({ type }) => {
    const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
    const h4 = h4Of(main, type)
    const box = boxOf(main, type)
    expect(box.id).toBe(`model-profile-spec-type:${type}-control`)
    expect(h4.id, 'the h4 id of today').toBe(`model-profile-group-${type}`)
    expect([...h4.querySelectorAll('input, select, textarea')]).toEqual([box])
    expect(box.closest('label'), 'the box is inside a label').not.toBeNull()
    expect(h4.contains(box.closest('label')), 'the label is in the h4').toBe(
      true,
    )
    expect(groupOf(main, type).getAttribute('aria-labelledby')).toBe(h4.id)
  },
)

test('NP.1: ngram-cache and no entry of the card has an In use fieldset, an In use text or a draft with text', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const h4 = h4Of(main, 'ngram-cache')
  expect(h4.contains(boxOf(main, 'ngram-cache'))).toBe(true)
  expect(within(main).queryByRole('group', { name: 'In use' })).toBeNull()
  const text = bodyEl().textContent ?? ''
  expect(text, 'no In use').not.toContain('In use')
  expect(text, 'no draft with').not.toContain('draft with')
  expect(
    FIVE.map((t) => boxOf(main, t).id),
    'five boxes',
  ).toHaveLength(5)
})

// ── NP.2 ────────────────────────────────────────────────────────────────────

test('NP.2: ngram-mod ticked and the other known boxes unticked keep aria-expanded and aria-controls, their wrappers follow the head line as siblings and are never inside the h4', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,draft-mtp' })
  const mod = boxOf(main, 'ngram-mod')
  expect(mod.getAttribute('aria-expanded')).toBe('true')
  expect(mod.getAttribute('aria-controls')).toBe(
    'model-profile-group-ngram-mod-fields',
  )
  for (const type of ['ngram-simple', 'ngram-map-k', 'ngram-map-k4v']) {
    expect(boxOf(main, type).getAttribute('aria-expanded'), type).toBe('false')
    expect(wrapOf(type).hidden, `${type} wrapper`).toBe(true)
  }
  for (const type of KNOWN) {
    expect(h4Of(main, type).contains(wrapOf(type)), `${type} not in h4`).toBe(
      false,
    )
    expect(
      wrapOf(type).closest('.subgroup'),
      `${type}: wrapper and head line share the group`,
    ).toBe(boxOf(main, type).closest('.subgroup'))
    expect(
      boxOf(main, type).closest('.group-head')!.contains(wrapOf(type)),
      `${type}: the wrapper is after the head line, not in it`,
    ).toBe(false)
    expect(
      boxOf(main, type)
        .closest('.group-head')!
        .compareDocumentPosition(wrapOf(type)) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `${type}: the wrapper follows the head line`,
    ).toBeTruthy()
  }
})

test('NP.2: ngram-cache and an unknown entry boxes have neither aria-expanded nor aria-controls', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,ngram-foo' })
  for (const type of ['ngram-cache', 'ngram-foo']) {
    expect(boxOf(main, type).hasAttribute('aria-expanded'), type).toBe(false)
    expect(boxOf(main, type).hasAttribute('aria-controls'), type).toBe(false)
  }
})

// ── NP.3 ────────────────────────────────────────────────────────────────────

test('NP.3: the About of ngram-cache is a button on its head line, outside its h4, and opens the hint named by the box; no other n-gram box has an About', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-cache')
  const head = box.closest('.group-head') as HTMLElement
  expect(head, 'a .group-head').not.toBeNull()
  // ASSUMED: the About's name is `About ngram-cache` (field-about + the type).
  const about = within(head).getByRole('button', {
    name: `${en('field-about')} ngram-cache`,
  })
  expect(
    h4Of(main, 'ngram-cache').contains(about),
    'the About is outside the h4',
  ).toBe(false)
  expect(h4Of(main, 'ngram-cache').textContent!.trim()).toBe('ngram-cache')
  fireEvent.click(about)
  const hint = document.getElementById(
    'model-profile-spec-type:ngram-cache-hint',
  )
  expect(hint, 'the hint panel').not.toBeNull()
  expect(hint!.textContent).toContain(
    en('model-profile-ngram-cache-hint').split('\n')[0]!,
  )
  expect(ids(box)).toContain('model-profile-spec-type:ngram-cache-hint')
  for (const type of KNOWN)
    expect(
      within(
        boxOf(main, type).closest('.group-head') as HTMLElement,
      ).queryAllByRole('button'),
      `${type}: no About`,
    ).toEqual([])
})

// ── NP.4 ────────────────────────────────────────────────────────────────────

test('NP.4: an unknown entry has its head line with the box named ngram-foo ticked, then its note, in that order, the box describing the note first', async () => {
  const { main } = await form({ 'spec-type': 'ngram-mod,ngram-foo' })
  const box = boxOf(main, 'ngram-foo')
  const note = document.getElementById('model-profile-group-ngram-foo-note')!
  expect(note.tagName).toBe('P')
  expect(note.className).toBe('note')
  expect(note.textContent).toBe(en('model-profile-ngram-unknown-hint'))
  expect(box.checked).toBe(true)
  expect(h4Of(main, 'ngram-foo').contains(box)).toBe(true)
  expect(
    box.compareDocumentPosition(note) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(ids(box)[0]).toBe(note.id)
})

test('NP.4: after a 422 on spec-type the error of the ngram-foo box follows the note', async () => {
  const { main } = await form(
    { 'spec-type': 'ngram-mod,ngram-foo' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-type', 'ngram-foo', 'x'],
          field: 'spec-type',
        }),
    },
  )
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  const error = await waitFor(() => {
    const el = document.getElementById(
      'model-profile-spec-type:ngram-foo-error',
    )
    expect(el).not.toBeNull()
    return el!
  })
  const note = document.getElementById('model-profile-group-ngram-foo-note')!
  expect(
    note.compareDocumentPosition(error) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the error after the note',
  ).toBeTruthy()
})

test('NP.4: after a 422 on spec-type the ngram-foo box is aria-invalid="true" and describes its own error (the positive pin of the negative one of NP.7)', async () => {
  const { main } = await form(
    { 'spec-type': 'ngram-mod,ngram-foo' },
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'not-one-of',
          args: ['spec-type', 'ngram-foo', 'x'],
          field: 'spec-type',
        }),
    },
  )
  const box = boxOf(main, 'ngram-foo')
  expect(box.hasAttribute('aria-invalid'), 'unmarked before a refusal').toBe(
    false,
  )
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(box.getAttribute('aria-invalid'), 'the refused box').toBe('true'),
  )
  expect(ids(box)).toContain('model-profile-spec-type:ngram-foo-error')
})

// ── NP.5 ────────────────────────────────────────────────────────────────────

test('NP.5: ticking ngram-simple puts changed on its .group-head and ends the box description with its -changed id, unticking back removes both, the focus stays on the box and no request is sent', async () => {
  const { bff, main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  const box = boxOf(main, 'ngram-simple')
  const head = box.closest('.group-head') as HTMLElement
  const changed = 'model-profile-spec-type:ngram-simple-changed'
  expect(head.classList.contains('changed')).toBe(false)
  const calls = bff.calls.length
  box.focus()
  flushEffects(rerender)
  fireEvent.click(box)
  expect(head.classList.contains('changed'), 'changed after tick').toBe(true)
  expect(ids(box).at(-1)).toBe(changed)
  await settled(rerender, () => expect(document.activeElement).toBe(box))
  fireEvent.click(box)
  expect(head.classList.contains('changed'), 'clean after untick').toBe(false)
  expect(ids(box)).not.toContain(changed)
  await settled(rerender, () => expect(document.activeElement).toBe(box))
  expect(bff.calls.length, 'no request').toBe(calls)
})

// ── NP.6 ────────────────────────────────────────────────────────────────────

test('NP.6: the first element of the card body is p.intro with the 3-line text, and it has neither the drafter list nor In use', async () => {
  await form({ 'spec-type': 'ngram-mod' })
  const first = bodyEl().firstElementChild as HTMLElement
  expect(first.tagName).toBe('P')
  expect(first.className).toBe('intro')
  expect(first.textContent).toBe(INTRO)
  expect(first.textContent).not.toContain('draft-mtp')
  expect(first.textContent).not.toContain('In use')
})

// ── NP.7 ────────────────────────────────────────────────────────────────────

test('NP.7: a range failure on an unticked group shows a p.field-error refused line between the head line and the wrapper, and the box describes it before the field error, with no aria-invalid', async () => {
  const { bff, main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  expect(refusedOf('ngram-simple'), 'no line before a refusal').toBeNull()
  breakSimple(main, rerender)
  fireEvent.click(saveButton(main))
  const box = boxOf(main, 'ngram-simple')
  await settled(rerender, () => expect(document.activeElement).toBe(box))
  const line = refusedOf('ngram-simple')
  expect(line, '#model-profile-group-ngram-simple-refused').not.toBeNull()
  expect(line!.tagName).toBe('P')
  expect(line!.classList.contains('field-error')).toBe(true)
  expect(line!.textContent).toBe(refusedText('ngram-simple'))
  expect(line!.hasAttribute('role'), 'not a live region').toBe(false)
  expect(
    groupOf(main, 'ngram-simple').contains(line),
    'inside the group division',
  ).toBe(true)
  expect(
    line!.compareDocumentPosition(wrapOf('ngram-simple')) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'before the wrapper',
  ).toBeTruthy()
  expect(
    ids(box).filter((id) =>
      [
        'model-profile-group-ngram-simple-refused',
        `${fieldId(SIZE_N)}-error`,
      ].includes(id),
    ),
    'the refused line, then the field error',
  ).toEqual([
    'model-profile-group-ngram-simple-refused',
    `${fieldId(SIZE_N)}-error`,
  ])
  expect(box.hasAttribute('aria-invalid'), 'the switch is never marked').toBe(
    false,
  )
  expect(puts(bff)).toHaveLength(0)
})

// ── NP.8 ────────────────────────────────────────────────────────────────────

test('NP.8: after a 422 on a field of an unticked group the line shows; ticking removes it and its id while the field error stays; unticking shows it again; a successful save removes it', async () => {
  const { main, rerender } = await form(
    { 'spec-type': 'ngram-mod' },
    {
      modelProfileSave: (_body, _id, n) =>
        n === 1
          ? reply(422, {
              key: 'not-a-number',
              args: [SIZE_N, '20'],
              field: SIZE_N,
            })
          : reply(200, { revision: 'r2', running: false }),
    },
  )
  const box = boxOf(main, 'ngram-simple')
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  flushEffects(rerender)
  tick(main, 'ngram-simple')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(refusedOf('ngram-simple')).not.toBeNull())
  const errorId = `${fieldId(SIZE_N)}-error`
  expect(refusedOf('ngram-simple')!.textContent).toBe(
    refusedText('ngram-simple'),
  )
  tick(main, 'ngram-simple')
  expect(refusedOf('ngram-simple'), 'gone once ticked').toBeNull()
  expect(ids(box)).not.toContain('model-profile-group-ngram-simple-refused')
  expect(
    document.getElementById(errorId),
    'the field error stays',
  ).not.toBeNull()
  tick(main, 'ngram-simple')
  expect(refusedOf('ngram-simple'), 'back once unticked').not.toBeNull()
  // A group whose box is ticked, or with no error, never shows it.
  for (const type of ['ngram-mod', 'ngram-map-k', 'ngram-map-k4v'])
    expect(refusedOf(type), `${type}: no line`).toBeNull()
  fireEvent.change(control(SIZE_N), { target: { value: '20' } })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(refusedOf('ngram-simple')).toBeNull())
})

test('NP.8: a refusal on a field of a ticked group shows no refused line', async () => {
  const { main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  tick(main, 'ngram-simple')
  fireEvent.click(defaultBox(SIZE_N))
  fireEvent.change(control(SIZE_N), { target: { value: '0' } })
  flushEffects(rerender)
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(document.getElementById(`${fieldId(SIZE_N)}-error`)).not.toBeNull(),
  )
  expect(boxOf(main, 'ngram-simple').checked).toBe(true)
  expect(refusedOf('ngram-simple')).toBeNull()
})

// ── NP.9 ────────────────────────────────────────────────────────────────────

test('NP.9: the Draft model group keeps a plain h4 Draft model with no checkbox in it', async () => {
  await form({ 'spec-type': 'ngram-mod' })
  const h4 = [...bodyEl().querySelectorAll('h4')].find(
    (h) => h.textContent === 'Draft model',
  )!
  expect(h4, 'the Draft model h4').toBeDefined()
  expect(h4.querySelector('input, label, button')).toBeNull()
})

// ── NP.10 ───────────────────────────────────────────────────────────────────

test('NP.10: en_US.json holds the changed and new texts, the two retired keys are gone, and no key of the brief has an em-dash', () => {
  const table = strings as Record<string, string>
  expect(table['model-profile-speculative-intro']).toBe(INTRO)
  expect(table['model-profile-ngram-group-refused']).toBe(REFUSED_KEY)
  expect(table['model-profile-assets-read-only']).toBe(READ_ONLY)
  expect(table['model-profile-ngram-in-use'], 'retired').toBeUndefined()
  expect(table['model-profile-ngram-use-toggle'], 'retired').toBeUndefined()
  for (const key of [
    'model-profile-speculative-intro',
    'model-profile-ngram-group-refused',
    'model-profile-assets-read-only',
  ])
    expect(table[key], key).not.toContain('—')
})

test('NP.10: the retired keys are gone from the test strings copy and from the page code', () => {
  const dir = import.meta.dirname
  const copy = readFileSync(join(dir, 'test/bff.ts'), 'utf8')
  for (const key of [
    'model-profile-ngram-in-use',
    'model-profile-ngram-use-toggle',
  ]) {
    expect(copy, `test/bff.ts mentions ${key}`).not.toContain(key)
    for (const f of ['ModelProfileCards.tsx', 'ModelProfilePage.tsx'])
      expect(
        readFileSync(join(dir, f), 'utf8'),
        `${f} asks for ${key}`,
      ).not.toContain(key)
  }
  for (const f of ['ModelProfileCards.tsx', 'ModelProfilePage.tsx'])
    expect(readFileSync(join(dir, f), 'utf8'), `${f}`).toContain(
      'model-profile-ngram-group-refused',
    )
})

// ── NP review fixes (design review of NP: D1 to D4, spacing, dead branch) ───

const dir74 = import.meta.dirname
const sheet74 = () =>
  readFileSync(join(dir74, 'index.css'), 'utf8').replace(
    /\/\*[\s\S]*?\*\//g,
    '',
  )
/** The declaration blocks of the sheet's top-level rules whose selector list has a part satisfying `pick`. */
const blocks74 = (pick: (selector: string) => boolean) =>
  [...sheet74().matchAll(/(?<=^|\})\s*([^{}@][^{}]*)\{([^{}]*)\}/g)]
    .filter((m) => m[1].split(',').some((part) => pick(part.trim())))
    .map((m) => m[2])

test('NP review D2: the refused line names the type to tick, in the one text', async () => {
  const { main, rerender } = await form({ 'spec-type': 'ngram-mod' })
  breakSimple(main, rerender)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(refusedOf('ngram-simple')).not.toBeNull())
  expect(refusedOf('ngram-simple')!.textContent).toBe(
    'A setting below was refused: tick ngram-simple to correct it.',
  )
  expect(en('model-profile-ngram-group-refused', 'ngram-simple')).toBe(
    'A setting below was refused: tick ngram-simple to correct it.',
  )
})

test('NP review D1: .group-head h4 is a flex row so the box is centred in it', () => {
  const found = blocks74((sel) => /^\.group-head h4$/.test(sel))
  expect(found.length, 'a .group-head h4 rule').toBeGreaterThan(0)
  expect(found.some((b) => /display:\s*flex\b/.test(b))).toBe(true)
})

test('NP review D4: the hint panel lines of ngram-cache are spaced by --space-1', () => {
  const found = blocks74((sel) =>
    /\.field-hint\s*>\s*div\s*\+\s*div$/.test(sel),
  )
  expect(
    found.length,
    'a rule ending in .field-hint > div + div',
  ).toBeGreaterThan(0)
  expect(found.some((b) => /margin-top:\s*var\(--space-1\)/.test(b))).toBe(true)
})

test('NP review spacing: the refused line keeps --space-2 below it before the wrapper', () => {
  const found = blocks74((sel) =>
    /^(p)?\.field-error\[id\$=["']?-refused["']?\]$|^\.group-refused$|-refused/.test(
      sel,
    ),
  )
  expect(found.length, 'a rule on the refused line').toBeGreaterThan(0)
  expect(
    found.some((b) =>
      /margin-bottom:\s*var\(--space-2\)|margin:[^;]*var\(--space-2\)/.test(b),
    ),
  ).toBe(true)
})

test('NP review dead branch: ModelProfileRow has no early n-gram return; NgramField renders inside the group head only', () => {
  const src = readFileSync(join(dir74, 'ModelProfileCards.tsx'), 'utf8')
  expect(src).not.toMatch(/if \(row\.kind === 'ngram'\)\s*return <NgramField/)
})

test('NP review D3: the UX probe does not measure the head-to-fieldset gap across a refused line', () => {
  const src = readFileSync(join(dir74, '../ux/check.js'), 'utf8')
  const at = src.indexOf('first fieldset sits')
  expect(at, 'the gap message').toBeGreaterThan(0)
  const probe = src.slice(
    src.lastIndexOf('const wrap = group.querySelector', at),
    at,
  )
  expect(probe, 'the gap check looks at the refused line').toMatch(/-refused/)
})
