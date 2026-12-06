// Brief 40 (fe/briefs/40-same-repo-assets.md), slice 19c-Fa: the projector and
// the draft model from the main model's own repo. "40 F.n" is the brief's
// criterion n; this file pins F.1 to F.8 only (F.9 to F.16 are 19c-Fb's).
// F.8's layout (the three choices in one column, the legend's centre y, the
// 16 px line, 320 px, axe) is the UX check's: jsdom draws no boxes, so only the
// sentence that must be gone is pinned here.
//
// The new texts are the brief's section 3 English, written as literals here
// (a pin read through the strings file would be a tautology). The EN mirror in
// test/bff.ts carries the same keys for `en()`.
//
// Assumptions (named in the report): the projector's radios are found by their
// group's name `MMProj` and the Repo file list by `MMProj Repo file` (the
// fieldset's legend, its visually hidden `MMProj ` included); a list row by its
// label's text starting with the file name; the Vision card's gate is read off
// its note `model-profile-vision-off` (shown when no projector is chosen); the
// read's path is `/api/hf/files?repo=` with the `hf-repo` value encoded by
// encodeURIComponent (the tag kept); a refusal's line is judged by its text in
// the card and by the bar's `save-refused` alert, the focus by document.activeElement.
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
import { instanceProfileModelHref } from './route.ts'
import {
  HF_FILES,
  HF_REPO,
  MODELS_DIR,
  MODEL_FILES,
  MODEL_PROFILE_ID,
  deferred,
  en,
  fakeBff,
  hfFilesBody,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  before,
  queryText,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type HfFileRow,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const MM_LOCAL = `${MODELS_DIR}/Qwen3-27B-Q8_0-mmproj-BF16.gguf`
const HF_VALUE = `${HF_REPO}:Q4_K_M`
const resolve = (file: string) =>
  `https://huggingface.co/${HF_REPO}/resolve/main/${file}`
const F16_URL = resolve('mmproj-F16.gguf')
const BF16_URL = resolve('mmproj-BF16.gguf')

// The texts of section 3 and section 4's labels, literal.
const T = {
  none: 'None',
  file: 'A model file',
  hf: 'A Hugging Face repo',
  mmFile: 'A projector file',
  fromRepo: "From the model's repo",
  repoFile: 'MMProj Repo file',
  visionOff:
    'Used only with an MMProj file, and this model profile has none (Assets).',
  noProjector: `${HF_REPO} has no projector file, so none is loaded.`,
  unpaired:
    'llama.cpp pairs none of these with this model by itself, so none is loaded until you pick one.',
  urlKept: (url: string) =>
    `Kept as saved: ${url} is not among this repo's projectors. Pick one to change it.`,
  readFailed: en('repo-files-failed', HF_REPO, en('api-hf-unreachable')),
  changed: 'Changed, not saved.',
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
type Opened = { bff: Bff; main: HTMLElement }

/** The page of a profile with `values` (default: a file main model), the Assets card open on arrival. */
async function page(
  values: Record<string, string> = {},
  options: BffOptions = {},
): Promise<Opened> {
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

const body = () => document.getElementById('model-profile-assets-body')!
const hfReads = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/files?'))
const puts = (bff: Bff) => bff.calls.filter((c) => c.method === 'PUT')
const vision = (main: HTMLElement) => {
  const el = within(main).queryByText(T.visionOff)
  return el !== null && el.closest('[hidden]') === null
}

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

const saveButton = (main: HTMLElement) =>
  within(main).getByRole('button', { name: en('save-button') })
const isClean = (main: HTMLElement) =>
  saveButton(main).getAttribute('aria-disabled') === 'true'

/** The save body the one PUT sent. */
function sentValues(bff: Bff): Record<string, unknown> {
  expect(puts(bff), 'one save').toHaveLength(1)
  return (puts(bff)[0]!.body as { values: Record<string, unknown> }).values
}

/** An empty value or a null: the save clears the key (38 K.4). */
function emptied(values: Record<string, unknown>, key: string) {
  expect(key in values, `${key} is sent`).toBe(true)
  expect([null, ''], `${key} is empty`).toContain(values[key])
}

/** A radio group by its legend's name. */
const group = (name: string) => within(body()).getByRole('group', { name })
const groupNamed = (name: string) =>
  within(body()).queryByRole('group', { name })
/** The projector's choice by its text (the MMProj picker's own radios). */
const mm = (text: string) =>
  within(group('MMProj')).getByRole('radio', { name: text }) as HTMLInputElement
const labelOf = (r: HTMLInputElement) =>
  r.labels?.[0]?.textContent?.trim() ?? ''
/** A row of the Repo file list, by the file name its label starts with. */
const row = (file: string) =>
  within(group(T.repoFile))
    .getAllByRole('radio')
    .find((r) => labelOf(r as HTMLInputElement).startsWith(file)) as
    HTMLInputElement | undefined

/** The Show quants answer of the main picker, then its quant radio. */
async function showQuants(quant: string) {
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await within(body()).findByRole('group', { name: en('hf-quant-legend') })
  const radios = within(group(en('hf-quant-legend'))).getAllByRole('radio')
  const hit = radios.find((r) =>
    labelOf(r as HTMLInputElement).startsWith(quant),
  )!
  press(hit)
}

/** A listing whose rows pair with no projector. */
const UNPAIRED = HF_FILES.map((r) => ({
  ...r,
  sidecars: { mmproj: null, drafter: null },
}))

// ── 40 F.1 ──────────────────────────────────────────────────────────────────

test("40 F.1: with a repo main model the projector offers None, From the model's repo, A projector file and the draft offers None, From the model's repo, A model file, A Hugging Face repo, in that order", async () => {
  await repo()
  // The pickers' own choices only: the Repo file rows (F.3) are not counted.
  const names = [
    ...(within(group('Model')).getAllByRole('radio') as HTMLInputElement[]),
    ...(within(group('MMProj')).getAllByRole('radio') as HTMLInputElement[]),
    ...(within(group('Draft model')).getAllByRole(
      'radio',
    ) as HTMLInputElement[]),
  ].map(labelOf)
  expect(names).toEqual([
    T.file,
    T.hf,
    T.none,
    T.fromRepo,
    T.mmFile,
    T.none,
    T.fromRepo,
    T.file,
    T.hf,
  ])
})

test("40 F.1: with a file main model neither picker offers From the model's repo", async () => {
  await page()
  const names = (
    within(body()).getAllByRole('radio') as HTMLInputElement[]
  ).map(labelOf)
  expect(names).not.toContain(T.fromRepo)
  expect(names).toEqual([T.file, T.hf, T.none, T.mmFile, T.none, T.file, T.hf])
})

// ── 40 F.2 ──────────────────────────────────────────────────────────────────

test("40 F.2: opening the card with a repo main model and the projector on From the model's repo sends one GET /api/hf/files?repo=<hf-repo value> with the tag kept", async () => {
  const { bff } = await repo()
  await waitFor(() => expect(hfReads(bff)).toHaveLength(1))
  await flush()
  expect(hfReads(bff).map((c) => c.path)).toEqual([
    `/api/hf/files?repo=${encodeURIComponent(HF_VALUE)}`,
  ])
})

test('40 F.2: a file main model sends no listing read', async () => {
  const { bff } = await page()
  await flush()
  expect(hfReads(bff)).toHaveLength(0)
})

test('40 F.2: with both pickers elsewhere (projector None by no-mmproj, draft None) the card sends no listing read', async () => {
  const { bff } = await repo({ 'no-mmproj': 'true' })
  await flush()
  expect(hfReads(bff)).toHaveLength(0)
})

test("40 F.2: the main picker's Show quants answers for the same repo id, so choosing From the model's repo sends no second read, and the main picker keeps its kept line until then", async () => {
  const { bff } = await repo({ 'no-mmproj': 'true' })
  expect(queryText(body(), en('hf-repo-kept')), 'the kept line').not.toBeNull()
  await showQuants('Q8_0')
  expect(hfReads(bff), 'the Show quants read').toHaveLength(1)
  press(mm(T.fromRepo))
  await flush()
  expect(hfReads(bff), 'no second read').toHaveLength(1)
})

test('40 F.2: Read again on a failed read sends one more read', async () => {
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
  press(await within(body()).findByRole('button', { name: en('read-again') }))
  await waitFor(() => expect(hfReads(bff)).toHaveLength(2))
})

// ── 40 F.3 ──────────────────────────────────────────────────────────────────

test("40 F.3: the Repo file list of the projector lists every projectors entry as <file>, <size>, the default one marked llama.cpp's default", async () => {
  await repo()
  await waitFor(() => expect(groupNamed(T.repoFile)).not.toBeNull())
  const rows = within(group(T.repoFile)).getAllByRole(
    'radio',
  ) as HTMLInputElement[]
  expect(rows).toHaveLength(2)
  const bf16 = row('mmproj-BF16.gguf')!
  const f16 = row('mmproj-F16.gguf')!
  expect(labelOf(bf16)).toBe(`mmproj-BF16.gguf, ${fileSize(1_100_000_000)}`)
  expect(labelOf(f16)).toBe(
    `mmproj-F16.gguf, ${fileSize(800_000_000)}, ${en('hf-quant-default')}`,
  )
})

test('40 F.3: a checked main quant decides the marked row: with Q8_0 checked, the projector Q8_0 pairs is the one marked', async () => {
  const rows: HfFileRow[] = HF_FILES.map((r) =>
    r.tag === 'Q8_0'
      ? { ...r, sidecars: { mmproj: 'mmproj-BF16.gguf', drafter: null } }
      : r,
  )
  await repo({}, { hfFiles: () => reply(200, hfFilesBody(rows)) })
  await showQuants('Q8_0')
  const bf16 = row('mmproj-BF16.gguf')!
  const f16 = row('mmproj-F16.gguf')!
  expect(labelOf(bf16)).toContain(en('hf-quant-default'))
  expect(labelOf(f16)).not.toContain(en('hf-quant-default'))
})

// ── 40 F.4 ──────────────────────────────────────────────────────────────────

test("40 F.4: with no projector key a repo main model checks From the model's repo with the llama.cpp's default row checked, and the page is clean", async () => {
  const { main } = await repo()
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(mm(T.fromRepo).checked).toBe(true)
  expect(row('mmproj-F16.gguf')!.checked).toBe(true)
  expect(row('mmproj-BF16.gguf')!.checked).toBe(false)
  expect(isClean(main)).toBe(true)
})

test("40 F.4: an mmproj-url of a listed row checks From the model's repo with that row checked", async () => {
  await repo({ 'mmproj-url': BF16_URL })
  await waitFor(() => expect(row('mmproj-BF16.gguf')).toBeDefined())
  expect(mm(T.fromRepo).checked).toBe(true)
  expect(row('mmproj-BF16.gguf')!.checked).toBe(true)
  expect(row('mmproj-F16.gguf')!.checked).toBe(false)
})

test("40 F.4: an mmproj-url no listed row matches keeps From the model's repo checked, nothing in the list checked, and says so", async () => {
  const gone = resolve('mmproj-gone.gguf')
  await repo({ 'mmproj-url': gone })
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(mm(T.fromRepo).checked).toBe(true)
  expect(rowsChecked()).toEqual([])
  expect(queryText(body(), T.urlKept(gone)), 'the kept line').not.toBeNull()
})

const rowsChecked = () =>
  (within(group(T.repoFile)).getAllByRole('radio') as HTMLInputElement[])
    .filter((r) => r.checked)
    .map(labelOf)

test('40 F.4: a saved mmproj checks A projector file with the path in its box', async () => {
  await repo({ mmproj: MM_LOCAL })
  expect(mm(T.mmFile).checked).toBe(true)
  expect(
    (
      within(body()).getByRole('combobox', {
        name: 'MMProj file',
      }) as HTMLInputElement
    ).value,
  ).toBe(MM_LOCAL)
})

test('40 F.4: no-mmproj = true checks None on a repo main model', async () => {
  await repo({ 'no-mmproj': 'true' })
  expect(mm(T.none).checked).toBe(true)
})

test('40 F.4: a file main model with no projector key checks None', async () => {
  await page()
  expect(mm(T.none).checked).toBe(true)
  expect(groupNamed(T.repoFile), 'no Repo file list').toBeNull()
})

test("40 F.4: switching the main model from a file to a repo re-derives the projector to From the model's repo with no changed mark", async () => {
  await page()
  press(within(group('Model')).getByRole('radio', { name: T.hf }))
  await waitFor(() => expect(mm(T.fromRepo).checked).toBe(true))
  expect(
    group('MMProj').textContent,
    'no changed mark on the projector',
  ).not.toContain(T.changed)
})

// ── 40 F.5 ──────────────────────────────────────────────────────────────────

test("40 F.5: From the model's repo from a held mmproj sends mmproj-url of the default row and never mmproj", async () => {
  const { bff, main } = await repo({ mmproj: MM_LOCAL })
  press(mm(T.fromRepo))
  await waitFor(() => expect(row('mmproj-F16.gguf')!.checked).toBe(true))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['mmproj-url']).toBe(F16_URL)
  expect(values, 'the bff writes mmproj itself').not.toHaveProperty('mmproj')
})

test("40 F.5: From the model's repo from a held no-mmproj sends the row's url and no-mmproj null", async () => {
  const { bff, main } = await repo({ 'no-mmproj': 'true' })
  press(mm(T.fromRepo))
  await waitFor(() => expect(row('mmproj-F16.gguf')!.checked).toBe(true))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['mmproj-url']).toBe(F16_URL)
  expect([null, ''], 'no-mmproj is empty').toContain(values['no-mmproj'])
})

test('40 F.5: None on a repo main model from a held mmproj-url sends no-mmproj = true and clears the URL', async () => {
  const { bff, main } = await repo({ 'mmproj-url': F16_URL })
  press(mm(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(String(values['no-mmproj'])).toBe('true')
  expect([null, ''], 'mmproj-url is empty').toContain(values['mmproj-url'])
})

test('40 F.5: A projector file from a held mmproj-url sends mmproj as the path and mmproj-url null', async () => {
  const { bff, main } = await repo({ 'mmproj-url': F16_URL })
  press(mm(T.mmFile))
  const box = within(body()).getByRole('combobox', { name: 'MMProj file' })
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  fireEvent.click(
    await within(body()).findByRole('option', { name: /Q8_0-mmproj-BF16/ }),
  )
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values.mmproj).toBe(MM_LOCAL)
  expect([null, ''], 'mmproj-url is empty').toContain(values['mmproj-url'])
})

test('40 F.5: nothing is sent while the projector is unchanged, and picking another row then the first one back is unchanged', async () => {
  const { bff, main } = await repo()
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(isClean(main)).toBe(true)
  fireEvent.click(saveButton(main))
  await flush()
  expect(puts(bff), 'no PUT while clean').toHaveLength(0)
  press(row('mmproj-BF16.gguf')!)
  expect(isClean(main)).toBe(false)
  press(row('mmproj-F16.gguf')!)
  expect(isClean(main)).toBe(true)
  fireEvent.click(saveButton(main))
  await flush()
  expect(puts(bff), 'still no PUT after going back').toHaveLength(0)
})

// Brief 40 F.5 exact bodies for None: the projector keys only.
const projectorKeys = (values: Record<string, unknown>) =>
  Object.keys(values)
    .filter((k) => k === 'no-mmproj' || k.startsWith('mmproj'))
    .sort()

test('40 F.5: None under a repo main model with no projector key held sends no-mmproj = true and no other projector key', async () => {
  const { bff, main } = await repo()
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  press(mm(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(projectorKeys(values)).toEqual(['no-mmproj'])
  expect(String(values['no-mmproj'])).toBe('true')
})

test('40 F.5: None under a repo main model from a held mmproj sends no-mmproj = true and mmproj null, and no mmproj-url', async () => {
  const { bff, main } = await repo({ mmproj: MM_LOCAL })
  press(mm(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(String(values['no-mmproj'])).toBe('true')
  emptied(values, 'mmproj')
  expect(projectorKeys(values)).not.toContain('mmproj-url')
})

test('40 F.5: None under a file main model from a held mmproj-url sends mmproj-url null and no mmproj path', async () => {
  const { bff, main } = await page({ 'mmproj-url': F16_URL })
  press(mm(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  emptied(values, 'mmproj-url')
  // No mmproj is held, so no mmproj path is sent (brief 40 1.6: "mmproj null if held").
  expect([undefined, null, ''], 'no mmproj path').toContain(values.mmproj)
})

// Amended by 19c-Fb (brief 40, 40 F.11): this Fa test said a From the model's
// repo draft sent no draft key, which Fb supersedes. Fb lists the repo's
// drafters, so a drafter picked from the list is saved.
test("40 F.11 (amends the Fa test of 40 F.5, superseded by 19c-Fb): a From the model's repo draft with its drafter picked sends the draft keys", async () => {
  const { bff, main } = await repo({ 'spec-type': '' })
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  press(within(group('Draft model')).getByRole('radio', { name: T.fromRepo }))
  const drafter = await waitFor(() => {
    const el = within(group('Draft model Repo file'))
      .getAllByRole('radio')
      .find((r) =>
        labelOf(r as HTMLInputElement).startsWith(
          'MTP drafter: gemma-3-1b-it-mtp-draft.gguf',
        ),
      )
    expect(el, 'the MTP drafter row').toBeDefined()
    return el as HTMLInputElement
  })
  press(drafter)
  press(mm(T.none))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  expect(values['model-draft']).toBe('gemma-3-1b-it-mtp-draft.gguf')
  expect(values['hf-repo-draft']).toBe(HF_REPO)
  expect(values['spec-type']).toBe('draft-mtp')
})

// Review D1 (19c-Fa round 3), amended by the designer's advice 1 (round 4): the
// Repo file list follows the main model's repo AS EDITED. Once the main picker's
// Show quants answered for the typed repo, the list is that repo's projectors;
// the saved repo's list does not stand in for it, and no loading line sticks.
test("40 F.2 (review D1, round 4): Show quants for a typed repo lists that repo's projectors, and no loading line sticks for either repo", async () => {
  const OTHER = 'other-org/Other-GGUF'
  const OTHER_PROJECTORS = [
    {
      file: 'mmproj-other.gguf',
      size: 900_000_000,
      sha256: 'b'.repeat(40),
      url: `https://huggingface.co/${OTHER}/resolve/main/mmproj-other.gguf`,
    },
  ]
  let n = 0
  const { bff } = await repo(
    {},
    {
      hfFiles: () => {
        n += 1
        return n === 1
          ? reply(200, hfFilesBody())
          : reply(
              200,
              hfFilesBody(HF_FILES, {
                repo: OTHER,
                projectors: OTHER_PROJECTORS,
              }),
            )
      },
    },
  )
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(hfReads(bff)).toHaveLength(2))
  await waitFor(() => expect(row('mmproj-other.gguf')).toBeDefined())
  expect(
    queryText(body(), en('hf-quants-loading', OTHER)),
    'no loading line stuck',
  ).toBeNull()
  expect(
    queryText(body(), en('hf-quants-loading', HF_REPO)),
    'no loading line stuck for the saved repo',
  ).toBeNull()
})

test('40 F.2 (round 4, 5): a repo typed in this edit shows mmproj-repo-show-quants and no list until its Show quants answers, and the Vision note stays hidden', async () => {
  const OTHER = 'other-org/Other-GGUF'
  const { main } = await repo()
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  fireEvent.change(repoBoxOf(), { target: { value: OTHER } })
  await waitFor(() =>
    expect(queryText(body(), en('mmproj-repo-show-quants'))).not.toBeNull(),
  )
  expect(groupNamed(T.repoFile), 'no list before Show quants').toBeNull()
  expect(vision(main), 'the gate counts the line as open').toBe(false)
})

// ── 40 F.6 ──────────────────────────────────────────────────────────────────

test('40 F.6: while the projector list reads, its status line says the repo is being read', async () => {
  const gate = deferred()
  await repo({}, { hfFiles: () => gate.promise })
  const line = await waitFor(() => {
    const el = queryText(body(), en('hf-quants-loading', HF_REPO))
    expect(el).not.toBeNull()
    return el!
  })
  expect(line.closest('[role="status"]'), 'a polite status line').not.toBeNull()
  gate.resolve(reply(200, hfFilesBody()))
  await flush()
})

test('40 F.6: a repo with no projector file says mmproj-repo-empty in place of the list', async () => {
  await repo(
    {},
    {
      hfFiles: () => reply(200, hfFilesBody(HF_FILES, { projectors: [] })),
    },
  )
  await waitFor(() => expect(queryText(body(), T.noProjector)).not.toBeNull())
  expect(groupNamed(T.repoFile), 'no list').toBeNull()
})

test('40 F.6: projectors none of which pairs with the model says mmproj-repo-unpaired, the list with nothing checked', async () => {
  await repo({}, { hfFiles: () => reply(200, hfFilesBody(UNPAIRED)) })
  await waitFor(() => expect(queryText(body(), T.unpaired)).not.toBeNull())
  expect(groupNamed(T.repoFile)).not.toBeNull()
  expect(rowsChecked()).toEqual([])
})

test('40 F.6: a failed read says repo-files-failed with the cause, and Read again sits in the list', async () => {
  await repo(
    {},
    {
      hfFiles: () => reply(504, { key: 'hf-unreachable', args: [] }),
    },
  )
  await waitFor(() => expect(queryText(body(), T.readFailed)).not.toBeNull())
  expect(
    within(body()).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('40 F.6: a 401 on the read says session-ended-retry with a Sign in in the projector', async () => {
  await repo(
    {},
    {
      hfFiles: () => reply(401, { key: 'session-required', args: [] }),
    },
  )
  await waitFor(() =>
    expect(queryText(body(), en('session-ended-retry'))).not.toBeNull(),
  )
  expect(
    within(body()).getByRole('button', { name: en('session-sign-in') }),
  ).toBeTruthy()
})

test('40 F.6: Save with nothing checked says field-error-pick-file under the list and sends nothing', async () => {
  const { bff, main } = await repo(
    { mmproj: MM_LOCAL },
    { hfFiles: () => reply(200, hfFilesBody(UNPAIRED)) },
  )
  // Brief 40 1.4: the read runs only while From the model's repo is checked, so
  // the list appears once the projector is switched to it.
  press(mm(T.fromRepo))
  await waitFor(() => expect(queryText(body(), T.unpaired)).not.toBeNull())
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(queryText(body(), en('field-error-pick-file'))).not.toBeNull(),
  )
  expect(puts(bff)).toHaveLength(0)
})

const REFUSALS = [
  {
    what: 'projector-not-in-repo',
    key: 'model-profile-projector-not-in-repo',
    args: [HF_REPO, 'mmproj-x.gguf'],
    line: en(
      'api-model-profile-projector-not-in-repo',
      HF_REPO,
      'mmproj-x.gguf',
    ),
    pick: 'BF16' as const,
  },
  {
    what: 'bad-projector-url',
    key: 'model-profile-bad-projector-url',
    args: ['https://example.com/x.gguf'],
    line: en(
      'api-model-profile-bad-projector-url',
      'https://example.com/x.gguf',
    ),
    pick: 'BF16' as const,
  },
  {
    what: 'projector-off',
    key: 'model-profile-projector-off',
    args: [F16_URL],
    line: en('api-model-profile-projector-off', F16_URL),
    pick: 'None' as const,
  },
  {
    what: 'bad-source on mmproj',
    key: 'model-profile-bad-source',
    args: [ID],
    line: en('api-model-profile-bad-source', ID),
    pick: 'BF16' as const,
  },
]

for (const r of REFUSALS) {
  test(`40 F.6: a 422 ${r.what} reads under the list, focus on the checked radio, and the bar says save-refused`, async () => {
    const { main } = await repo(
      { 'mmproj-url': F16_URL },
      {
        modelProfileSave: () =>
          reply(422, { key: r.key, args: r.args, field: 'mmproj' }),
      },
    )
    await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
    const target = r.pick === 'None' ? mm(T.none) : row('mmproj-BF16.gguf')!
    press(target)
    fireEvent.click(saveButton(main))
    await waitFor(() => expect(queryText(body(), r.line)).not.toBeNull())
    expect(document.activeElement, 'focus on the checked radio').toBe(target)
    await waitFor(() =>
      expect(
        [...main.querySelectorAll('[role="alert"]')].some(
          (el) => el.textContent === en('save-refused', r.line),
        ),
      ).toBe(true),
    )
  })
}

// ── 40 F.7 ──────────────────────────────────────────────────────────────────

test('40 F.7: the Vision card note is hidden while a repo projector is on a row, and shown on None', async () => {
  const { main } = await repo()
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(vision(main), 'a row checked: the card is open').toBe(false)
  press(mm(T.none))
  expect(vision(main), 'None: the note is back').toBe(true)
})

test("40 F.7: From the model's repo keeps the Vision note hidden while the read is pending, and still after the read answers", async () => {
  const gate = deferred()
  const { main } = await repo({}, { hfFiles: () => gate.promise })
  await flush()
  expect(vision(main), 'the read is pending').toBe(false)
  gate.resolve(reply(200, hfFilesBody()))
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(vision(main), 'the read answered: still open').toBe(false)
})

test('40 F.7: a repo with no projector (mmproj-repo-empty) closes the Vision card', async () => {
  const { main } = await repo(
    {},
    {
      hfFiles: () => reply(200, hfFilesBody(HF_FILES, { projectors: [] })),
    },
  )
  await waitFor(() => expect(queryText(body(), T.noProjector)).not.toBeNull())
  expect(vision(main)).toBe(true)
})

test('40 F.7: on the entry page the vision rows open for a model profile with hf-repo and no mmproj', async () => {
  const box = await entryMmprojOffload({ 'hf-repo': HF_VALUE })
  expect(box.disabled, 'Vision on GPU is open').toBe(false)
})

test('40 F.7: on the entry page the vision rows stay closed with no-mmproj = true', async () => {
  const box = await entryMmprojOffload({
    'hf-repo': HF_VALUE,
    'no-mmproj': 'true',
  })
  expect(box.disabled, 'Vision on GPU stays closed').toBe(true)
})

/** The entry page's MMProj offload box for a model profile of `values`. */
async function entryMmprojOffload(values: Record<string, string>) {
  const PROFILE = 'office'
  const SERVER = 'office-server'
  startAt(instanceProfileModelHref(PROFILE, MODEL_PROFILE_ID))
  fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        server: SERVER,
        models: [MODEL_PROFILE_ID],
        usedBy: ['default'],
      },
    ],
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL_PROFILE_ID, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc({}, { profile: PROFILE, server: SERVER }),
      ),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(values, { enabled: undefined, usedBy: [PROFILE] }),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: [
      { id: SERVER, tags: [], port: 8081 },
      { id: 'default', tags: [], port: 8080 },
    ],
    modelProfiles: [
      {
        id: MODEL_PROFILE_ID,
        engine: 'llama.cpp',
        engineAvailable: true,
        enabled: true,
        usedBy: [PROFILE],
        model: '/m/Qwen3-27B.gguf',
      },
    ],
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL_PROFILE_ID })
  const el = await waitFor(() => {
    const control = document.getElementById(
      `${fieldId('mmproj-offload')}-control`,
    )
    expect(control).not.toBeNull()
    return control as HTMLInputElement
  })
  return el
}

// ── 40 F.8 ──────────────────────────────────────────────────────────────────

test('40 F.8: no mmproj-from-repo note remains: with a repo main model the card carries neither of its sentences', async () => {
  const { main } = await repo()
  await flush()
  expect(main.textContent).not.toContain("downloads the repo's projector")
})

const repoBoxOf = () =>
  within(body()).getByRole('textbox', {
    name: en('model-profile-hf-repo'),
  }) as HTMLInputElement

/** The text of the lines the element's aria-describedby names. */
const described = (el: Element) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' | ')

/** The Assets card opened or closed by its heading's toggle. */
const assetsCard = () =>
  document.querySelector(
    '[aria-controls="model-profile-assets-body"]',
  ) as HTMLElement

// ── 40 F.4a (round 4): a held URL under a file main model ───────────────────

test('40 F.4a: a held URL with the main model switched to a file: None checked, no Repo file list, the picker marked changed, and mmproj-url-dropped in its description', async () => {
  await repo({ 'mmproj-url': BF16_URL })
  await waitFor(() => expect(row('mmproj-BF16.gguf')).toBeDefined())
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  await waitFor(() => expect(mm(T.none).checked).toBe(true))
  expect(groupNamed(T.repoFile), 'no Repo file list').toBeNull()
  const text = described(group('MMProj'))
  expect(text, 'the picker is marked changed').toContain(T.changed)
  expect(text, 'the dropped URL is named by its file').toContain(
    en('mmproj-url-dropped', 'mmproj-BF16.gguf'),
  )
})

test('40 F.4a: Save of that edit sends mmproj-url null and neither mmproj nor no-mmproj', async () => {
  const { bff, main } = await repo({ 'mmproj-url': BF16_URL })
  await waitFor(() => expect(row('mmproj-BF16.gguf')).toBeDefined())
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  // The file choice needs its file picked (22 E.5), or Save refuses it.
  const box = within(body()).getByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  fireEvent.click(
    await within(body()).findByRole('option', {
      name: /Qwen3-27B-Q8_0\.gguf/,
    }),
  )
  await waitFor(() => expect(mm(T.none).checked).toBe(true))
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const values = sentValues(bff)
  // The main model keys the pick sends are not asserted: the projector's are.
  emptied(values, 'mmproj-url')
  expect(values, 'mmproj is not sent').not.toHaveProperty('mmproj')
  expect(values, 'no-mmproj is not sent').not.toHaveProperty('no-mmproj')
})

test("40 F.4a: switching the main model back to the repo shows From the model's repo with the saved row checked, clean, and no line", async () => {
  const { main } = await repo({ 'mmproj-url': BF16_URL })
  await waitFor(() => expect(row('mmproj-BF16.gguf')).toBeDefined())
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  await waitFor(() => expect(mm(T.none).checked).toBe(true))
  press(within(group('Model')).getByRole('radio', { name: T.hf }))
  await waitFor(() => expect(mm(T.fromRepo).checked).toBe(true))
  expect(row('mmproj-BF16.gguf')!.checked).toBe(true)
  expect(
    queryText(body(), en('mmproj-url-dropped', 'mmproj-BF16.gguf')),
  ).toBeNull()
  expect(isClean(main)).toBe(true)
})

test("40 F.4a: Discard after that edit shows From the model's repo with the saved row checked, clean, and no line", async () => {
  const { main } = await repo({ 'mmproj-url': BF16_URL })
  await waitFor(() => expect(row('mmproj-BF16.gguf')).toBeDefined())
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  await waitFor(() => expect(mm(T.none).checked).toBe(true))
  press(within(main).getByRole('button', { name: en('save-discard') }))
  const confirm = screen.queryByRole('button', { name: en('discard-confirm') })
  if (confirm) press(confirm)
  await waitFor(() => expect(mm(T.fromRepo).checked).toBe(true))
  expect(row('mmproj-BF16.gguf')!.checked).toBe(true)
  expect(
    queryText(body(), en('mmproj-url-dropped', 'mmproj-BF16.gguf')),
  ).toBeNull()
  expect(isClean(main)).toBe(true)
})

// ── 40 F.7a (round 4): the gate before any read ─────────────────────────────

/** The page of a repo main model with the Assets card closed on arrival. */
async function closedRepo(
  values: Record<string, string>,
  options: BffOptions = {},
) {
  startAt(`#/profiles/model/${ID}`)
  localStorage.setItem('pai-cards:model-profile', '["assets"]')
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
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await flush()
  return { bff, main }
}

test('40 F.7a: with the Assets card closed, a repo main model and no projector key sends no listing read and the Vision note stays hidden', async () => {
  const { bff, main } = await closedRepo({})
  await flush(5)
  expect(hfReads(bff), 'no listing read while closed').toHaveLength(0)
  expect(vision(main), 'the Vision note is hidden: the rows are enabled').toBe(
    false,
  )
})

test('40 F.7a: opening the card with projectors [] sends one read, then shows mmproj-repo-empty and the Vision note', async () => {
  const { bff, main } = await closedRepo(
    {},
    { hfFiles: () => reply(200, hfFilesBody(HF_FILES, { projectors: [] })) },
  )
  press(assetsCard())
  await waitFor(() => expect(queryText(body(), T.noProjector)).not.toBeNull())
  expect(hfReads(bff), 'one read on open').toHaveLength(1)
  expect(vision(main), 'the Vision note shows').toBe(true)
})

// ── Brief 5: the Repo file fieldset's description and the failed read's order ─

test('40 F.6 (round 4, 5): the Repo file fieldset names its unpaired line in aria-describedby', async () => {
  await repo({}, { hfFiles: () => reply(200, hfFilesBody(UNPAIRED)) })
  await waitFor(() => expect(queryText(body(), T.unpaired)).not.toBeNull())
  expect(described(groupNamed(T.repoFile)!)).toContain(T.unpaired)
})

test('40 F.6 (round 4, 5): the Repo file fieldset names its kept line in aria-describedby', async () => {
  const gone = resolve('mmproj-gone.gguf')
  await repo({ 'mmproj-url': gone })
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  expect(described(groupNamed(T.repoFile)!)).toContain(T.urlKept(gone))
})

test('40 F.6 (round 4, 5): the Repo file fieldset names its refusal in aria-describedby', async () => {
  const { main } = await repo(
    { mmproj: MM_LOCAL },
    { hfFiles: () => reply(200, hfFilesBody(UNPAIRED)) },
  )
  press(mm(T.fromRepo))
  await waitFor(() => expect(queryText(body(), T.unpaired)).not.toBeNull())
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(queryText(body(), en('field-error-pick-file'))).not.toBeNull(),
  )
  expect(described(groupNamed(T.repoFile)!)).toContain(
    en('field-error-pick-file'),
  )
})

test('40 F.6 (round 4, 4): on a failed read the alert comes before Read again in the document', async () => {
  await repo(
    {},
    {
      hfFiles: () => reply(504, { key: 'hf-unreachable', args: [] }),
    },
  )
  const button = await within(body()).findByRole('button', {
    name: en('read-again'),
  })
  const alert = await waitFor(() => {
    const el = queryText(body(), T.readFailed)
    expect(el).not.toBeNull()
    return el!
  })
  expect(before(alert, button), 'the alert is first').toBe(true)
})

// ── Review round 6 (19c-Fa) ─────────────────────────────────────────────────

// (1) DEFECT: a projector pick made under a typed repo A must not survive the
// main repo changing to B. Either B's list has no row of A's pick checked and
// Save is refused (field-error-pick-file, nothing sent), or the save carries B's
// own URL. A's URL beside hf-repo = B is never sent. The stub answers by the
// request's own path (the read's repo), not by call order, since the page may
// read the saved repo again.
test("40 F.2 (review round 6): a projector pick of a typed repo A is dropped when the main repo becomes B: Save never sends A's URL", async () => {
  const A = 'a-org/A-GGUF'
  const B = 'b-org/B-GGUF'
  const A_URL = `https://huggingface.co/${A}/resolve/main/mmproj-a.gguf`
  const B_URL = `https://huggingface.co/${B}/resolve/main/mmproj-b.gguf`
  const projectorsOf = (repoId: string, file: string) => [
    {
      file,
      size: 900_000_000,
      sha256: 'c'.repeat(40),
      url: `https://huggingface.co/${repoId}/resolve/main/${file}`,
    },
  ]
  const holder: { bff?: Bff } = {}
  // The bff names the listed repo in each row's value (hf-repo = <repo>:<tag>).
  const rowsOf = (repoId: string) =>
    HF_FILES.map((r) => ({
      ...r,
      value: { ...r.value, 'hf-repo': `${repoId}:${r.tag}` },
    }))
  const { bff, main } = await repo(
    {},
    {
      hfFiles: () => {
        const path = holder.bff?.calls.at(-1)?.path ?? ''
        if (path.includes(encodeURIComponent(A)))
          return reply(
            200,
            hfFilesBody(rowsOf(A), {
              repo: A,
              projectors: projectorsOf(A, 'mmproj-a.gguf'),
            }),
          )
        if (path.includes(encodeURIComponent(B)))
          return reply(
            200,
            hfFilesBody(rowsOf(B), {
              repo: B,
              projectors: projectorsOf(B, 'mmproj-b.gguf'),
            }),
          )
        return reply(200, hfFilesBody())
      },
    },
  )
  holder.bff = bff
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  fireEvent.change(repoBoxOf(), { target: { value: A } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  const pickA = await waitFor(() => {
    const r = row('mmproj-a.gguf')
    expect(r, 'the list of A after its Show quants').toBeDefined()
    return r!
  })
  press(pickA)
  fireEvent.change(repoBoxOf(), { target: { value: B } })
  press(within(body()).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() => expect(row('mmproj-b.gguf')).toBeDefined())
  fireEvent.click(saveButton(main))
  await waitFor(() =>
    expect(
      puts(bff).length > 0 ||
        queryText(body(), en('field-error-pick-file')) !== null,
    ).toBe(true),
  )
  if (puts(bff).length > 0) {
    const values = sentValues(bff)
    expect(values['mmproj-url'], "A's URL is never sent beside B").not.toBe(
      A_URL,
    )
    // B has no row that pairs with the model, so no row is checked and the
    // save must be refused: a PUT is only right if it carries B's own URL.
    expect(values['mmproj-url'], "the URL sent is B's own").toBe(B_URL)
  }
})

// (2) MINOR: an explicit None on a repo main model stays None when the main
// model goes to a file and back to the repo.
test('40 F.4a (review round 6): an explicit None on a repo main model survives a switch to a file and back to the repo', async () => {
  await repo({ 'mmproj-url': F16_URL })
  await waitFor(() => expect(row('mmproj-F16.gguf')).toBeDefined())
  press(mm(T.none))
  press(within(group('Model')).getByRole('radio', { name: T.file }))
  press(within(group('Model')).getByRole('radio', { name: T.hf }))
  await waitFor(() => expect(mm(T.none).checked).toBe(true))
  expect(mm(T.fromRepo).checked).toBe(false)
})
