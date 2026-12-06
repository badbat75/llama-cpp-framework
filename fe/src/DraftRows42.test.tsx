// Brief 42 (fe/briefs/42-draft-rows-and-ngram-drafters.md), section A: the draft
// list's model rows in the Quant list's words. "42 DR.n" is the brief's
// criterion n. DR.6 is the UX check's (the 320 px reflow, the wrapping of the
// mark, axe): jsdom draws no boxes, so it is not pinned here.
//
// The texts are read from strings/en_US.json itself (the target of the slice):
// a key the brief adds and the file lacks fails with a message naming it.
// Helpers and fixtures are those of SameRepo40b.test.tsx (the draft list of
// 40 F.9 to F.11), copied here because that file is not a module.
//
// Assumptions (named in the report): the main picker's quant list is the group
// `Repo file` (model-profile-repo-file); a draft row is found by the start of
// its label; the drafter row's default mark is the NBSP text of DR.4.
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
import { fileSize } from './ModelSource.tsx'
import strings from './strings/en_US.json'
import {
  HF_FILES,
  HF_REPO,
  MODEL_FILES,
  type HfFileRow,
  fakeBff,
  hfFilesBody,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const HF_VALUE = `${HF_REPO}:Q4_K_M`
const DRAFTER = 'gemma-3-1b-it-mtp-draft.gguf'
const Q2 = 'gemma-3-1b-it-Q2_K.gguf'
const T = { fromRepo: "From the model's repo", none: 'None' }

/** The text of an en_US.json key, its `{n}` filled. A missing key fails by name. */
function S(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key]
  if (text === undefined) throw new Error(`no en_US.json key ${key} (brief 42)`)
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

/** The listing with the drafter on the default row (SameRepo40b's WITH_DRAFTER). */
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

/** One quant row of HF_REPO, as the listing answers it. */
function quant(
  tag: string,
  file: string,
  size: number,
  extra: Partial<HfFileRow> = {},
): HfFileRow {
  return {
    tag,
    file,
    shards: 1,
    size,
    sha256: 'a'.repeat(40),
    sidecars: { mmproj: null, drafter: null },
    value: { 'hf-repo': `${HF_REPO}:${tag}` },
    default: false,
    ...extra,
  }
}

const listing = (
  rows: HfFileRow[] = WITH_DRAFTER,
  extra: Record<string, unknown> = {},
) => ({ hfFiles: () => reply(200, hfFilesBody(rows, extra)) })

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

/** The page of a repo main model (`hf-repo` tag kept, no file), the Assets card open. */
async function repo(
  values: Record<string, string>,
  rows: HfFileRow[] = WITH_DRAFTER,
  extra: Record<string, unknown> = {},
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
    ...listing(rows, extra),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() =>
    expect(document.getElementById('model-profile-assets-body')).not.toBeNull(),
  )
  await act(async () => {
    for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0))
  })
  return { bff, main }
}

const body = () => document.getElementById('model-profile-assets-body')!
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const labelOf = (r: HTMLInputElement) =>
  r.labels?.[0]?.textContent?.trim() ?? ''
const press = (el: HTMLElement) => {
  el.focus()
  fireEvent.click(el)
}
const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: S('save-button') })
const draftRadio = (text: string) =>
  within(within(body()).getByRole('group', { name: 'Draft model' })).getByRole(
    'radio',
    { name: text },
  ) as HTMLInputElement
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

/** The draft row whose label starts with `prefix`, once it is listed. */
async function draftRowOf(prefix: string): Promise<HTMLInputElement> {
  return waitFor(() => {
    const el = draftRows().find((r) => labelOf(r).startsWith(prefix))
    expect(el, `a draft row starting ${prefix}`).toBeDefined()
    return el!
  })
}

/** The values the first PUT sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

/** The main picker's quant list, after Show quants (the list is not drawn before it). */
async function quantGroup(): Promise<HTMLElement> {
  const show = within(body()).queryByRole('button', {
    name: S('hf-show-quants'),
  })
  if (show) press(show)
  return within(body()).findByRole('group', { name: S('hf-quant-legend') })
}

const DRAFTER_PREFIX = (): string => S('draft-repo-drafter-row', 'MTP', DRAFTER)

// ── 42 DR.1 ─────────────────────────────────────────────────────────────────

test('42 DR.1: every model row of the Draft Repo file list reads Model: <tag>, <size>, a split row with its parts, and no row shows a file or the default mark', async () => {
  await repo({ 'spec-type': '' })
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const labels = draftRows().map(labelOf)
  const models = labels.filter((l) => !l.startsWith(DRAFTER_PREFIX()))
  expect(models, 'six model rows').toHaveLength(6)
  const expected = [
    `${S('draft-repo-model-row', 'Q2_K')}, ${fileSize(52_943_360)}`,
    `${S('draft-repo-model-row', 'Q4_K_S')}, ${fileSize(2_200_000_000)}`,
    `${S('draft-repo-model-row', 'Q4_K_M')}, ${fileSize(2_400_000_000)}, ${S('draft-repo-main')}`,
    `${S('draft-repo-model-row', 'Q8_0')}, ${fileSize(4_100_000_000)}`,
    `${S('draft-repo-model-row', 'F16')}, ${fileSize(5_300_000_000)}, ${S('model-file-parts', '4')}`,
    `${S('draft-repo-model-row', 'BF16')}, ${fileSize(5_300_000_000)}`,
  ]
  expect([...models].sort()).toEqual([...expected].sort())
  for (const l of models) {
    expect(l, 'no file name on a row with a unique tag').not.toContain('.gguf')
    expect(l, 'no default mark on a model row').not.toContain(
      S('hf-quant-default'),
    )
  }
})

// ── 42 DR.2 ─────────────────────────────────────────────────────────────────

test('42 DR.2: two model rows whose tags match without case read Model: <tag> (<file>), the others Model: <tag>, and an empty tag reads Model: <file>', async () => {
  const rows: HfFileRow[] = [
    HF_FILES[0]!, // Q2_K, the main model: its row is not the case under test
    quant('Q4_K_M', 'gemma-3-1b-it-Q4_K_M.gguf', 2_400_000_000),
    quant('q4_k_m', 'gemma-3-1b-it-q4_k_m.gguf', 2_300_000_000, {
      value: {
        'hf-repo': `${HF_REPO}:q4_k_m`,
        'hf-file': 'gemma-3-1b-it-q4_k_m.gguf',
      },
    }),
    quant('Q8_0', 'gemma-3-1b-it-Q8_0.gguf', 4_100_000_000),
    quant('', 'gemma-3-1b-it-untagged.gguf', 1_000_000_000, {
      value: {
        'hf-repo': HF_REPO,
        'hf-file': 'gemma-3-1b-it-untagged.gguf',
      },
    }),
  ]
  await repo({ 'hf-repo': `${HF_REPO}:Q2_K`, 'spec-type': '' }, rows)
  press(draftRadio(T.fromRepo))
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const labels = draftRows().map(labelOf)
  expect(labels).toContain(
    `${S('draft-repo-model-row-file', 'Q4_K_M', 'gemma-3-1b-it-Q4_K_M.gguf')}, ${fileSize(2_400_000_000)}`,
  )
  expect(labels).toContain(
    `${S('draft-repo-model-row-file', 'q4_k_m', 'gemma-3-1b-it-q4_k_m.gguf')}, ${fileSize(2_300_000_000)}`,
  )
  expect(labels).toContain(
    `${S('draft-repo-model-row', 'Q8_0')}, ${fileSize(4_100_000_000)}`,
  )
  expect(labels).toContain(
    `${S('draft-repo-model-row', 'gemma-3-1b-it-untagged.gguf')}, ${fileSize(1_000_000_000)}`,
  )
})

// ── 42 DR.3 ─────────────────────────────────────────────────────────────────

test('42 DR.3: the list keeps its order (drafters, then models smallest first), the main row disabled with its muted reason, and picking a model row saves model-draft with draft-simple', async () => {
  const { bff, main } = await repo({ 'spec-type': '' })
  press(draftRadio(T.fromRepo))
  expect(draftRadio(T.fromRepo).checked, "From the model's repo checked").toBe(
    true,
  )
  await waitFor(() => expect(draftRows().length).toBeGreaterThan(0))
  const labels = draftRows().map(labelOf)
  expect(labels[0]!.startsWith(DRAFTER_PREFIX())).toBe(true)
  // The order by size: the words of a row are DR.1's, so the size (the second part) is read.
  expect(labels.slice(1, 5).map((l) => l.split(', ')[1])).toEqual([
    fileSize(52_943_360),
    fileSize(2_200_000_000),
    fileSize(2_400_000_000),
    fileSize(4_100_000_000),
  ])
  const mainRow = draftRows().find((r) =>
    labelOf(r).includes(S('draft-repo-main')),
  )!
  expect(mainRow.disabled, 'the main row is disabled').toBe(true)
  press(
    draftRows().find(
      (r) => labelOf(r).split(', ')[1] === fileSize(52_943_360),
    )!,
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe(Q2)
  expect(values['spec-type']).toBe('draft-simple')
})

// ── 42 DR.4 ─────────────────────────────────────────────────────────────────

test("42 DR.4: hf-quant-default is llama.cpp's and a no-break space and the word default, and the marked rows carry that text", async () => {
  expect(S('hf-quant-default')).toBe("llama.cpp's default")
  await repo({ 'spec-type': '' })
  press(draftRadio(T.fromRepo))
  const drafter = await draftRowOf(DRAFTER_PREFIX())
  expect(labelOf(drafter)).toContain("llama.cpp's\u00a0default")
  const quantRow = within(await quantGroup())
    .getAllByRole('radio')
    .find((r) => labelOf(r as HTMLInputElement).includes('Q4_K_M')) as
    HTMLInputElement | undefined
  expect(quantRow, 'the Q4_K_M row of the Repo file list').toBeDefined()
  expect(labelOf(quantRow!)).toContain("llama.cpp's\u00a0default")
})

// ── 42 DR.5 ─────────────────────────────────────────────────────────────────

test('42 DR.5: a same-repo hf-repo-draft with no model-draft names the unfiled line in the Draft model fieldset, and in no Repo file fieldset', async () => {
  await repo({ 'hf-repo-draft': HF_REPO, 'spec-type': '' })
  const picker = within(body()).getByRole('group', { name: 'Draft model' })
  const described = (el: Element) =>
    (el.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter(Boolean)
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' | ')
  expect(described(picker)).toContain(S('draft-repo-unfiled'))
  expect(described(draftList())).not.toContain(S('draft-repo-unfiled'))
  const quants = await quantGroup()
  expect(described(quants)).not.toContain(S('draft-repo-unfiled'))
})

// DR.6 (layout at 320 px, the mark's wrap, axe) is the designer's UX check.
