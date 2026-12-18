// Brief 103 (fe/briefs/103-ple-field-polish.md), slice PLE3: the `ple` field of
// brief 101 as a growing textarea with a Browse button that appends one path.
// "103.n" is the brief's criterion n. 103.2 (the growth to eight rows) and
// 103.10 (320 px, 40 px targets, the focus ring) are layout facts jsdom does not
// draw: 103.2 is pinned here as stylesheet text, the rest goes to the UX check
// (`model-profile-ple`, `model-profile-ple-two`, `model-profile-ple-browse`).
// The texts of the brief are written as literals here (the strings file is the
// coder's): a pin that read them through the file would be a tautology.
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
const AUX = 'qwen/aux-table.gguf'
const OTHER = `${MODELS_DIR}/gemma/gemma-3-12b-it-Q4_K_M.gguf`
const OTHER_NAME = 'gemma-3-12b-it-Q4_K_M.gguf'
const LABEL = 'Per-layer n-gram table'
const BROWSE = 'Browse files for Per-layer table file'
const DIALOG = 'Choose a per-layer table file'
/** The brief's hint text (103.5, section 1). */
const HINT =
  'Extra GGUF shards for the model, comma separated; paths may live anywhere. The box grows to eight rows, then scrolls.'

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
const browseButton = () => within(body()).getByRole('button', { name: BROWSE })
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'
const changedMark = () => within(body()).queryByText(en('field-changed'))
const statusLines = () =>
  Array.from(body().querySelectorAll<HTMLElement>('[role="status"]')).map(
    (s) => s.textContent ?? '',
  )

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

/** Focus and click, as a press of the button. */
function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** Browse pressed; the dialog opened, its list of rows read. */
async function openBrowse(): Promise<HTMLElement> {
  press(browseButton())
  const d = await screen.findByRole('dialog', { name: DIALOG })
  await waitFor(() =>
    expect(within(d).queryAllByRole('radio').length).toBeGreaterThan(0),
  )
  return d
}

const pickOther = (d: HTMLElement) =>
  press(within(d).getByRole('radio', { name: /^gemma-3-12b/ }))
const choose = (d: HTMLElement) =>
  press(within(d).getByRole('button', { name: 'Choose' }))

// ── 103.3: Enter does nothing, pasted line breaks are removed ───────────────

test('103.3: Enter, with or without Shift, is stopped in the field: the keydown is prevented', async () => {
  await page({ ple: AUX })
  const el = field()
  expect(
    fireEvent.keyDown(el, { key: 'Enter', code: 'Enter' }),
    'Enter: the default is prevented (fireEvent returns false)',
  ).toBe(false)
  expect(
    fireEvent.keyDown(el, { key: 'Enter', code: 'Enter', shiftKey: true }),
    'Shift+Enter: the default is prevented',
  ).toBe(false)
})

test('103.3: Enter during an IME composition is not stopped: the input method keeps its key', async () => {
  await page({ ple: AUX })
  // Positive control (red today): the textarea is the control the rule is about.
  expect(field().tagName, 'the textarea').toBe('TEXTAREA')
  expect(
    fireEvent.keyDown(field(), {
      key: 'Enter',
      code: 'Enter',
      isComposing: true,
    }),
    'the default is left alone (fireEvent returns true)',
  ).toBe(true)
})

test('103.3: a pasted text with line breaks is saved as one line, the breaks removed', async () => {
  const { bff, main } = await page({ ple: AUX })
  // Positive control (red today): a single-line input strips the breaks by itself,
  // so the removal is only pinned once the field is the textarea.
  expect(field().tagName, 'the textarea keeps the breaks to remove').toBe(
    'TEXTAREA',
  )
  fireEvent.change(field(), { target: { value: 'qwen/\r\na\n.gguf' } })
  expect(field().value, 'no line break in the field').toBe('qwen/a.gguf')
  await save(main, bff)
  expect(sentValues(bff).ple, "one line, nothing in the breaks' place").toBe(
    'qwen/a.gguf',
  )
})

test('103.3: a day-one guard: Tab is not stopped, focus moves on as in any field', async () => {
  await page({ ple: AUX })
  expect(
    fireEvent.keyDown(field(), { key: 'Tab', code: 'Tab' }),
    'Tab is not prevented',
  ).toBe(true)
})

// ── 103.6: Browse is switched off while a save runs; its Tab order ─────────

test('103.6: Browse is switched off with the field while a save runs', async () => {
  const late = deferred()
  held.push(late)
  const { bff, main } = await page({}, { modelProfileSave: () => late.promise })
  fireEvent.change(field(), { target: { value: AUX } })
  await save(main, bff)
  expect(browseButton().hasAttribute('disabled'), 'Browse off').toBe(true)
  expect(field().disabled, 'the field off').toBe(true)
})

test('103.6: Browse is the textarea next Tab stop, the next card follows it', async () => {
  await page()
  const stops = Array.from(
    document.querySelectorAll<HTMLElement>(
      'main input, main select, main textarea, main button',
    ),
  ).filter((e) => !e.hasAttribute('disabled') && e.closest('[hidden]') === null)
  const i = stops.indexOf(field())
  expect(i, 'the field is a tab stop').toBeGreaterThan(-1)
  expect(stops[i + 1], 'Browse follows the textarea').toBe(browseButton())
  expect(
    body().contains(stops[i + 2]!),
    'the next stop leaves the Assets card',
  ).toBe(false)
})

test('103.6: Browse sits in the field row, named "Browse files for Per-layer table file"', async () => {
  await page()
  const row = field().closest('.field-control')
  expect(row, 'the textarea is in a field row').not.toBeNull()
  expect(
    within(row as HTMLElement).getByRole('button', { name: BROWSE }),
    'the Browse button of the row',
  ).toBe(browseButton())
})

// ── 103.8: the rules of a refused and an already listed path ───────────────

test('103.8: a path already in the list (trimmed parts compared) leaves the field as it is and says so', async () => {
  const { main } = await page({ ple: `${AUX},  ${OTHER}` })
  const before = field().value
  const d = await openBrowse()
  pickOther(d)
  choose(d)
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: DIALOG })).toBeNull(),
  )
  expect(field().value, 'the field is not changed').toBe(before)
  expect(statusLines(), 'the status says the file is already listed').toContain(
    `${OTHER_NAME} is already in the list.`,
  )
  expect(isClean(main), 'nothing to save').toBe(true)
})

// ── 103.1: the control is a textarea ───────────────────────────────────────

test('103.1: the field is a textarea with the id model-profile-ple-control, two rows, and no input has that id', async () => {
  await page()
  const el = document.getElementById('model-profile-ple-control')
  expect(el?.tagName, 'a multi-line text box').toBe('TEXTAREA')
  expect(el?.getAttribute('rows'), 'two rows at its smallest').toBe('2')
  expect(
    document.querySelector('input#model-profile-ple-control'),
    'no input with the id',
  ).toBeNull()
})

test('103.1: the textarea keeps the input attributes of brief 101: mono, spelling and completion off', async () => {
  await page()
  const el = field()
  expect(el.classList.contains('mono'), 'mono class').toBe(true)
  expect(el.getAttribute('spellcheck'), 'spellCheck false').toBe('false')
  expect(el.getAttribute('autocomplete'), 'autoComplete off').toBe('off')
  expect(el.getAttribute('autocapitalize'), 'autoCapitalize off').toBe('off')
  expect(el.getAttribute('autocorrect'), 'autoCorrect off').toBe('off')
})

// ── 103.2 and 103.6: the rules that style the RENDERED textarea and its row ──
// Every rule is matched with jsdom's own `matches` against the textarea (or its
// row) that the page renders, so a rule whose selector names an ancestor the
// textarea does not have (brief 103's `.assets` on a field outside `dl.assets`)
// matches nothing and the pin is red.

/** The sheet of index.css, comments out, its rules in order with their selectors. */
const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
const RULES = Array.from(SHEET.matchAll(/([^{}]+)\{([^{}]*)\}/g)).map((m) => ({
  sel: m[1]!.trim().replace(/\s+/g, ' '),
  body: m[2]!.replace(/\s+/g, ' '),
  at: m.index ?? 0,
}))

/** The value a rule body gives a property (the last declaration wins), or ''. */
function decl(body: string, name: string): string {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val
}

/** Specificity of one selector: 10 a class, attribute or pseudo-class, 1 a tag. */
function specificity(sel: string): number {
  const classes = (sel.match(/\.[\w-]+|\[[^\]]*\]|:(?!:)[\w-]+/g) ?? []).length
  const bare = sel.replace(/\.[\w-]+|\[[^\]]*\]|:(?!:)[\w-]+(\([^)]*\))?/g, ' ')
  const tags = (bare.match(/(^|[\s>+~])[a-z][\w-]*/g) ?? []).length
  return classes * 10 + tags
}

/** Every selector part of the sheet that matches `el` as the page renders it. */
function rulesMatching(el: Element) {
  const hits: { rule: (typeof RULES)[number]; part: string; spec: number }[] =
    []
  for (const rule of RULES)
    for (const raw of rule.sel.split(',')) {
      const part = raw.trim()
      let hit: boolean
      try {
        hit = el.matches(part)
      } catch {
        // A selector jsdom cannot parse matches nothing.
        hit = false
      }
      if (hit) hits.push({ rule, part, spec: specificity(part) })
    }
  return hits
}

/** True when the rule at `at` sits inside an @media block whose query is `query`. */
function inMedia(at: number, query: string): boolean {
  const head = `@media ${query}`
  for (
    let from = SHEET.indexOf(head);
    from >= 0;
    from = SHEET.indexOf(head, from + 1)
  ) {
    const open = SHEET.indexOf('{', from)
    let depth = 0
    let end = open
    for (let i = open; i < SHEET.length; i++) {
      if (SHEET[i] === '{') depth++
      else if (SHEET[i] === '}' && --depth === 0) {
        end = i
        break
      }
    }
    if (at > open && at < end) return true
  }
  return false
}

/** The winner of a property among the matching parts: highest specificity, then the later rule. */
function winning(hits: ReturnType<typeof rulesMatching>, name: string) {
  const declaring = hits
    .filter((h) => decl(h.rule.body, name) !== '')
    .sort((a, b) => a.spec - b.spec || a.rule.at - b.rule.at)
  return declaring[declaring.length - 1]
}

test('103.2: the rules that style the rendered textarea cap its height at eight rows, scroll inside, wrap any character and have no handle', async () => {
  await page()
  const all = rulesMatching(field())
    .map((h) => h.rule.body)
    .join(' ; ')
  expect(all, 'a max-height (eight rows)').toMatch(/max-height\s*:/)
  expect(all, 'scrolls inside itself').toMatch(/overflow-y\s*:\s*auto/)
  expect(all, 'wraps a path with no break point').toMatch(
    /overflow-wrap\s*:\s*anywhere/,
  )
  expect(all, 'no manual resize handle').toMatch(/resize\s*:\s*none/)
})

test('103.2: the growth is a rule of the rendered textarea that sets field-sizing: content, with the eight-row cap in that rule', async () => {
  await page()
  const grows = rulesMatching(field()).find(
    (h) => decl(h.rule.body, 'field-sizing') === 'content',
  )
  expect(
    grows,
    'a rule of the textarea sets field-sizing: content',
  ).toBeDefined()
  expect(
    decl(grows!.rule.body, 'max-height'),
    'the eight-row cap, in the same rule',
  ).toBe('8lh')
})

test('103.2: the face of the rendered textarea is the mono face: the winning font-family is var(--mono)', async () => {
  await page()
  const winner =
    winning(rulesMatching(field()), 'font-family') ??
    winning(rulesMatching(field()), 'font')
  expect(winner, 'a rule of the textarea sets its font').toBeDefined()
  const family =
    decl(winner!.rule.body, 'font-family') || decl(winner!.rule.body, 'font')
  expect(family, `winner ${winner!.part}`).toContain('var(--mono)')
})

test('103.2: a padding rule of the rendered textarea gives it the card padding (not the calc of the input)', async () => {
  await page()
  const winner =
    winning(rulesMatching(field()), 'padding-top') ??
    winning(rulesMatching(field()), 'padding')
  expect(winner, 'a padding rule of the textarea').toBeDefined()
  const top =
    decl(winner!.rule.body, 'padding-top') || decl(winner!.rule.body, 'padding')
  expect(top, `the padding that wins (${winner!.part})`).not.toBe(
    'calc((2.5rem - 1lh) / 2)',
  )
})

test('103.6 (112 SA112.10): no rule of the textarea row sets flex-wrap: nowrap at any width, and one wraps it', async () => {
  await page()
  const row = field().parentElement!
  const hits = rulesMatching(row)
  expect(
    hits.filter((h) => decl(h.rule.body, 'flex-wrap') === 'nowrap'),
    'no nowrap rule for the row',
  ).toEqual([])
  expect(
    hits.find(
      (h) =>
        decl(h.rule.body, 'flex-wrap') === 'wrap' &&
        !inMedia(h.rule.at, '(max-width: 45em)'),
    ),
    'a base (not media-scoped) wrapping rule for the row',
  ).toBeDefined()
})

// ── 103.4 and 103.5: the saved text, the marks in order, the hint ──────────

test('103.4: the hint, the error and the changed mark are named in that order by their ids', async () => {
  const { main } = await page(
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
  await waitFor(() => expect(field().getAttribute('aria-invalid')).toBe('true'))
  const ids = describedIds(field())
  const hint = ids.findIndex((id) => id.endsWith('-hint'))
  const error = ids.findIndex((id) => id.endsWith('-error'))
  const changed = ids.findIndex((id) => id.endsWith('-changed'))
  expect(hint, 'the hint is described by').toBeGreaterThan(-1)
  expect(error, 'the error is described by').toBeGreaterThan(hint)
  expect(changed, 'the changed mark is described by').toBeGreaterThan(error)
})

test('103.5: the hint is the short text, always shown, named by the textarea', async () => {
  await page()
  const hint = Array.from(body().querySelectorAll('p.muted')).find(
    (p) => p.textContent === HINT,
  )
  expect(hint, 'the new hint is a muted paragraph of the card').toBeDefined()
  expect(describedIds(field())).toContain(hint!.id)
  expect(body().textContent, 'the old hint is gone').not.toContain(
    'The paths are not checked here.',
  )
})

// ── 103.7: the dialog, every .gguf of the folder, no Show-every checkbox ────

test('103.7: Browse opens the dialog titled "Choose a per-layer table file" with every .gguf row of the folder', async () => {
  await page()
  const d = await openBrowse()
  await waitFor(() =>
    expect(within(d).queryAllByRole('radio')).toHaveLength(MODEL_FILES.length),
  )
  const names = within(d)
    .queryAllByRole('radio')
    .map((r) => (r as HTMLInputElement).labels?.[0]?.textContent?.trim() ?? '')
    .join('|')
  expect(names, 'the projector row is offered too').toContain('mmproj')
})

test('103.7: the dialog has no "Show every .gguf file" checkbox and Choose is off until a file is picked', async () => {
  await page()
  const d = await openBrowse()
  expect(
    within(d).queryByRole('checkbox', { name: 'Show every .gguf file' }),
    'no Show-every checkbox',
  ).toBeNull()
  expect(
    within(d)
      .getByRole('button', { name: 'Choose' })
      .getAttribute('aria-disabled'),
    'Choose off',
  ).toBe('true')
})

// ── 103.8: Choose appends one path ─────────────────────────────────────────

test('103.8: Choose on a blank field sets it to the one picked path and gives the focus back to Browse', async () => {
  await page()
  const d = await openBrowse()
  pickOther(d)
  choose(d)
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: DIALOG })).toBeNull(),
  )
  expect(field().value).toBe(OTHER)
  expect(document.activeElement).toBe(browseButton())
})

test('103.8: Choose on a held list appends the path after a comma, with no space', async () => {
  await page({ ple: ` ${AUX} ` })
  const d = await openBrowse()
  pickOther(d)
  choose(d)
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: DIALOG })).toBeNull(),
  )
  expect(field().value, 'the list, a comma, the path').toBe(`${AUX},${OTHER}`)
})

test('103.8: the picked path is announced in the status line under the hint, and the changed mark follows', async () => {
  await page({ ple: AUX })
  const d = await openBrowse()
  pickOther(d)
  choose(d)
  await waitFor(() => expect(statusLines()).toContain(`${OTHER_NAME} picked.`))
  const status = Array.from(
    body().querySelectorAll<HTMLElement>('[role="status"]'),
  ).find((s) => s.textContent === `${OTHER_NAME} picked.`)!
  const hint = Array.from(body().querySelectorAll('p.muted')).find(
    (p) => p.textContent === HINT,
  )!
  expect(
    hint.compareDocumentPosition(status) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the status line is under the hint',
  ).toBeTruthy()
  expect(changedMark(), 'the changed mark').not.toBeNull()
})
