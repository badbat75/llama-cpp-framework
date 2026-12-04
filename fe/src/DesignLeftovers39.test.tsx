// Brief 39 (fe/briefs/39-design-leftovers.md), slice DL1: the design leftovers
// of 38F and NS3b. "39 DL1.n" is the brief's criterion n. jsdom pins DL1.1,
// DL1.2 and DL1.7, and the stylesheet text that decisions 2, 4 and 5 fix;
// the geometry of DL1.3 to DL1.6 and DL1.8 is the UX check's (fe/ux, the
// coder's). The new texts are the brief's section 2 English, written as
// literals (a pin read through the strings file would be a tautology).
//
// Amended elsewhere by this slice: FilePickers38F.test.tsx (the Browse names,
// the combobox names, 38 F.10), HearthAssets.test.tsx H11a.7 (the projector
// combobox's name), ChangedMarks17eE2.test.tsx 17 U17e.13 (the mark on the
// div.source-picker), Reflow.test.ts 10 R1.8 (source-picker joins the
// classes) and the EN copy in test/bff.ts.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
import {
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  en,
  fakeBff,
  modelProfileDoc,
  navigate,
  reply,
  settingsWith,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`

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

// ── Helpers ─────────────────────────────────────────────────────────────

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** The model profile page, the Assets card open on arrival. */
async function page() {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelFiles: MODEL_FILES,
    modelProfile: () =>
      reply(200, modelProfileDoc({ model: LISTED }, { revision: 'r1' })),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  await waitFor(() =>
    expect(bff.to('GET', '/api/node/model-files')).toHaveLength(1),
  )
  await flush()
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The radio fieldset named by its legend. */
const group = (legend: string) =>
  within(body()).getByRole('group', { name: legend })
const radio = (legend: string, text: string) =>
  within(group(legend)).getByRole('radio', { name: text }) as HTMLInputElement

const MAIN = 'Model'
const MM = 'MMProj'
const DRAFT = 'Draft model'

/** The text a sighted user reads: the label without its visually hidden spans. */
function visibleText(el: Element): string {
  const copy = el.cloneNode(true) as Element
  copy.querySelectorAll('.visually-hidden').forEach((n) => n.remove())
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The name a control gets from its label(s), aria-hidden parts skipped. */
function labelName(el: HTMLElement): string {
  const label = el.getAttribute('aria-label')
  if (label !== null) return label.replace(/\s+/g, ' ').trim()
  const fromIds = (el.getAttribute('aria-labelledby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id))
  const sources: Element[] =
    fromIds.length > 0
      ? fromIds.filter((n): n is HTMLElement => n !== null)
      : [...((el as HTMLInputElement).labels ?? [])]
  return sources
    .map((s) => {
      const copy = s.cloneNode(true) as Element
      copy.querySelectorAll('[aria-hidden="true"]').forEach((n) => n.remove())
      return copy.textContent ?? ''
    })
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The picker box holding the radio fieldset of `legend`. */
const pickerOf = (legend: string) => group(legend).parentElement as HTMLElement

// ── 39 DL1.1: the labels ────────────────────────────────────────────────

test('39 DL1.1: the projector combobox is named MMProj file and its label reads MMProj file', async () => {
  await page()
  press(radio(MM, 'A projector file'))
  const box = within(body()).getByRole('combobox', { name: 'MMProj file' })
  const label = (box as HTMLInputElement).labels?.[0]
  expect(label, 'the combobox has a label').toBeTruthy()
  expect(visibleText(label!)).toBe('MMProj file')
})

test('39 DL1.1: the draft combobox is named Draft model file, its label showing Model file in an aria-hidden span beside the visually hidden full name', async () => {
  await page()
  press(radio(DRAFT, 'A model file'))
  const box = within(body()).getByRole('combobox', {
    name: 'Draft model file',
  }) as HTMLInputElement
  const label = box.labels?.[0]
  expect(label, 'the combobox has a label').toBeTruthy()
  expect(visibleText(label!), 'the visible words').toBe('Model file')
  expect(
    label!.querySelector('[aria-hidden="true"]')?.textContent?.trim(),
    'the visible words are aria-hidden',
  ).toBe('Model file')
  expect(
    label!.querySelector('.visually-hidden')?.textContent?.trim(),
    'the full name is visually hidden in the same label',
  ).toBe('Draft model file')
})

test('39 DL1.1: the draft repo field is named Draft model Hugging Face repo, its label showing Hugging Face repo', async () => {
  await page()
  press(radio(DRAFT, 'A Hugging Face repo'))
  const field = within(body()).getByRole('textbox', {
    name: 'Draft model Hugging Face repo',
  }) as HTMLInputElement
  const label = field.labels?.[0]
  expect(label, 'the field has a label').toBeTruthy()
  expect(visibleText(label!), 'the visible words').toBe('Hugging Face repo')
  expect(
    label!.querySelector('[aria-hidden="true"]')?.textContent?.trim(),
    'the visible words are aria-hidden',
  ).toBe('Hugging Face repo')
  expect(
    label!.querySelector('.visually-hidden')?.textContent?.trim(),
    'the full name is visually hidden in the same label',
  ).toBe('Draft model Hugging Face repo')
  expect(
    within(body()).getByRole('button', {
      name: 'Search Hugging Face for Draft model Hugging Face repo',
    }),
    'the Search name is kept',
  ).toBeTruthy()
})

test('39 DL1.1: the legends stay Model, MMProj and Draft model, and no two textboxes or comboboxes of the Assets card share a name, in either draft source', async () => {
  // The Assets card only: the N-gram fields of the Speculative card already
  // share names (Lookup n-gram, Draft m-gram), outside this slice.
  await page()
  for (const legend of [MAIN, MM, DRAFT])
    expect(group(legend).querySelector('legend')?.textContent?.trim()).toBe(
      legend,
    )
  press(radio(MM, 'A projector file'))
  for (const draftSource of ['A model file', 'A Hugging Face repo']) {
    press(radio(DRAFT, draftSource))
    const controls = [
      ...within(body()).queryAllByRole('textbox'),
      ...within(body()).queryAllByRole('combobox'),
    ]
    expect(controls.length, `controls (${draftSource})`).toBeGreaterThan(0)
    const names = controls.map(labelName)
    const twice = names.filter((n, i) => names.indexOf(n) !== i)
    expect(twice, `names used twice (${draftSource})`).toEqual([])
  }
})

// ── 39 DL1.2: one box per picker, the mark on it ────────────────────────

test('39 DL1.2: each of the three radio fieldsets has a parent div.source-picker of its own', async () => {
  await page()
  const boxes = [MAIN, MM, DRAFT].map(pickerOf)
  for (const [i, box] of boxes.entries()) {
    expect(box.tagName, `${[MAIN, MM, DRAFT][i]}'s parent`).toBe('DIV')
    expect(box.classList.contains('source-picker')).toBe(true)
    expect(
      box.querySelectorAll('fieldset input[type="radio"]').length > 0,
    ).toBe(true)
  }
  expect(new Set(boxes).size, 'three boxes').toBe(3)
})

test('39 DL1.2: the model picker box holds its combobox, Browse, its repo field, Show quants, Search and its own status line', async () => {
  await page()
  const box = pickerOf(MAIN)
  expect(box.classList.contains('source-picker'), 'one box').toBe(true)
  const w = within(box)
  w.getByRole('combobox', { name: 'Model file' })
  w.getByRole('button', { name: 'Browse files for Model file' })
  expect(box.querySelector(':scope > p[role="status"]')).not.toBeNull()
  press(radio(MAIN, 'A Hugging Face repo'))
  w.getByRole('textbox', { name: 'Hugging Face repo' })
  w.getByRole('button', { name: en('hf-show-quants') })
  w.getByRole('button', { name: /^Search Hugging Face/ })
})

// Amended by 40 F.8 (brief 40, 19c-Fa): the mmproj-from-repo note leaves the
// projector box; with a Hugging Face model the box offers From the model's repo.
test("39 DL1.2 (40 F.8): the projector box holds its combobox, Browse, its status line and, with a Hugging Face model, From the model's repo and no mmproj-from-repo note", async () => {
  await page()
  press(radio(MM, 'A projector file'))
  const box = pickerOf(MM)
  within(box).getByRole('combobox', { name: 'MMProj file' })
  within(box).getByRole('button', { name: 'Browse files for MMProj file' })
  expect(box.querySelector(':scope > p[role="status"]')).not.toBeNull()
  press(radio(MAIN, 'A Hugging Face repo'))
  radio(MM, "From the model's repo")
  expect(box.textContent).not.toContain(
    "With a Hugging Face model, llama.cpp downloads the repo's projector by itself",
  )
})

test('39 DL1.2: the draft box holds its combobox and Browse, its repo field, Show quants, Search and its status line', async () => {
  await page()
  const box = pickerOf(DRAFT)
  const w = within(box)
  press(radio(DRAFT, 'A model file'))
  w.getByRole('combobox', { name: 'Draft model file' })
  w.getByRole('button', { name: 'Browse files for Draft model file' })
  press(radio(DRAFT, 'A Hugging Face repo'))
  fireEvent.change(
    w.getByRole('textbox', { name: 'Draft model Hugging Face repo' }),
    { target: { value: HF_REPO } },
  )
  w.getByRole('button', { name: en('hf-show-quants') })
  w.getByRole('button', {
    name: 'Search Hugging Face for Draft model Hugging Face repo',
  })
  expect(box.querySelector(':scope > p[role="status"]')).not.toBeNull()
})

test('39 DL1.2: unchanged, no picker box and no radio fieldset is marked', async () => {
  await page()
  for (const legend of [MAIN, MM, DRAFT]) {
    expect(pickerOf(legend).classList.contains('source-picker')).toBe(true)
    expect(pickerOf(legend).classList.contains('changed'), legend).toBe(false)
    expect(group(legend).classList.contains('changed'), legend).toBe(false)
  }
})

test.each([
  { legend: MM, choice: 'A projector file' },
  { legend: DRAFT, choice: 'A Hugging Face repo' },
])(
  '39 DL1.2: $legend changed marks its div.source-picker alone, not the fieldset, whose description still ends with the changed text; the closed card reads Assets 1 changed',
  async ({ legend, choice }) => {
    const { main } = await page()
    press(radio(legend, choice))
    const box = pickerOf(legend)
    expect(box.classList.contains('source-picker')).toBe(true)
    expect(box.classList.contains('changed'), 'the box is marked').toBe(true)
    expect(
      group(legend).classList.contains('changed'),
      'not the fieldset',
    ).toBe(false)
    const ids = (group(legend).getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter(Boolean)
    expect(
      document.getElementById(ids.at(-1) ?? '')?.textContent,
      'the last description',
    ).toBe(en('field-changed'))
    for (const other of [MAIN, MM, DRAFT].filter((l) => l !== legend))
      expect(pickerOf(other).classList.contains('changed'), other).toBe(false)
    const title = en('model-profile-assets')
    const toggle = within(
      within(main).getByRole('heading', { level: 3, name: title }),
    ).getByRole('button', { name: title })
    fireEvent.click(toggle)
    expect(
      within(main).getByRole('heading', {
        level: 3,
        name: `${title} ${en('card-changed', '1')}`,
      }),
    ).toBeTruthy()
  },
)

// ── 39 DL1.7: the refused folder's text ─────────────────────────────────

test('39 DL1.7: the System page Notice of a refused folder reads the new text with the folder filled in, and shows no ;', async () => {
  startAt('#/')
  fakeBff({
    settings: () =>
      reply(
        200,
        settingsWith({
          'node.models-dir': {
            value: 'models',
            effective: '/var/lib/private-ai/models',
            reason: { key: 'node-models-dir-refused', args: ['models'] },
          },
        }),
      ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/system')
  const main = screen.getByRole('main')
  const notice = await waitFor(() => {
    const n = main.querySelector('.notice')
    expect(n).not.toBeNull()
    return n!
  })
  expect(notice.textContent?.replace(/\s+/g, ' ').trim()).toBe(
    'ModelsDir in the [Node] section of manager.ini reads "models", which is not an absolute path or contains a semicolon, so the instances use the default models folder. Write an absolute path without a semicolon.',
  )
  expect(notice.textContent, 'no bare ;').not.toContain(';')
})

// ── The stylesheet text the brief's decisions fix ───────────────────────

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { sel: string; body: string; media: string }

/** Every style rule, top level or one at-rule deep, with its at-rule prelude. */
function rules(): Rule[] {
  const out: Rule[] = []
  let i = 0
  while (i < CSS.length) {
    const open = CSS.indexOf('{', i)
    if (open < 0) break
    const head = CSS.slice(i, open).trim().replace(/\s+/g, ' ')
    if (head.startsWith('@')) {
      let depth = 1
      let j = open + 1
      while (j < CSS.length && depth > 0) {
        if (CSS[j] === '{') depth++
        else if (CSS[j] === '}') depth--
        j++
      }
      const inner = CSS.slice(open + 1, j - 1)
      for (const m of inner.matchAll(/([^{}]+)\{([^{}]*)\}/g))
        out.push({
          sel: m[1]!.trim().replace(/\s+/g, ' '),
          body: m[2]!,
          media: head,
        })
      i = j
    } else {
      const close = CSS.indexOf('}', open)
      out.push({ sel: head, body: CSS.slice(open + 1, close), media: '' })
      i = close + 1
    }
  }
  return out
}

const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const k = d.indexOf(':')
    if (k >= 0 && d.slice(0, k).trim() === name)
      val = d
        .slice(k + 1)
        .trim()
        .replace(/\s+/g, ' ')
  }
  return val
}

const parts = (r: Rule) => r.sel.split(',').map((p) => p.trim())
const compact = (v: string) => v.replace(/\s+/g, '')

test('39 DL1.3 (decision 2): .source-picker.changed is position: relative, and its ::before draws the bar as a border in --accent, out of the flow', () => {
  const all = rules().filter((r) => r.media === '')
  const anchor = all.filter((r) =>
    parts(r).some((p) => /(^|\s)\.source-picker\.changed$/.test(p)),
  )
  expect(
    anchor.some((r) => prop(r.body, 'position') === 'relative'),
    'a .source-picker.changed rule sets position: relative',
  ).toBe(true)
  const bar = all.filter((r) =>
    parts(r).some((p) => /(^|\s)\.source-picker\.changed::before$/.test(p)),
  )
  expect(bar.length, 'a .source-picker.changed::before rule').toBeGreaterThan(0)
  const decl = (name: string) =>
    bar.map((r) => prop(r.body, name)).find((v) => v !== '') ?? ''
  expect(decl('position')).toBe('absolute')
  expect(decl('border-inline-start')).toMatch(/var\(--accent\)/)
  expect(compact(decl('inset-inline-start'))).toBe('calc(-1*var(--space-3))')
})

test('39 DL1.5 (decision 4): from 45em, the radio row of a fieldset inside .source-picker takes block padding of (--control-h minus one body line) / 2', () => {
  const want = compact(
    'calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)',
  )
  const hits = rules().filter(
    (r) =>
      /min-width:\s*45em/.test(r.media) &&
      parts(r).some(
        (p) => /\.source-picker\b/.test(p) && /\.field-control\b/.test(p),
      ) &&
      (compact(prop(r.body, 'padding-block')) === want ||
        (compact(prop(r.body, 'padding-top')) === want &&
          compact(prop(r.body, 'padding-bottom')) === want)),
  )
  expect(
    hits.map((r) => r.sel),
    'a 45em rule scoped to .source-picker with that padding',
  ).not.toEqual([])
})

test('39 DL1.6 (decision 5): the Hugging Face button row of the field after-block takes margin-top: var(--space-1)', () => {
  const hits = rules().filter(
    (r) =>
      parts(r).some((p) => /\.field > div > \.field-control\b/.test(p)) &&
      (prop(r.body, 'margin-top') === 'var(--space-1)' ||
        prop(r.body, 'margin-block-start') === 'var(--space-1)'),
  )
  expect(
    hits.map((r) => r.sel),
    'a rule for the after-block .field-control with margin-top: var(--space-1)',
  ).not.toEqual([])
})
