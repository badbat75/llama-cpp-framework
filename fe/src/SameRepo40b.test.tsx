// Brief 40 (fe/briefs/40-same-repo-assets.md), slice 19c-Fb: the draft model
// from the main model's own repo, its texts and the clash lines of the three
// pickers. "40 F.n" is the brief's criterion n; this file pins F.9 to F.15 and
// the Fa advice that is testable here (the draft's loading and failed-read
// lines, the typed repo's show-quants line). F.16 is the UX check's (the
// stacking, the 320 px reflow, axe): jsdom draws no boxes, so it is not pinned.
//
// The texts are the brief's section 3 English as literals, and `en()` reads
// the EN mirror in test/bff.ts, which carries the new keys. F.15 reads
// strings/en_US.json itself.
//
// Assumptions (named in the report): the draft's Repo file list is the
// fieldset named `Draft model Repo file`; a draft radio is found in the group
// `Draft model`; a list row by the start of its label (`MTP drafter: <file>`,
// `Model: <file>`), its default mark at the end; the picker's box is the
// nearest `.source-picker`; a clash line is described by its radio fieldset
// (projector, draft) or by the repo field (main model), as F.13 words it; a
// 409 answers `model-profile-changed-elsewhere` and the page reads the profile
// again once (41 F1.1).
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
import { fileSize } from './ModelSource.tsx'
import strings from './strings/en_US.json'
import {
  HF_DRAFTERS,
  HF_FILES,
  HF_REPO,
  HF_PROJECTORS,
  MODELS_DIR,
  MODEL_FILES,
  deferred,
  en,
  fakeBff,
  hfFilesBody,
  modelProfileDoc,
  queryText,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type HfDrafterRow,
  type HfFileRow,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const MM_LOCAL = `${MODELS_DIR}/Qwen3-27B-Q8_0-mmproj-BF16.gguf`
const F16_URL = `https://huggingface.co/${HF_REPO}/resolve/main/mmproj-F16.gguf`
const HF_VALUE = `${HF_REPO}:Q4_K_M`
const FRESH_REPO = `${HF_REPO}:Q2_K`
const OTHER = 'other-org/Other-GGUF'
const OTHER_VALUE = `${OTHER}:Q8_0`
const MAIN = 'gemma-3-1b-it-Q4_K_M.gguf'
const Q2 = 'gemma-3-1b-it-Q2_K.gguf'
const DRAFTER = 'gemma-3-1b-it-mtp-draft.gguf'
const DFLASH: HfDrafterRow = {
  file: 'gemma-3-1b-it-dflash-draft.gguf',
  kind: 'dflash',
  specType: 'draft-dflash',
  shards: 1,
  size: 250_000_000,
  sha256: 'a'.repeat(40),
}
const T = {
  none: 'None',
  file: 'A model file',
  hf: 'A Hugging Face repo',
  mmFile: 'A projector file',
  fromRepo: "From the model's repo",
  changed: 'Changed, not saved.',
}

/** The main model's quant rows of the listing (the default, Q4_K_M, pairs the drafter). */
const WITH_DRAFTER: HfFileRow[] = HF_FILES.map((r) =>
  r.tag === 'Q4_K_M'
    ? {
        ...r,
        sidecars: {
          mmproj: 'mmproj-F16.gguf',
          drafter: { kind: 'mtp', file: DRAFTER },
        },
      }
    : r,
)
/** The same quants of another repo: each row's value names OTHER (a fixture must name its repo). */
const OTHER_ROWS: HfFileRow[] = HF_FILES.map((r) => ({
  ...r,
  value: { ...r.value, 'hf-repo': `${OTHER}:${r.tag}` },
}))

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

/** The page of a profile with `values` (default: a file main model), the Assets card open on arrival. */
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
        modelProfileDoc({ model: LISTED, ...values }, { revision: 'r1' }),
      ),
    ...options,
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

/** The page with a repo main model (`hf-repo` tag kept, no file). */
const repo = (values: Record<string, string> = {}, options: BffOptions = {}) =>
  page({ model: '', 'hf-repo': HF_VALUE, ...values }, options)

/** The listing answer: `rows` and `extra` replace the default members. */
const listing = (
  rows: HfFileRow[] = WITH_DRAFTER,
  extra: Record<string, unknown> = {},
): BffOptions => ({ hfFiles: () => reply(200, hfFilesBody(rows, extra)) })

/** GET answers in order, the last one repeated (41 F1.1's helper). */
function reads(...answers: Array<() => Response | Promise<Response>>) {
  let n = 0
  return () => {
    const answer = answers[Math.min(n, answers.length - 1)]!
    n += 1
    return answer()
  }
}

/** A first save that answers 409, then the fresh read holding `fresh`; the second save is saved. */
const conflict = (fresh: Record<string, string>): BffOptions => ({
  modelProfile: reads(
    () =>
      reply(
        200,
        modelProfileDoc(
          { model: '', 'hf-repo': HF_VALUE, 'spec-type': '' },
          { revision: 'r1' },
        ),
      ),
    () =>
      reply(
        200,
        modelProfileDoc(
          { model: '', 'hf-repo': HF_VALUE, 'spec-type': '', ...fresh },
          { revision: 'r2' },
        ),
      ),
  ),
  modelProfileSave: reads(
    () => reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    () => reply(200, { revision: 'r3', running: [] }),
  ),
})

const body = () => document.getElementById('model-profile-assets-body')!
const hfReads = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/files?'))
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const repoBoxOf = () =>
  within(body()).getByRole('textbox', {
    name: en('model-profile-hf-repo'),
  }) as HTMLInputElement
const labelOf = (r: HTMLInputElement) =>
  r.labels?.[0]?.textContent?.trim() ?? ''
/** A label without its size and marks: the row's name. */
const rowName = (label: string) => label.split(', ')[0]!

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The values the n-th PUT sent (from 1). */
function sentN(bff: Bff, n: number): Record<string, unknown> {
  expect(puts(bff).length, `save ${n} sent`).toBeGreaterThanOrEqual(n)
  return (puts(bff)[n - 1]!.body as { values: Record<string, unknown> }).values
}

/** The values the one PUT sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return sentN(bff, 1)
}

/** The projector's radio group, by its legend. */
const group = (name: string) => within(body()).getByRole('group', { name })
const groupNamed = (name: string) =>
  within(body()).queryByRole('group', { name })
const mm = (text: string) =>
  within(group('MMProj')).getByRole('radio', { name: text }) as HTMLInputElement
const row = (file: string) =>
  within(group('MMProj Repo file'))
    .getAllByRole('radio')
    .find((r) => labelOf(r as HTMLInputElement).startsWith(file)) as
    HTMLInputElement | undefined

/** The draft picker's box, its source radios and its Repo file list. */
const draftBox = () =>
  group('Draft model').closest('.source-picker') as HTMLElement
const draftRadios = () =>
  within(group('Draft model')).getAllByRole('radio') as HTMLInputElement[]
const draftRadio = (text: string) =>
  within(group('Draft model')).getByRole('radio', {
    name: text,
  }) as HTMLInputElement
/** The draft's Repo file list; the test fails while it is not on the page. */
function draftList(): HTMLElement {
  const el = within(body()).queryByRole('group', {
    name: 'Draft model Repo file',
  })
  expect(el, 'the draft Repo file list').not.toBeNull()
  return el as HTMLElement
}
const draftRows = () =>
  within(draftList()).getAllByRole('radio') as HTMLInputElement[]
const checkedNames = (rs: HTMLInputElement[]) =>
  rs.filter((r) => r.checked).map((r) => rowName(labelOf(r)))

/** The draft row whose label starts with `prefix`, once it is listed. */
async function draftRowOf(prefix: string): Promise<HTMLInputElement> {
  return waitFor(() => {
    const el = draftRows().find((r) => labelOf(r).startsWith(prefix))
    expect(el, `a draft row ${prefix}`).toBeDefined()
    return el!
  })
}
async function pickDraftRow(prefix: string): Promise<HTMLInputElement> {
  const el = await draftRowOf(prefix)
  press(el)
  return el
}

const drafterName = (file: string) => `MTP drafter: ${file}`
/** A model row's label: the tag alone (42 DR.1), the file only on a shared tag. */
const model = (tag: string) => en('draft-repo-model-row', tag)
const drafterLabel = (file: string, size: number) =>
  `${en('draft-repo-drafter-row', 'MTP', file)}, ${fileSize(size)}`

/** The sentence a clash line holds, once it is on the page. */
async function clashLine(sentence: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = queryText(document.body, sentence)
    expect(el, `the clash line: ${sentence}`).not.toBeNull()
    return el!
  })
}

/** Opens every collapsed card of the page, as a visitor does to reach its fields. */
function openCards(main: HTMLElement) {
  for (const b of main.querySelectorAll<HTMLElement>(
    '.card h3 button[aria-expanded="false"]',
  ))
    fireEvent.click(b)
}

const controlOf = (key: string): HTMLInputElement => {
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

// ── 40 F.9 ──────────────────────────────────────────────────────────────────

// AMENDED by 46.2 (19e-A): the list holds drafters only, so the seven-row
// list of 40 F.9 is one drafter row. Was: the drafter plus six model rows.
test("40 F.9: the draft's Repo file list shows the drafter alone, no model row (46.2)", async () => {
  await repo({}, listing())
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const labels = draftRows().map(labelOf)
  expect(labels, 'one row: the drafter').toEqual([
    `${drafterLabel(DRAFTER, 300_000_000)}, ${en('hf-quant-default')}`,
  ])
})

// AMENDED by 46.2 (19e-A): the main model's own row is no longer listed, so
// the disabled row and its reason go. Was: "the main row is listed disabled".
test("40 F.9: the main model's own row is not listed, so no row reads the main-model reason (46.2)", async () => {
  await repo({}, listing())
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  expect(
    draftRows().some((r) => labelOf(r).includes('the main model, not a draft')),
    'no main-model row',
  ).toBe(false)
  expect(
    draftRows().some((r) => labelOf(r).startsWith(model('Q4_K_M'))),
    'no Q4_K_M row',
  ).toBe(false)
})

test("40 F.9: From the model's repo checks the drafter the main row pairs", async () => {
  await repo({}, listing())
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(checkedNames(draftRows())).toEqual([drafterName(DRAFTER)]),
  )
})

test("40 F.9: From the model's repo checks nothing when the main row pairs no drafter", async () => {
  await repo({}, listing(HF_FILES))
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  expect(checkedNames(draftRows())).toEqual([])
})

// ── 40 F.10 ─────────────────────────────────────────────────────────────────

interface DraftCase {
  what: string
  values: Record<string, string>
  main: 'repo' | 'file'
  /** The radio of the draft group that is checked. */
  radio: string
  /** The name of the list row checked (repo main only), or none. */
  row?: string
  /** The line the draft box shows, when one is expected. */
  line?: string
  /** The draft repo field's value, for the Hugging Face choice. */
  hfText?: string
}

const DRAFT_CASES: DraftCase[] = [
  {
    what: 'a same-repo pair, with a tag held in hf-repo-draft and a model row',
    values: { 'hf-repo-draft': `${HF_REPO}:Q8_0`, 'model-draft': Q2 },
    main: 'repo',
    radio: T.fromRepo,
    row: model('Q2_K'),
  },
  {
    what: 'a same-repo pair with the drafter',
    values: { 'hf-repo-draft': HF_REPO, 'model-draft': DRAFTER },
    main: 'repo',
    radio: T.fromRepo,
    row: drafterName(DRAFTER),
  },
  {
    what: 'a same-repo hf-repo-draft alone',
    values: { 'hf-repo-draft': HF_REPO },
    main: 'repo',
    radio: T.fromRepo,
    line: en('draft-repo-unfiled'),
  },
  {
    what: 'another repo with a file',
    values: { 'hf-repo-draft': OTHER_VALUE, 'model-draft': Q2 },
    main: 'repo',
    radio: T.hf,
    line: en('draft-repo-file-kept', OTHER, Q2),
    hfText: OTHER_VALUE,
  },
  {
    what: 'another repo alone',
    values: { 'hf-repo-draft': OTHER_VALUE },
    main: 'repo',
    radio: T.hf,
    hfText: OTHER_VALUE,
  },
  {
    what: 'a model file alone',
    values: { 'model-draft': Q2 },
    main: 'repo',
    radio: T.file,
  },
  { what: 'nothing held', values: {}, main: 'repo', radio: T.none },
  {
    what: 'a same-repo pair under a file main model',
    values: { 'hf-repo-draft': HF_REPO, 'model-draft': Q2 },
    main: 'file',
    radio: T.hf,
    line: en('draft-repo-file-kept', HF_REPO, Q2),
    hfText: HF_REPO,
  },
]

for (const c of DRAFT_CASES) {
  test(`40 F.10: the draft with ${c.what} checks "${c.radio}"${c.row ? ' and its row' : ''}${c.line ? ', and says so' : ''}`, async () => {
    if (c.main === 'repo') await repo(c.values, listing())
    else await page(c.values)
    await waitFor(() =>
      expect(
        draftRadios()
          .filter((r) => r.checked)
          .map(labelOf),
      ).toEqual([c.radio]),
    )
    // The list is on the page only under From the model's repo (40 F.9).
    if (c.main === 'repo' && c.radio === T.fromRepo)
      await waitFor(() =>
        expect(checkedNames(draftRows())).toEqual(c.row ? [c.row] : []),
      )
    if (c.line !== undefined)
      await waitFor(() =>
        expect(queryText(draftBox(), c.line!), 'the line').not.toBeNull(),
      )
    if (c.hfText !== undefined)
      expect(
        (
          within(draftBox()).getByRole('textbox', {
            name: en('model-profile-draft-hf-repo'),
          }) as HTMLInputElement
        ).value,
      ).toBe(c.hfText)
  })
}

// ── 40 F.11 ─────────────────────────────────────────────────────────────────

test('40 F.11: a drafter picked from the list saves as draft-mtp from an empty spec-type, with its repo bare', async () => {
  const { bff, main } = await repo({ 'spec-type': '' }, listing())
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DRAFTER)
  expect(values['hf-repo-draft']).toBe(HF_REPO)
  expect(values['spec-type']).toBe('draft-mtp')
})

test('40 F.11: a DFlash drafter replaces draft-mtp and keeps the n-gram entry after it', async () => {
  const { bff, main } = await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp,ngram-mod',
    },
    listing(WITH_DRAFTER, { drafters: [...HF_DRAFTERS, DFLASH] }),
  )
  await pickDraftRow(`DFlash drafter: ${DFLASH.file}`)
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DFLASH.file)
  expect(values['spec-type']).toBe('draft-dflash,ngram-mod')
})

// AMENDED by 46.2 and 46.8 (19e-A): the list holds no model row, so no pick
// of the repo's models writes draft-simple; the drafter pick writes draft-mtp.
// Was: "a model row of the repo saves as draft-simple".
test('40 F.11: the drafter of the repo saves as draft-mtp, and no model row of the repo is offered to save as draft-simple (46.2, 46.8)', async () => {
  const { bff, main } = await repo({ 'spec-type': '' }, listing())
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['spec-type']).toBe('draft-mtp')
  expect(draftRows().some((r) => labelOf(r).startsWith(model('Q2_K')))).toBe(
    false,
  )
})

test('40 F.11: None on a held same-repo file sends spec-type without its draft entry, the n-gram entry kept', async () => {
  const { bff, main } = await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp,ngram-mod',
    },
    listing(),
  )
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['spec-type']).toBe('ngram-mod')
  for (const k of ['model-draft', 'hf-repo-draft'])
    expect([null, '', undefined], k).toContain(values[k])
})

test('40 F.11: None on a held same-repo file sends spec-type null when no entry is left', async () => {
  const { bff, main } = await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp',
    },
    listing(),
  )
  press(draftRadio(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect([null, ''], 'spec-type is empty').toContain(values['spec-type'])
})

test("40 F.11: a main repo changed while From the model's repo is checked marks the draft changed and saves the new hf-repo-draft", async () => {
  let n = 0
  const { bff, main } = await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp',
    },
    {
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody(WITH_DRAFTER))
          : reply(
              200,
              hfFilesBody(OTHER_ROWS, {
                repo: OTHER,
                projectors: HF_PROJECTORS,
                drafters: [{ ...HF_DRAFTERS[0]!, file: 'other-mtp.gguf' }],
              }),
            )
      },
    },
  )
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(hfReads(bff)).toHaveLength(2))
  await pickDraftRow(drafterName('other-mtp.gguf'))
  await waitFor(() =>
    expect(
      queryText(draftBox(), T.changed),
      'the draft marked changed',
    ).not.toBeNull(),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValues(bff)['hf-repo-draft']).toBe(OTHER)
})

test("40 F.11: Save with From the model's repo checked and nothing picked says field-error-pick-file in the draft box and sends nothing", async () => {
  const { bff, main } = await repo({}, listing(HF_FILES))
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('field-error-pick-file')),
      'the error',
    ).not.toBeNull(),
  )
  expect(puts(bff)).toHaveLength(0)
})

// ── 40 F.12 ─────────────────────────────────────────────────────────────────

const REFUSALS = [
  {
    what: 'a file the repo does not hold',
    key: 'model-profile-draft-not-in-repo',
    field: 'model-draft',
    args: [HF_REPO, DRAFTER],
    line: en('api-model-profile-draft-not-in-repo', HF_REPO, DRAFTER),
  },
  {
    what: 'the main model itself',
    key: 'model-profile-draft-is-model',
    field: 'model-draft',
    args: [MAIN],
    line: en('api-model-profile-draft-is-model', MAIN),
  },
  {
    what: 'a spec-type that does not name the drafter',
    key: 'model-profile-draft-spec-type',
    field: 'model-draft',
    args: ['', 'draft-mtp'],
    line: en('api-model-profile-draft-spec-type', '', 'draft-mtp'),
  },
  {
    what: 'a same-repo draft with no file',
    key: 'model-profile-draft-needs-file',
    field: 'hf-repo-draft',
    args: [HF_REPO],
    line: en('api-model-profile-draft-needs-file', HF_REPO),
  },
]

for (const r of REFUSALS) {
  test(`40 F.12: a 422 for ${r.what} reads under the draft's list, focus on the drafter refused, and the bar says save-refused`, async () => {
    const { main } = await repo(
      { 'spec-type': '' },
      {
        ...listing(),
        modelProfileSave: () =>
          reply(422, { key: r.key, args: r.args, field: r.field }),
      },
    )
    press(draftRadio(T.fromRepo))
    const target = await pickDraftRow(drafterName(DRAFTER))
    fireEvent.click(saveButton(main))
    await waitFor(() =>
      expect(
        queryText(draftBox(), r.line),
        'the line under the list',
      ).not.toBeNull(),
    )
    expect(document.activeElement, 'focus on the drafter refused').toBe(target)
    await waitFor(() =>
      expect(
        [...main.querySelectorAll('[role="alert"]')].some(
          (el) => el.textContent === en('save-refused', r.line),
        ),
      ).toBe(true),
    )
  })
}

test('40 F.12: the Drafter row of the Assets card shows the spec-type as edited: a drafter picked reads draft-mtp there', async () => {
  await repo({ 'spec-type': '' }, listing())
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  const dt = [...body().querySelectorAll('dt')].find(
    (d) => d.textContent === en('model-profile-drafter'),
  )
  expect(dt, 'the Drafter row').toBeDefined()
  expect(dt!.nextElementSibling?.textContent).toBe('draft-mtp')
})

// ── 40 F.13 ─────────────────────────────────────────────────────────────────

// Each clash: the user edits a picker, a 409 follows, and the read again holds
// a fresh value the edit clashes with. The page shows the fresh value in the line.

/** The draft: the user picks a drafter; the file holds a model row. */
async function draftClash() {
  const opened = await page(
    {},
    {
      ...conflict({ 'hf-repo-draft': HF_REPO, 'model-draft': Q2 }),
      ...listing(),
    },
  )
  openCards(opened.main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(opened.main))
  const sentence = en(
    'field-changed-elsewhere',
    `model-draft = ${Q2}, hf-repo-draft = ${HF_REPO}`,
  )
  await clashLine(sentence)
  return { ...opened, sentence }
}

/** The projector: the user picks a row; the file holds another URL. */
async function projectorClash() {
  const opened = await page(
    {},
    {
      ...conflict({ 'mmproj-url': HF_PROJECTORS[1]!.url }),
      ...listing(),
    },
  )
  openCards(opened.main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  press(row('mmproj-BF16.gguf')!)
  fireEvent.click(saveButton(opened.main))
  const sentence = en(
    'field-changed-elsewhere',
    `mmproj-url = ${HF_PROJECTORS[1]!.url}`,
  )
  await clashLine(sentence)
  return { ...opened, sentence }
}

/** The main picker's quant, once Show quants has listed it. */
async function pickQuant(quant: string) {
  const radio = await waitFor(() => {
    const el = within(group(en('hf-quant-legend')))
      .getAllByRole('radio')
      .find((r) => labelOf(r as HTMLInputElement).startsWith(quant))
    expect(el, `the ${quant} quant`).toBeDefined()
    return el as HTMLInputElement
  })
  press(radio)
}

/** The main model: the user types another repo; the file holds FRESH_REPO. */
async function mainClash() {
  const opened = await page(
    {},
    { ...conflict({ 'hf-repo': FRESH_REPO }), ...listing() },
  )
  openCards(opened.main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await pickQuant('Q8_0')
  fireEvent.click(saveButton(opened.main))
  const sentence = en('field-changed-elsewhere', `hf-repo = ${FRESH_REPO}`)
  await clashLine(sentence)
  return { ...opened, sentence }
}

test('40 F.13: a clash on the draft shows its key = value line in the draft radio fieldset, after Changed, not saved., with no error', async () => {
  const { sentence } = await draftClash()
  expect(
    described(group('Draft model')),
    'the line describes the picker',
  ).toContain(sentence)
  expect(described(group('Draft model')), 'after the changed mark').toContain(
    T.changed,
  )
  expect(
    draftBox().querySelectorAll('[aria-invalid="true"]'),
    'not an error',
  ).toHaveLength(0)
})

test('40 F.13: a clash on the projector shows its mmproj-url line in the MMProj radio fieldset', async () => {
  const { sentence } = await projectorClash()
  expect(described(group('MMProj')), 'the line describes the picker').toContain(
    sentence,
  )
})

test('40 F.13: a clash on the main Hugging Face repo shows its hf-repo line in the repo field', async () => {
  const { sentence } = await mainClash()
  expect(described(repoBoxOf()), 'the line describes the repo field').toContain(
    sentence,
  )
  expect(repoBoxOf().getAttribute('aria-invalid')).toBeNull()
})

// ── 40 F.14 ─────────────────────────────────────────────────────────────────

test('40 F.14: Use this value for Draft model resets the draft to the fresh keys: the line goes, the checked radio takes the focus, and the next Save sends no draft key and keeps the other edit', async () => {
  const { bff, main, sentence } = await draftClash()
  press(
    within(draftBox()).getByRole('button', {
      name: en('field-use-elsewhere-for', 'Draft model'),
    }),
  )
  expect(queryText(document.body, sentence), 'the line is gone').toBeNull()
  expect(document.activeElement, 'focus on the checked radio').toBe(
    draftRadio(T.fromRepo),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  const values = sentN(bff, 2)
  expect(values.temp, 'the other edit stays').toBe('0.5')
  for (const k of ['model-draft', 'hf-repo-draft', 'spec-type'])
    expect(k in values, `${k} is not sent: ${JSON.stringify(values)}`).toBe(
      false,
    )
})

test('40 F.14: Use this value for MMProj resets the projector to the fresh URL: the line goes, the checked radio takes the focus, and the next Save sends no projector key', async () => {
  const { bff, main, sentence } = await projectorClash()
  press(
    within(group('MMProj').closest('.source-picker') as HTMLElement).getByRole(
      'button',
      { name: en('field-use-elsewhere-for', 'MMProj') },
    ),
  )
  expect(queryText(document.body, sentence), 'the line is gone').toBeNull()
  expect(document.activeElement, 'focus on the checked radio').toBe(
    mm(T.fromRepo),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  const values = sentN(bff, 2)
  expect(values.temp, 'the other edit stays').toBe('0.5')
  for (const k of ['mmproj-url', 'mmproj', 'no-mmproj'])
    expect(k in values, `${k} is not sent: ${JSON.stringify(values)}`).toBe(
      false,
    )
})

test('40 F.14: Use this value for Hugging Face repo resets the repo field to the fresh value: the line goes, the field takes the focus, and the next Save sends no hf-repo', async () => {
  const { bff, main, sentence } = await mainClash()
  press(
    within(body()).getByRole('button', {
      name: en('field-use-elsewhere-for', en('model-profile-hf-repo')),
    }),
  )
  expect(queryText(document.body, sentence), 'the line is gone').toBeNull()
  expect(repoBoxOf().value, 'the fresh repo').toBe(FRESH_REPO)
  expect(document.activeElement, 'focus on the repo field').toBe(repoBoxOf())
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  const values = sentN(bff, 2)
  expect(values.temp, 'the other edit stays').toBe('0.5')
  expect('hf-repo' in values, 'hf-repo is not sent').toBe(false)
})

// ── 40 F.15 ─────────────────────────────────────────────────────────────────

test('40 F.15: en_US.json holds the texts of brief 40 section 3 that 19c-Fb adds or changes, and no longer mmproj-from-repo', () => {
  const file = strings as Record<string, string | undefined>
  const TEXTS: Record<string, string> = {
    'draft-repo-drafter-row': '{0} drafter: {1}',
    'draft-repo-model-row': 'Model: {0}',
    'draft-repo-unfiled':
      'Saved with no file, so llama.cpp could load the whole model again as the draft. Pick a file.',
    'draft-repo-file-kept':
      'Kept as saved: {1} of {0}. Show quants to pick a quant instead.',
    'api-model-profile-draft-not-in-repo':
      '{1} is not a file of {0}. Pick the draft model again from the list.',
    'api-model-profile-draft-is-model':
      '{0} is the main model itself, so it cannot be its own draft. Pick a drafter.',
    'api-model-profile-draft-spec-type':
      'The draft model picked runs as {1}, and spec-type does not name exactly that drafter. Pick the draft model again so this page writes it.',
    'api-model-profile-draft-needs-file':
      "A draft model from {0}, the model's own repo, must name a file, or llama.cpp could load the whole model again as the draft. Pick a file from the list.",
    'model-profile-assets-read-only':
      'The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the In use boxes under Speculative decoding.',
  }
  for (const [key, text] of Object.entries(TEXTS))
    expect(file[key], `strings/en_US.json ${key}`).toBe(text)
  // AMENDED by 46.11 (19e-A): draft-repo-main is retired (no user left).
  expect(file['draft-repo-main'], 'retired by 46.11').toBeUndefined()
  expect(file['mmproj-from-repo'], 'removed').toBeUndefined()
  expect(file['mmproj-from-repo-unnamed'], 'removed').toBeUndefined()
})

// ── Fa advice (designer, review of 19c-Fa) ──────────────────────────────────

test('40 F.6 (Fa advice): while the list reads, the draft box says the repo is being read, in its own status line', async () => {
  const gate = deferred()
  await repo({}, { hfFiles: () => gate.promise })
  press(draftRadio(T.fromRepo))
  const line = await waitFor(() => {
    const el = queryText(draftBox(), en('hf-quants-loading', HF_REPO))
    expect(el, 'the draft reading line').not.toBeNull()
    return el!
  })
  expect(line.closest('[role="status"]'), 'a polite status line').not.toBeNull()
  gate.resolve(reply(200, hfFilesBody()))
  await flush()
})

test('40 F.6 (Fa advice): a failed read shows its alert and Read again in the draft box too, and one Read again reads once for both', async () => {
  let n = 0
  const { bff } = await repo(
    {},
    {
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(504, { key: 'hf-unreachable', args: [] })
          : reply(200, hfFilesBody())
      },
    },
  )
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(
      queryText(
        draftBox(),
        en('repo-files-failed', HF_REPO, en('api-hf-unreachable')),
      ),
    ).not.toBeNull(),
  )
  press(within(draftBox()).getByRole('button', { name: en('read-again') }))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  await flush()
  expect(hfReads(bff), 'the first read and one Read again').toHaveLength(2)
})

test("40 F.2 (Fa advice): a repo typed in this edit shows the draft's show-quants line and no draft list, and the list follows Show quants", async () => {
  let n = 0
  const { bff } = await repo(
    {},
    {
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody())
          : reply(200, hfFilesBody(OTHER_ROWS, { repo: OTHER }))
      },
    },
  )
  press(draftRadio(T.fromRepo))
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('mmproj-repo-show-quants')),
      'the show-quants line in the draft box',
    ).not.toBeNull(),
  )
  expect(
    groupNamed('Draft model Repo file'),
    'no draft list before Show quants',
  ).toBeNull()
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  expect(hfReads(bff)).toHaveLength(2)
})

// ── Review round 3 (19c-Fb): the draft's live state and its saves ───────────

/** The group-off note of the Speculative card, shown only while no draft is set. */
const groupOff = () =>
  queryText(document.body, en('model-profile-draft-group-off'))

test('40 F.12 (review round 3): picking a drafter turns the Speculative draft group on before Save: its group-off note goes away', async () => {
  await repo({ 'spec-type': '' }, listing())
  expect(groupOff(), 'control: with no draft the note is shown').not.toBeNull()
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  const note = groupOff()
  expect(
    note === null || note.closest('[hidden]') !== null,
    'the draft group is on as edited: no note shown',
  ).toBe(true)
})

test("40 F.9 (review round 3): a saved mmproj file, then From the model's repo on the draft: after the read the paired drafter is checked, and Save sends it with its spec-type entry", async () => {
  const { bff, main } = await repo(
    { mmproj: MM_LOCAL, 'spec-type': '' },
    listing(),
  )
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(checkedNames(draftRows())).toEqual([drafterName(DRAFTER)]),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(DRAFTER)
  expect(values['hf-repo-draft'], 'the main repo, bare, never empty').toBe(
    HF_REPO,
  )
  expect(values['spec-type']).toBe('draft-mtp')
})

test('40 F.11 (review round 3): a saved same-repo draft, another main repo typed and Show quants without a draft pick: the other repo has no paired drafter, so Save is refused and the old hf-repo-draft is never sent', async () => {
  let n = 0
  const { bff, main } = await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': Q2,
      'spec-type': 'draft-simple',
    },
    {
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody(WITH_DRAFTER))
          : reply(200, hfFilesBody(OTHER_ROWS, { repo: OTHER }))
      },
    },
  )
  press(draftRadio(T.fromRepo))
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(hfReads(bff)).toHaveLength(2))
  await waitFor(() =>
    expect(
      queryText(draftBox(), T.changed),
      'the draft marked changed',
    ).not.toBeNull(),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      queryText(draftBox(), en('field-error-pick-file')),
      'the refusal',
    ).not.toBeNull(),
  )
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('40 F.11 (review round 3): a held spec-type of none, then a drafter picked: Save sends draft-mtp, never draft-mtp,none', async () => {
  const { bff, main } = await repo({ 'spec-type': 'none' }, listing())
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sentValues(bff)['spec-type']).toBe('draft-mtp')
})

// ── Designer review (19c-Fb round 5) ────────────────────────────────────────

test('40 F.10 (designer D1): a saved same-repo draft, the main model switched to a file in the same edit: the draft shows A Hugging Face repo with its kept line, no changed mark, and no Repo file list', async () => {
  await repo(
    {
      'hf-repo-draft': HF_REPO,
      'model-draft': DRAFTER,
      'spec-type': 'draft-mtp',
    },
    listing(),
  )
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  await waitFor(() =>
    expect(
      draftRadios()
        .filter((r) => r.checked)
        .map(labelOf),
    ).toEqual([T.hf]),
  )
  expect(
    queryText(draftBox(), en('draft-repo-file-kept', HF_REPO, DRAFTER)),
    'the kept line',
  ).not.toBeNull()
  expect(queryText(draftBox(), T.changed), 'no changed mark').toBeNull()
  expect(groupNamed('Draft model Repo file'), 'no stale list').toBeNull()
})

test("40 F.9 (designer D2): the projector on None and no read yet: choosing From the model's repo on the draft sends one read, and the paired MTP drafter is checked when it answers", async () => {
  const { bff } = await repo(
    { 'no-mmproj': 'true', 'spec-type': '' },
    listing(),
  )
  await flush()
  expect(hfReads(bff), 'no read before the draft asks').toHaveLength(0)
  press(draftRadio(T.fromRepo))
  await waitFor(() =>
    expect(checkedNames(draftRows())).toEqual([drafterName(DRAFTER)]),
  )
  await flush()
  expect(hfReads(bff), 'one read').toHaveLength(1)
})

test('40 F.13 (designer D3): after a 409 and the read again with the repo, projector and draft moved, the bar names the three pickers in page order, the Assets card is open, and focus goes to the repo field', async () => {
  const { main } = await page(
    {},
    {
      ...conflict({
        'hf-repo': FRESH_REPO,
        'mmproj-url': HF_PROJECTORS[1]!.url,
        'hf-repo-draft': HF_REPO,
        'model-draft': Q2,
        'spec-type': 'draft-simple',
      }),
      ...listing(),
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await pickQuant('Q8_0')
  press(row('mmproj-BF16.gguf')!)
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  const labels = ['Hugging Face repo', 'MMProj', 'Draft model']
  await waitFor(() =>
    expect(
      [...main.querySelectorAll('.save-bar [role="alert"]')].some(
        (el) => el.textContent === en('save-rebased-clash', labels.join(', ')),
      ),
      'the bar names the three pickers',
    ).toBe(true),
  )
  expect(body().closest('[hidden]'), 'the Assets card is open').toBeNull()
  expect(document.activeElement, 'focus on the repo field').toBe(repoBoxOf())
})

// AMENDED by 46.2 (19e-A): the main row and its muted reason are gone; the
// test now pins that no muted reason is listed. Was: the reason in a span.muted.
test('40 F.9 (designer D5): the draft list has no muted main-model reason, since the main row is not listed (46.2)', async () => {
  await repo({}, listing())
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const muted = [...draftList().querySelectorAll('span.muted')]
  expect(
    muted.some((s) =>
      (s.textContent ?? '').includes('the main model, not a draft'),
    ),
    'no main-model reason in a span.muted',
  ).toBe(false)
})

test("40 F.12 (designer D6): after a 409, the read again and Use this value on Draft model, the Drafter row shows the fresh spec-type's drafter, not the first read's", async () => {
  const { main } = await page(
    {},
    {
      ...conflict({
        'hf-repo-draft': HF_REPO,
        'model-draft': Q2,
        'spec-type': 'draft-simple',
      }),
      ...listing(),
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  press(draftRadio(T.fromRepo))
  await pickDraftRow(drafterName(DRAFTER))
  fireEvent.click(saveButton(main))
  await clashLine(
    en(
      'field-changed-elsewhere',
      `model-draft = ${Q2}, hf-repo-draft = ${HF_REPO}, spec-type = draft-simple`,
    ),
  )
  press(
    within(draftBox()).getByRole('button', {
      name: en('field-use-elsewhere-for', 'Draft model'),
    }),
  )
  const drafterDt = [...body().querySelectorAll('dt')].find(
    (d) => d.textContent === en('model-profile-drafter'),
  )
  expect(drafterDt!.nextElementSibling?.textContent).toBe('draft-simple')
})

// ── Reviewer round 6 (19c-Fb) ───────────────────────────────────────────────

test('40 F.13 (reviewer round 8): a 409 with a moved mmproj-url after the user picked a projector row, the re-read listing empty: the MMProj clash line and its Use this value stay in the MMProj picker', async () => {
  let n = 0
  const { main } = await repo(
    {},
    {
      ...conflict({ 'mmproj-url': F16_URL }),
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody())
          : reply(200, hfFilesBody(HF_FILES, { projectors: [] }))
      },
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  press(row('mmproj-BF16.gguf')!)
  fireEvent.click(saveButton(main))
  const sentence = en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`)
  await clashLine(sentence)
  expect(
    described(group('MMProj')),
    'the line describes the MMProj picker',
  ).toContain(sentence)
  expect(
    within(group('MMProj').closest('.source-picker') as HTMLElement).getByRole(
      'button',
      {
        name: en('field-use-elsewhere-for', 'MMProj'),
      },
    ),
    'Use this value for MMProj',
  ).toBeTruthy()
})
test('40 F.13 (reviewer round 8): a 409 with a moved mmproj-url after the user picked a projector row, the re-read of the repo failed: the MMProj clash line and its Use this value stay in the MMProj picker', async () => {
  let n = 0
  const { main } = await repo(
    {},
    {
      ...conflict({ 'mmproj-url': F16_URL }),
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody())
          : reply(504, { key: 'hf-unreachable', args: [] })
      },
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  press(row('mmproj-BF16.gguf')!)
  fireEvent.click(saveButton(main))
  const sentence = en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`)
  await clashLine(sentence)
  expect(
    described(group('MMProj')),
    'the line describes the MMProj picker',
  ).toContain(sentence)
  expect(
    within(group('MMProj').closest('.source-picker') as HTMLElement).getByRole(
      'button',
      {
        name: en('field-use-elsewhere-for', 'MMProj'),
      },
    ),
    'Use this value for MMProj',
  ).toBeTruthy()
})

test("40 F.13 (reviewer round 8, negative): an untouched projector on From the model's repo with nothing held: the user edits only a sampling value and another user sets mmproj-url; no MMProj clash line", async () => {
  const UNPAIRED: HfFileRow[] = HF_FILES.map((r) => ({
    ...r,
    sidecars: { mmproj: null, drafter: null },
  }))
  const doc = (values: Record<string, string>, revision: string) =>
    reply(
      200,
      modelProfileDoc(
        { model: '', 'hf-repo': HF_VALUE, 'spec-type': '', ...values },
        { revision },
      ),
    )
  const { bff, main } = await repo(
    {},
    {
      ...listing(UNPAIRED),
      modelProfile: reads(
        () => doc({}, 'r1'),
        () => doc({ 'mmproj-url': F16_URL }, 'r2'),
      ),
      modelProfileSave: reads(
        () => reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
        () => reply(200, { revision: 'r3', running: [] }),
      ),
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await flush()
  expect(
    queryText(
      document.body,
      en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`),
    ),
    'no MMProj clash line: the projector was not edited',
  ).toBeNull()
})
// ── Reviewer round 7 (19c-Fb) ───────────────────────────────────────────────

test('40 F.13 (reviewer round 7): a held mmproj-url not in the listing, the projector untouched; a 409 where another user changed mmproj-url: no clash line on MMProj, the fresh URL kept in the draft, and the next Save sends no mmproj-url', async () => {
  const URL_NOT_LISTED = `https://huggingface.co/${HF_REPO}/resolve/main/mmproj-other.gguf`
  const doc = (mmproj: string, revision: string) =>
    reply(
      200,
      modelProfileDoc(
        {
          model: '',
          'hf-repo': HF_VALUE,
          'mmproj-url': mmproj,
          'spec-type': '',
        },
        { revision },
      ),
    )
  const { bff, main } = await repo(
    {},
    {
      ...listing(),
      modelProfile: reads(
        () => doc(URL_NOT_LISTED, 'r1'),
        () => doc(F16_URL, 'r2'),
      ),
      modelProfileSave: reads(
        () => reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
        () => reply(200, { revision: 'r3', running: [] }),
      ),
    },
  )
  openCards(main)
  fireEvent.change(controlOf('temp'), { target: { value: '0.5' } })
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(row('mmproj-F16.gguf'), 'the fresh URL is listed').toBeDefined(),
  )
  expect(
    row('mmproj-F16.gguf')!.checked,
    'the fresh URL is kept in the draft: its row checked',
  ).toBe(true)
  expect(
    queryText(
      document.body,
      en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`),
    ),
    'no clash line on MMProj, the projector was not edited',
  ).toBeNull()
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  const values = sentN(bff, 2)
  expect(values.temp, 'the sampling edit is sent').toBe('0.5')
  expect('mmproj-url' in values, 'no mmproj-url is sent').toBe(false)
})

// ── Designer rerun (19c-Fb round 9) ─────────────────────────────────────────

// AMENDED by 46.2 (19e-A): no disabled main row, so no wrapper span holds its
// reason. Was: the disabled main row's label holds its text and reason in one span.
test('40 F.16 (designer round 9): no draft row is disabled, since the list holds no main-model row (46.2)', async () => {
  await repo({}, listing())
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  expect(draftRows().some((r) => r.disabled)).toBe(false)
})

test("40 F.13 (designer round 9): the MMProj clash line drawn in the radio group's control carries the after-radios class", async () => {
  const { sentence } = await projectorClash()
  expect(
    queryText(document.body, sentence)!.classList.contains('after-radios'),
  ).toBe(true)
})

test("40 F.13 (designer round 9): the draft clash line drawn in the radio group's control carries the after-radios class", async () => {
  const { sentence } = await draftClash()
  expect(
    queryText(document.body, sentence)!.classList.contains('after-radios'),
  ).toBe(true)
})

test('40 F.13 (designer round 9, negative): the projector untouched, only the main quant changed: the save body is the quant alone, and after the 409 with only mmproj-url moved the bar says the bare rebase text with no MMProj clash', async () => {
  const doc = (values: Record<string, string>, revision: string) =>
    reply(
      200,
      modelProfileDoc(
        { model: '', 'hf-repo': HF_VALUE, 'spec-type': '', ...values },
        { revision },
      ),
    )
  const { bff, main } = await repo(
    {},
    {
      ...listing(),
      modelProfile: reads(
        () => doc({}, 'r1'),
        () => doc({ 'mmproj-url': F16_URL }, 'r2'),
      ),
      modelProfileSave: reads(
        () => reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
        () => reply(200, { revision: 'r3', running: [] }),
      ),
    },
  )
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await pickQuant('F16')
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body, 'the save is the quant alone').toEqual({
    revision: 'r1',
    values: { 'hf-repo': `${HF_REPO}:F16` },
  })
  const clash = en('save-rebased')
  await waitFor(() =>
    expect(
      [...main.querySelectorAll('.save-bar [role="alert"]')].map(
        (a) => a.textContent,
      ),
    ).toEqual([clash]),
  )
  expect(
    queryText(
      document.body,
      en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`),
    ),
    'no MMProj clash line',
  ).toBeNull()
})

test('40 F.13 (designer round 9, stub): the 409 moves hf-repo, mmproj-url, model-draft and spec-type; the user sent only the F16 quant: the bar names only Hugging Face repo, with no MMProj or Draft clash line', async () => {
  const doc = (values: Record<string, string>, revision: string) =>
    reply(
      200,
      modelProfileDoc(
        { model: '', 'hf-repo': HF_VALUE, 'spec-type': '', ...values },
        { revision },
      ),
    )
  const { main } = await repo(
    {},
    {
      ...listing(),
      modelProfile: reads(
        () => doc({}, 'r1'),
        () =>
          doc(
            {
              'hf-repo': FRESH_REPO,
              'mmproj-url': F16_URL,
              'model-draft': Q2,
              'spec-type': 'draft-simple',
            },
            'r2',
          ),
      ),
      modelProfileSave: reads(
        () => reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
        () => reply(200, { revision: 'r3', running: [] }),
      ),
    },
  )
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await pickQuant('F16')
  fireEvent.click(saveButton(main))
  const clash = en('save-rebased-clash', en('model-profile-hf-repo'))
  await waitFor(() =>
    expect(
      [...main.querySelectorAll('.save-bar [role="alert"]')].map(
        (a) => a.textContent,
      ),
    ).toEqual([clash]),
  )
  expect(
    queryText(
      document.body,
      en('field-changed-elsewhere', `mmproj-url = ${F16_URL}`),
    ),
    'no MMProj clash line',
  ).toBeNull()
  expect(
    queryText(
      document.body,
      en('field-changed-elsewhere', `model-draft = ${Q2}`),
    ) ??
      queryText(
        document.body,
        en(
          'field-changed-elsewhere',
          `model-draft = ${Q2}, spec-type = draft-simple`,
        ),
      ),
    'no Draft clash line',
  ).toBeNull()
})

// ── 40 F.16 ─────────────────────────────────────────────────────────────────
// Not pinned here: the stacking of the four choices, the legend's centre y, the
// muted reason's wrap at 320 px, the clash button's x, the sideways scroll and
// axe belong to the UX check (fe/ux/check.js), which jsdom cannot draw.
