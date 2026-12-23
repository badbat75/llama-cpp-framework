// Brief 101 (fe/briefs/101-ple-editable.md), slice PLE2: `ple` as one editable
// text field in the model profile's Assets card. "101.n" is the brief's
// criterion n. 101.8 (320 px, no sideways scroll) is a layout fact jsdom does
// not draw: it goes to the UX check and the designer's review, not here.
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
import {
  MODELS_DIR,
  MODEL_FILES,
  deferred,
  en,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const PUT = `/api/profiles/model/${ID}`
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const LABEL = 'Per-layer n-gram table'
/** The brief's hint text (103.5 replaces 101.1's long one). */
const HINT =
  'Extra GGUF shards for the model, comma separated; paths may live anywhere. The box grows to eight rows, then scrolls.'
const SAVED = 'qwen/Qwen3-27B-00002-of-00002.gguf, qwen/aux-table.gguf'
const KWARGS = en('model-profile-chat-kwargs')

let dialogs: ReturnType<typeof stubDialog>
/** The held saves of this test, resolved after it so no promise is left open. */
let held: ReturnType<typeof deferred>[] = []

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  for (const d of held)
    d.resolve(reply(200, modelProfileDoc({}, { revision: 'r2' })))
  held = []
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

type Bff = ReturnType<typeof fakeBff>

/** The page of profile `ID` with `ple` (and other values) held, its cards open. */
async function page(
  values: Record<string, string> = {},
  options: BffOptions = {},
): Promise<{ bff: Bff; main: HTMLElement }> {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { model: LISTED, 'spec-type': 'ngram-mod', ...values },
          { revision: 'r1' },
        ),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!
const field = () =>
  within(body()).getByRole('textbox', { name: LABEL }) as HTMLTextAreaElement
const pickerGroup = () =>
  within(body()).getByRole('group', { name: 'Draft model' })
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'
const changedMark = () => within(body()).queryByText(en('field-changed'))

/** The values the one PUT of the profile sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  const puts = bff.to('PUT', PUT)
  expect(puts, 'one save').toHaveLength(1)
  return (puts[0]!.body as { values: Record<string, unknown> }).values
}

async function save(main: HTMLElement, bff: Bff) {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
}

/** The ids of `aria-describedby`, in order. */
function describedIds(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
}

// ── 101.1: the field, its label and hint, and the list row that leaves ────

test('101.1: the Assets card has a text field labelled Per-layer n-gram table, with the hint under it named by aria-describedby', async () => {
  await page()
  const el = field()
  expect(el.tagName, 'a multi-line text box (103.1)').toBe('TEXTAREA')
  const hint = Array.from(body().querySelectorAll('p.muted')).find(
    (p) => p.textContent === HINT,
  )
  expect(hint, 'the hint is a muted paragraph of the card').toBeDefined()
  expect(describedIds(el), 'the hint id is in aria-describedby').toContain(
    hint!.id,
  )
  expect(
    en('model-profile-ple-hint'),
    'the hint text of the strings file',
  ).toBe(HINT)
})

test('101.1: the field is shown for a profile that holds no ple, and no list row names it', async () => {
  await page()
  expect(
    Array.from(body().querySelectorAll('dt')).some(
      (d) => d.textContent === LABEL,
    ),
    'no description-list row for ple, before the field is looked for',
  ).toBe(false)
  expect(field(), 'the field with no ple held').not.toBeNull()
  expect(
    Array.from(body().querySelectorAll('dt')).some(
      (d) => d.textContent === LABEL,
    ),
    'no description-list row for ple',
  ).toBe(false)
})

test('101.1: a held ple shows no list row: the field is the only place it is shown', async () => {
  await page({ ple: SAVED })
  expect(
    Array.from(body().querySelectorAll('dt')).some(
      (d) => d.textContent === LABEL,
    ),
    'no description-list row for ple',
  ).toBe(false)
  expect(field().value, 'the field holds it').toBe(SAVED)
})

test('101.1: the Assets intro keeps its original text whether or not ple is held', async () => {
  const none = await page()
  const introNone = none.main.querySelector(
    '.assets-card > .intro',
  )?.textContent
  cleanup()
  startAt('')
  const held = await page({ ple: SAVED })
  expect(
    held.main.querySelector('.assets-card > .intro')?.textContent,
    'the intro with ple held',
  ).toBe(en('model-profile-assets-read-only'))
  expect(introNone, 'the intro with no ple').toBe(
    en('model-profile-assets-read-only'),
  )
})

// ── 101.2: the saved value as the file has it, trimmed ─────────────────────

test('101.2: a saved list arrives in the field as the file has it', async () => {
  await page({ ple: SAVED })
  expect(field().value).toBe(SAVED)
})

test('101.2: a saved list with spaces and tabs round it arrives trimmed', async () => {
  await page({ ple: ` \t${SAVED}\t ` })
  expect(field().value).toBe(SAVED)
})

test('101.2: no ple is an empty field, with no placeholder that names a value', async () => {
  await page()
  expect(field().value).toBe('')
  expect(
    field().getAttribute('placeholder') ?? '',
    'no value as placeholder',
  ).not.toContain('qwen/')
})

// ── 101.3: the changed mark follows the trimmed text ───────────────────────

test('101.3: typing a different list shows the changed mark and makes the page dirty', async () => {
  const { main } = await page({ ple: SAVED })
  fireEvent.change(field(), { target: { value: 'qwen/other.gguf' } })
  expect(changedMark(), 'the changed mark').not.toBeNull()
  expect(describedIds(field())).toContain(changedMark()!.id)
  expect(isClean(main), 'Save follows the change').toBe(false)
})

test('101.3: put back to the saved text, with spaces round it, the field is not changed and sends nothing', async () => {
  const { bff, main } = await page({ ple: SAVED })
  fireEvent.change(field(), { target: { value: 'qwen/other.gguf' } })
  fireEvent.change(field(), { target: { value: ` ${SAVED}\t` } })
  expect(changedMark(), 'no changed mark').toBeNull()
  expect(isClean(main), 'the page is clean again').toBe(true)
  expect(bff.to('PUT', PUT), 'nothing sent').toHaveLength(0)
})

// ── 101.4: what Save sends ──────────────────────────────────────────────────

test('101.4: a typed list is sent trimmed of spaces and tabs at both ends, otherwise as typed', async () => {
  const { bff, main } = await page()
  fireEvent.change(field(), {
    target: { value: '\t qwen/a.gguf,  qwen/b.gguf \t' },
  })
  await save(main, bff)
  expect(sentValues(bff).ple, 'written as typed, no re-join').toBe(
    'qwen/a.gguf,  qwen/b.gguf',
  )
})

test('101.4: an emptied field (blank after trimming) sends ple null', async () => {
  const { bff, main } = await page({ ple: SAVED })
  fireEvent.change(field(), { target: { value: '   ' } })
  await save(main, bff)
  expect('ple' in sentValues(bff), 'ple is sent').toBe(true)
  expect(sentValues(bff).ple, 'cleared').toBeNull()
})

test('101.4: an unchanged ple is not sent, while another field is saved', async () => {
  const { bff, main } = await page({
    ple: SAVED,
    'chat-template-kwargs': '{"enable_thinking": false}',
  })
  // The positive control: the field holds the list (red today, no field yet).
  expect(field().value, 'the field holds the saved list').toBe(SAVED)
  fireEvent.change(within(main).getByRole('textbox', { name: KWARGS }), {
    target: { value: '{"enable_thinking": true}' },
  })
  await save(main, bff)
  expect('ple' in sentValues(bff), 'ple is not sent').toBe(false)
})

// ── 101.5: refusals ─────────────────────────────────────────────────────────

test('101.5: a 422 comment-markers on ple marks the field, focuses it and keeps the typed text', async () => {
  const { bff, main } = await page(
    {},
    {
      modelProfileSave: () =>
        reply(422, {
          key: 'comment-markers',
          args: ['ple'],
          field: 'ple',
        }),
    },
  )
  fireEvent.change(field(), { target: { value: 'qwen/a.gguf; note' } })
  fireEvent.click(saveButton(main))
  const text = en('api-comment-markers', 'ple')
  await within(main).findByText(en('save-refused', text))
  const el = field()
  expect(el.getAttribute('aria-invalid'), 'marked invalid').toBe('true')
  const error = describedIds(el)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, 'the refusal text is shown on the field').toBeDefined()
  await waitFor(() =>
    expect(document.activeElement, 'focus in the field').toBe(el),
  )
  expect(el.value, 'the typed text is kept').toBe('qwen/a.gguf; note')
  expect(bff.to('PUT', PUT)).toHaveLength(1)
})

test('101.5: a comma list with spaces after the commas is accepted as typed', async () => {
  const { bff, main } = await page()
  fireEvent.change(field(), { target: { value: 'qwen/a.gguf, qwen/b.gguf' } })
  await save(main, bff)
  expect(field().getAttribute('aria-invalid'), 'not refused').not.toBe('true')
  expect(sentValues(bff).ple).toBe('qwen/a.gguf, qwen/b.gguf')
})

// ── 101.6: off while a save runs ────────────────────────────────────────────

test('101.6: the field is switched off while a save runs', async () => {
  const late = deferred()
  held.push(late)
  const { bff, main } = await page({}, { modelProfileSave: () => late.promise })
  fireEvent.change(field(), { target: { value: 'qwen/a.gguf' } })
  await save(main, bff)
  expect(field().disabled, 'off while the save runs').toBe(true)
})

// ── 101.7: names, tie-ins and tab order ─────────────────────────────────────

test('101.7: the label is tied to the input by for, the hint and any error by aria-describedby', async () => {
  await page()
  const el = field()
  const label = Array.from(body().querySelectorAll('label')).find(
    (l) => l.textContent === LABEL,
  )
  expect(label, 'a visible label with the field name').toBeDefined()
  expect(label!.getAttribute('for'), 'label for the input').toBe(el.id)
})

test('101.7: the field is one Tab stop after the Draft model picker and before the next card', async () => {
  await page()
  const stops = Array.from(
    document.querySelectorAll<HTMLElement>(
      'main input, main select, main textarea, main button',
    ),
  ).filter((e) => !e.hasAttribute('disabled') && e.closest('[hidden]') === null)
  const el = field()
  const i = stops.indexOf(el)
  expect(i, 'the field is a tab stop').toBeGreaterThan(-1)
  const box = pickerGroup().closest('.source-picker')!
  const boxStops = Array.from(
    box.querySelectorAll<HTMLElement>(
      'input, select, textarea, button, a[href]',
    ),
  ).filter((e) => !e.hasAttribute('disabled') && e.closest('[hidden]') === null)
  expect(
    stops[i - 1],
    'the stop before the field is the last control of the Draft model picker',
  ).toBe(boxStops[boxStops.length - 1])
  // Brief 103.6: Browse is the textarea's next Tab stop, the next card's control follows it.
  expect(stops[i + 1], 'Browse is the next stop').toBe(
    within(body()).getByRole('button', { name: /^Browse files for Per-layer/ }),
  )
  expect(
    body().contains(stops[i + 2]!),
    'the next stop after Browse leaves the Assets card',
  ).toBe(false)
})
