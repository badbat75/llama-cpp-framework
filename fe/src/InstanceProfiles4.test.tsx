// Brief 26, slice IP6d (fe/briefs/26-instance-profiles.md, IP6c review R15):
// the three rules of briefs 14 and 21 that IP5 removed and R15 brings back on
// the instance profile's model entry page, `#/profiles/instance/<p>/models/<m>`,
// with their keys and texts as git history holds them.
//
// GD2.6 (brief 14): at Save, when `tensor-split` is changed and composed
// non-null, every checked row's weight must match
// `^(\d+(\.\d*)?|\.\d+)$`; otherwise nothing is sent, the GPUs fieldset shows
// `model-profile-gpu-weights-incomplete` as a D5.2 Error after the list, every
// failing weight field is `aria-invalid` with the error in its
// `aria-describedby`, the focus goes to the first failing field, the bar says
// `save-invalid`, and typing, Auto, Even, or a change of the checked rows
// clears the error. All weights empty (Auto) is the exempt state.
//
// 21 T.11 (brief 21): at Save, every rule is checked: a shown Layers text
// `parseLayers` cannot read gives `model-profile-ot-layers-bad` (the text) on
// that input; a Custom pattern that is empty gives
// `model-profile-ot-pattern-empty`, one holding `,` or `=` gives
// `model-profile-ot-pattern-separator`, on the Pattern input; a device `""`
// gives `model-profile-ot-device-missing` on Goes on. Each is a Field Error in
// the rule's row, the control `aria-invalid` naming it, nothing sent, the focus
// on the first failing control in DOM order, the bar `save-invalid`; editing
// the control clears its mark.
//
// GD1.9 (brief 14): the GPU card keeps one visually hidden `role="status"`
// region, in the DOM and empty from its first render whatever the state, and a
// Move announces `model-profile-gpu-moved` with the id, the new position and
// the checked count ("ROCm0: position 1 of 2"); the pressed button keeps the
// focus in the moved row.
//
// On the entry, per 26.17, "the model profile" reads "the entry": the save is
// the `PUT /api/profiles/instance/{p}/models/{m}` of 26.11, and the GPUs are
// the server profile's `Devices` (two here: CUDA0, ROCm0; the probe's Vulkan0
// is outside and shows no row).
//
// The words are read from strings/en_US.json, as InstanceProfiles3.test.tsx
// does: R15 names the six keys as they were before IP5 removed them, so a key
// the coder has not added back reads as the key in brackets and the test that
// needs it fails. The helpers are IP3's, repeated here (a test file imports no
// other test file).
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
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  DEVICES,
  MODEL_PROFILE_ID,
  before,
  fakeBff,
  instanceProfileModelEntryDoc,
  isHidden,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture (as InstanceProfiles3.test.tsx) ─────────────────────────

/** The pair every test opens, and its routes (IP4's paths). */
const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`

/** The server profile of this instance profile: two of the node's three GPUs,
 *  so the entry shows exactly two GPU rows. */
const DEVICES_OF_SERVER = ['CUDA0', 'ROCm0']

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [MODEL], usedBy: ['default'] },
]

const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]

const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

/** The entry's read, over `values`. */
function entryDoc(values: Record<string, string | null> = {}) {
  return instanceProfileModelEntryDoc(values, {
    profile: PROFILE,
    server: SERVER,
  })
}

/** The model profile of the pair: the entry reads it for the rules that name
 *  a model profile key, and saves nothing of it. */
function modelDoc() {
  return modelProfileDoc(
    { 'spec-type': 'draft-mtp' },
    { enabled: undefined, usedBy: [PROFILE] },
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  // jsdom has no scrollIntoView; a card jump calls it on the heading.
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The English of a key, read from strings/en_US.json as the page reads it.
 *  A key the coder has not added back reads as the key in brackets. */
function words(key: string, ...args: string[]): string {
  const english = (strings as Record<string, string>)[key] ?? `[${key}]`
  let out = english
  args.forEach((a, i) => {
    out = out.replace(`{${i}}`, a)
  })
  return out
}

// 86.21: the GPUs fieldset and its status moved to the Common card.
const COMMON = 'instance-profile-entry-common-card'
const GPUS = 'model-profile-gpus'
const CARD = 'model-profile-tensor-placement'
const UP = words('model-profile-gpu-move-up')
const DOWN = words('model-profile-gpu-move-down')
const INVALID = words('save-invalid')
const OT = 'override-tensor'
/** The canned `exps` kind (tensorRules.ts): a row that shows Layers. */
const EXPS = String.raw`\.ffn_(up|down|gate|gate_up)_(ch|)exps`
/** A custom pattern with no layers: a row with a Pattern input. */
const HAND = String.raw`blk\.1[0-9]\..*_exps`

/** The app on the entry page, its read answering `values`. A save answers 200
 *  and applies the sent values to the next read, as the bff does. */
function open(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const loaded = { ...entryDoc(values).values }
  const bff = fakeBff({
    // The probe answers: named by every test here, because the fake rejects an
    // unnamed route, and a page that reads the GPUs then shows GD1.7's failure
    // and builds its rows from the server profile's list alone.
    devices: DEVICES,
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(200, entryDoc({ ...loaded, ...values })),
    instanceProfileModelSave: (body) => {
      const sent = (body as { values?: Record<string, unknown> })?.values ?? {}
      for (const [key, value] of Object.entries(sent)) {
        if (value === null || value === undefined) delete loaded[key]
        else loaded[key] = String(value)
      }
      return reply(200, { revision: 'r2', running: false })
    },
    modelProfile: () => reply(200, modelDoc()),
    serverProfile: () => reply(200, serverDoc({ Devices: DEVICES_OF_SERVER })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The page with its read in: the h1 is the model id and the bff is quiet. */
async function loaded(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
) {
  const r = open(values, options)
  await within(r.main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(r.bff)
  return r
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The name a screen reader reads (IP3's and the GPU tests' computation, with
 *  `aria-label` added). */
function nameOf(el: HTMLElement): string {
  const labelled = el.getAttribute('aria-labelledby')
  if (labelled)
    return labelled
      .split(/\s+/)
      .map((part) => document.getElementById(part)?.textContent ?? '')
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim()
  const label = el.getAttribute('aria-label')
  if (label) return label.replace(/\s+/g, ' ').trim()
  const id = el.getAttribute('id')
  const tied = id ? document.querySelector(`label[for="${id}"]`) : null
  const wrap = el.closest('label')
  return (tied?.textContent ?? wrap?.textContent ?? el.textContent ?? '')
    .replace(/\s+/g, ' ')
    .trim()
}

/** The texts `aria-describedby` gives, in order. */
function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

/** A card section, by the title key its h3 shows. */
function card(main: HTMLElement, titleKey: string): HTMLElement {
  const h3 = within(main).getByRole('heading', {
    level: 3,
    name: words(titleKey),
  })
  const section = h3.closest('section')
  expect(section, `${titleKey}: its Card section`).toBeTruthy()
  return section as HTMLElement
}

/** The GPUs fieldset, named by its legend (GD1.4). */
function gpuFieldset(main: HTMLElement): HTMLElement {
  return within(card(main, COMMON)).getByRole('group', { name: words(GPUS) })
}

/** The GPUs fieldset's rows, by the id of each row's checkbox, in page order. */
function gpuRowIds(main: HTMLElement): string[] {
  return [
    ...gpuFieldset(main).querySelectorAll<HTMLInputElement>(
      'input[id^="model-profile-gpu-box-"]',
    ),
  ].map((box) => box.id.slice('model-profile-gpu-box-'.length))
}

/** The row `li` of the GPU `id`. */
function gpuRow(main: HTMLElement, id: string): HTMLElement {
  const box = gpuFieldset(main).querySelector<HTMLInputElement>(
    `#model-profile-gpu-box-${CSS.escape(id)}`,
  )
  expect(
    box,
    `the row of ${id}: the rows are ${gpuRowIds(main).join(', ')}`,
  ).toBeTruthy()
  const li = box!.closest('li')
  expect(li, `${id}: its row is a li`).toBeTruthy()
  return li as HTMLElement
}

/** The weight field of the GPU `id` (GD2.1). */
function weightOf(main: HTMLElement, id: string): HTMLInputElement {
  const el = gpuRow(main, id).querySelector<HTMLInputElement>(
    `#model-profile-gpu-weight-${CSS.escape(id)}`,
  )
  expect(el, `GD2.1: the weight field of ${id}`).toBeTruthy()
  return el as HTMLInputElement
}

function typeWeight(main: HTMLElement, id: string, value: string) {
  fireEvent.change(weightOf(main, id), { target: { value } })
}

/** The Move up (or Move down) button of the row `id` (GD1.9: its name is the
 *  visible text plus the id). */
function moveButton(
  main: HTMLElement,
  id: string,
  dir: string,
): HTMLButtonElement {
  const found = within(gpuRow(main, id))
    .queryAllByRole('button')
    .filter((b) => nameOf(b) === `${dir} ${id}`)
  expect(found, `GD1.9: ${dir} ${id}`).toHaveLength(1)
  return found[0] as HTMLButtonElement
}

/** Presses a row's Move up / Move down. */
function move(main: HTMLElement, id: string, dir: string) {
  const button = moveButton(main, id, dir)
  button.focus()
  fireEvent.click(button)
  return button
}

/** The Rules fieldset of the Tensor card, and the rules' rows. */
function tensorCard(main: HTMLElement): HTMLElement {
  return card(main, CARD)
}

function ruleGroup(main: HTMLElement, n: number): HTMLElement {
  return within(tensorCard(main)).getByRole('group', {
    name: words('model-profile-ot-rule', `${n}`),
  })
}

function controlIn<T extends HTMLElement>(
  group: HTMLElement,
  field: string,
  n: number,
): T {
  const el = document.getElementById(`model-profile-ot-${field}-${n}`)
  expect(el, `the ${field} control of rule ${n}`).toBeTruthy()
  expect(
    group.contains(el!),
    `21 T.5: the ${field} of rule ${n} is in its row group`,
  ).toBe(true)
  return el as T
}

const layersOf = (main: HTMLElement, n: number) =>
  controlIn<HTMLInputElement>(ruleGroup(main, n), 'layers', n)
const goesOnOf = (main: HTMLElement, n: number) =>
  controlIn<HTMLSelectElement>(ruleGroup(main, n), 'goes-on', n)
const tensorOf = (main: HTMLElement, n: number) =>
  controlIn<HTMLSelectElement>(ruleGroup(main, n), 'tensor', n)
const patternOf = (main: HTMLElement, n: number) =>
  controlIn<HTMLInputElement>(ruleGroup(main, n), 'pattern', n)

function type(el: HTMLElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The sticky Save bar, its buttons, its alerts. */
function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector('.save-bar')
  expect(el, 'the sticky Save bar').toBeTruthy()
  return el as HTMLElement
}

function barAlertTexts(main: HTMLElement): string[] {
  return within(bar(main))
    .queryAllByRole('alert')
    .map((a) => text(a))
    .filter((t) => t !== '')
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(bar(main)).getByRole('button', { name: words('save-button') })
}

async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  press(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
}

/** The values of the n-th PUT of the entry. */
function sentValues(
  bff: ReturnType<typeof fakeBff>,
  n = 1,
): Record<string, unknown> {
  const calls = bff.to('PUT', ENTRY)
  expect(calls.length, `the page sent ${n} save`).toBeGreaterThanOrEqual(n)
  return (calls[n - 1]!.body as { values?: Record<string, unknown> })
    ?.values as Record<string, unknown>
}

/** Clicks Save changes and waits for the bar's `save-invalid`: the page's own
 *  check refused the save, so nothing went out. */
async function saveInvalid(main: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  const save = saveButton(main)
  expect(
    save.getAttribute('aria-disabled'),
    'the entry is a change, so Save is open',
  ).not.toBe('true')
  fireEvent.click(save)
  await within(bar(main)).findByText(INVALID)
  expect(bff.to('PUT', ENTRY), 'nothing is sent').toHaveLength(0)
  expect(barAlertTexts(main), 'the bar of a check').toContain(INVALID)
}

/** The Field Error element the control names, by id. */
function errorOf(el: HTMLElement, wanted: string): HTMLElement | null {
  return (
    (el.getAttribute('aria-describedby') ?? '')
      .split(/\s+/)
      .filter((id) => id !== '')
      .map((id) => document.getElementById(id))
      .find((e) => e !== null && text(e) === wanted) ?? null
  )
}

/** Asserts `el` is marked invalid with the error `wanted` after it. */
function expectError(el: HTMLElement, wanted: string, what: string) {
  expect(el.getAttribute('aria-invalid'), `${what}: aria-invalid`).toBe('true')
  expect(described(el), `${what}: aria-describedby`).toContain(wanted)
  const error = errorOf(el, wanted)
  expect(error, `${what}: the error is shown`).toBeDefined()
  expect(isHidden(error!), `${what}: the error is visible`).toBe(false)
  expect(before(el, error!), `${what}: after the control`).toBe(true)
  return error!
}

/** The field is not marked (the edit cleared it). */
function expectNoError(el: HTMLElement, what: string) {
  expect(el.getAttribute('aria-invalid'), `${what}: not invalid`).toBe(null)
}

/** 21 T.11: the Field Error sits in the rule's row (`.ot-rule-row`). */
function expectRowError(control: HTMLElement, wanted: string, what: string) {
  const error = expectError(control, wanted, what)
  expect(error.className, `${what}: the Field Error class`).toContain(
    'field-error',
  )
  const row = control.closest('[class*="ot-rule-row"]')
  expect(row, `${what}: its control is inside a rule row`).not.toBeNull()
  expect(row!.contains(error), `${what}: the error is in the rule row`).toBe(
    true,
  )
}

// ── GD2.6: the weights check at Save ────────────────────────────────────

test('GD2.6: a weight that is not a number of 0 or more stops the save: nothing sent, the error after the list in the GPUs fieldset, every failing field marked, focus on the first failing field, the bar save-invalid', async () => {
  const incomplete = words('model-profile-gpu-weights-incomplete')
  const { bff, main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  typeWeight(main, 'ROCm0', 'x')
  fireEvent.click(saveButton(main))
  const fs = gpuFieldset(main)
  const line = await within(fs).findByText(incomplete)
  expect(bff.to('PUT', ENTRY), 'GD2.6: nothing sent').toHaveLength(0)
  expect(line.tagName, 'GD2.6: a paragraph').toBe('P')
  expect(line.className, 'GD2.6: a D5.2 Error').toContain('field-error')
  const list = fs.querySelector('ul[role="list"]')
  expect(list, 'GD2.6: the rows list').not.toBeNull()
  expect(before(list!, line), 'GD2.6: the error is after the list').toBe(true)
  expectError(weightOf(main, 'ROCm0'), incomplete, 'GD2.6: the x field')
  expect(
    weightOf(main, 'CUDA0').getAttribute('aria-invalid'),
    'GD2.6: the good field is not marked',
  ).not.toBe('true')
  expect(
    document.activeElement,
    'GD2.6: focus on the first failing field',
  ).toBe(weightOf(main, 'ROCm0'))
  expect(barAlertTexts(main), 'GD2.6: the bar of a check').toContain(INVALID)
})

test.each(['x', '1e3', '-1', '0,5', '1 2', '+1', '1.2.3', '.'])(
  'GD2.6: a weight of %s fails the check: the save sends nothing',
  async (bad) => {
    const incomplete = words('model-profile-gpu-weights-incomplete')
    const { bff, main } = await loaded({
      device: 'CUDA0,ROCm0',
      'tensor-split': '3/1',
    })
    typeWeight(main, 'CUDA0', bad)
    fireEvent.click(saveButton(main))
    await within(gpuFieldset(main)).findByText(incomplete)
    expect(bff.to('PUT', ENTRY), `GD2.6: ${bad}: nothing sent`).toHaveLength(0)
    await waitFor(() =>
      expect(document.activeElement, `GD2.6: ${bad}: focus on the field`).toBe(
        weightOf(main, 'CUDA0'),
      ),
    )
  },
)

test.each(['1.5', '.5', '3.', '029', '0', '123456789012345'])(
  'GD2.6: a weight of %s passes the check and is sent as written',
  async (good) => {
    const incomplete = words('model-profile-gpu-weights-incomplete')
    const { bff, main } = await loaded({
      device: 'CUDA0,ROCm0',
      'tensor-split': '3/1',
    })
    typeWeight(main, 'CUDA0', good)
    await save(main, bff)
    expect(
      within(gpuFieldset(main)).queryByText(incomplete),
      `GD2.6: ${good}: no error`,
    ).toBeNull()
    expect(sentValues(bff)['tensor-split'], `GD2.6: ${good} is sent`).toBe(
      `${good},1`,
    )
  },
)

test('GD2.6: Auto is the exempt state: with every weight empty the save is not stopped, and all-empty composes the removal', async () => {
  const incomplete = words('model-profile-gpu-weights-incomplete')
  const { bff, main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  typeWeight(main, 'CUDA0', '')
  const auto = within(card(main, COMMON))
    .getAllByRole('button')
    .find((b) => nameOf(b) === words('model-profile-gpu-auto'))
  expect(auto, 'GD2.4: the card has Auto').toBeTruthy()
  press(auto!)
  await save(main, bff)
  expect(
    within(gpuFieldset(main)).queryByText(incomplete),
    'GD2.6: Auto is exempt',
  ).toBeNull()
  expect(sentValues(bff)['tensor-split'], 'all-empty sends the removal').toBe(
    null,
  )
})

test('GD2.6: typing a good weight, Auto, and a change of the checked rows each clear the error', async () => {
  const incomplete = words('model-profile-gpu-weights-incomplete')
  const { bff, main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  const failSave = () => {
    fireEvent.click(saveButton(main))
  }
  // Typing in a weight field clears it.
  typeWeight(main, 'ROCm0', 'x')
  failSave()
  await within(gpuFieldset(main)).findByText(incomplete)
  typeWeight(main, 'ROCm0', '2')
  expectNoError(weightOf(main, 'ROCm0'), 'GD2.6: after the edit')
  expect(
    within(gpuFieldset(main)).queryByText(incomplete),
    'GD2.6: the edit cleared the line',
  ).toBeNull()
  // Auto clears it.
  typeWeight(main, 'ROCm0', 'x')
  failSave()
  await within(gpuFieldset(main)).findByText(incomplete)
  const auto = within(card(main, COMMON))
    .getAllByRole('button')
    .find((b) => nameOf(b) === words('model-profile-gpu-auto'))
  press(auto!)
  expect(
    within(gpuFieldset(main)).queryByText(incomplete),
    'GD2.6: Auto cleared the line',
  ).toBeNull()
  // A change of the checked rows clears it.
  typeWeight(main, 'ROCm0', 'x')
  failSave()
  await within(gpuFieldset(main)).findByText(incomplete)
  const box = gpuFieldset(main).querySelector<HTMLInputElement>(
    '#model-profile-gpu-box-CUDA0',
  )
  expect(box, 'the CUDA0 row').toBeTruthy()
  press(box!)
  expect(
    within(gpuFieldset(main)).queryByText(incomplete),
    'GD2.6: the uncheck cleared the line',
  ).toBeNull()
  expect(bff.to('PUT', ENTRY), 'GD2.6: no refused save sent').toHaveLength(0)
})

// ── 21 T.11: the rule checks at Save ────────────────────────────────────

test('21 T.11: a Layers text parseLayers cannot read is marked model-profile-ot-layers-bad (the text) on that input, focus goes to it, the bar says save-invalid and nothing is sent; editing the input clears the mark', async () => {
  const bad = words('model-profile-ot-layers-bad', '10-')
  const { bff, main } = await loaded({ [OT]: `${EXPS}=CPU` })
  const layers = layersOf(main, 1)
  expect(layers.value, 'the row shows its Layers text').toBe('')
  // The readable text typed first composes the rule (21 T.6), so the entry is
  // a change and Save is open; the unreadable text that follows keeps the rule
  // where it was, and the check reads the text on screen (21 TP2 review D1).
  type(layers, '10-12, 15')
  type(layers, '10-')
  await saveInvalid(main, bff)
  expectRowError(layers, bad, '21 T.11: Layers')
  expect(document.activeElement, '21 T.11: focus on the Layers input').toBe(
    layers,
  )
  // The edit: the text reads, the mark goes, and the bar drops its line once
  // the last mark clears (brief 80.3; decision 2 scopes it to this page).
  type(layers, '10-12')
  expectNoError(layers, '21 T.11: Layers after the edit')
  expect(
    within(tensorCard(main)).queryByText(bad),
    '21 T.11: the error is gone',
  ).toBeNull()
  expect(
    barAlertTexts(main),
    '21 T.11: the bar drops the line once the last mark clears (80.3)',
  ).not.toContain(INVALID)
})

test('21 T.11: a Custom rule with an empty pattern is marked model-profile-ot-pattern-empty on its Pattern input, focus goes to it, the bar says save-invalid and nothing is sent', async () => {
  const bad = words('model-profile-ot-pattern-empty')
  const { bff, main } = await loaded({ [OT]: `${EXPS}=CPU` })
  fireEvent.change(tensorOf(main, 1), { target: { value: 'custom' } })
  const pattern = patternOf(main, 1)
  // The row keeps its pattern text when the kind becomes Custom (21 T.4): the
  // empty rule is the one whose text was cleared.
  type(pattern, '')
  expect(pattern.value, '21 T.11: a Custom rule with no pattern').toBe('')
  await saveInvalid(main, bff)
  expectRowError(pattern, bad, '21 T.11: Pattern')
  expect(document.activeElement, '21 T.11: focus on Pattern').toBe(pattern)
})

test('21 T.11: a Custom pattern holding a comma, and one holding an equals sign, is marked model-profile-ot-pattern-separator on the Pattern input, focus goes to it, the bar says save-invalid and nothing is sent', async () => {
  const bad = words('model-profile-ot-pattern-separator')
  for (const pattern of ['ffn,exps', 'ffn=exps']) {
    // One page per case: the loop's second render needs the first one gone.
    cleanup()
    const { bff, main } = await loaded({ [OT]: `${HAND}=CPU` })
    const input = patternOf(main, 1)
    type(input, pattern)
    await saveInvalid(main, bff)
    expectRowError(input, bad, `21 T.11: the pattern ${pattern}`)
    expect(document.activeElement, `21 T.11: focus on ${pattern}`).toBe(input)
  }
})

test('21 T.11: a rule on no device is marked model-profile-ot-device-missing on its Goes on select, focus goes to it, the bar says save-invalid and nothing is sent; picking a device clears the mark', async () => {
  const bad = words('model-profile-ot-device-missing')
  // The piece has no `=`, so the rule has no device (21 T.5: its Goes on
  // leads with the empty option). A pattern typed on it is the change that
  // opens Save; the rule stays on no device.
  const { bff, main } = await loaded({ [OT]: `${HAND}` })
  type(patternOf(main, 1), 'ffn_exps')
  const goes = goesOnOf(main, 1)
  expect(goes.value, '21 T.11: the rule is on no device').toBe('')
  await saveInvalid(main, bff)
  expectRowError(goes, bad, '21 T.11: Goes on')
  expect(document.activeElement, '21 T.11: focus on Goes on').toBe(goes)
  fireEvent.change(goes, { target: { value: 'CPU' } })
  expectNoError(goes, '21 T.11: Goes on after the pick')
  expect(
    within(tensorCard(main)).queryByText(bad),
    '21 T.11: the error is gone',
  ).toBeNull()
})

test('21 T.11: with two rules failing, focus goes to the first failing control in DOM order and both are marked with their own Field Error in their row', async () => {
  const layersText = words('model-profile-ot-layers-bad', '1000')
  const deviceText = words('model-profile-ot-device-missing')
  const { bff, main } = await loaded({
    [OT]: `${HAND},${EXPS}=CPU`,
  })
  const goes = goesOnOf(main, 1)
  const layers = layersOf(main, 2)
  // The readable text first: the entry becomes a change and Save opens; the
  // text past the last layer keeps the rule where it was (21 TP2 review D1).
  type(layers, '10-12, 15')
  type(layers, '1000')
  await saveInvalid(main, bff)
  expectRowError(goes, deviceText, '21 T.11: rule 1 Goes on')
  expectRowError(layers, layersText, '21 T.11: rule 2 Layers')
  expect(
    document.activeElement,
    '21 T.11: the first failing control in DOM order',
  ).toBe(goes)
})

// ── GD1.9: the Move announcement ────────────────────────────────────────

test('GD1.9: the GPU card has one visually hidden role=status, in the DOM and empty from its first render whatever the state, and the Move announces model-profile-gpu-moved with the id, the new position and the checked count', async () => {
  const { main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3,1',
  })
  expect(gpuRowIds(main), 'the two rows').toEqual(['CUDA0', 'ROCm0'])
  const section = card(main, COMMON)
  const live = () => within(section).queryAllByRole('status')
  expect(live(), 'GD1.9: one move status in the card').toHaveLength(1)
  expect(live()[0]!.textContent, 'GD1.9: nothing before a move').toBe('')
  const moved = move(main, 'ROCm0', UP)
  expect(gpuRowIds(main), 'GD1.9: the row moved up').toEqual(['ROCm0', 'CUDA0'])
  expect(live(), 'GD1.9: still one').toHaveLength(1)
  expect(live()[0]!.textContent, 'GD1.9: the move is announced').toBe(
    words('model-profile-gpu-moved', 'ROCm0', '1', '2'),
  )
  // "Visually hidden" is the `.visually-hidden` class (index.css, the
  // clip-path hide), not the `hidden` attribute: `isHidden` answers false here
  // by construction, since a `[hidden]` region would never reach a role query.
  const status = live()[0]!
  expect(
    status.classList.contains('visually-hidden') ||
      status.querySelector('.visually-hidden') !== null,
    'GD1.9: the status is visually hidden',
  ).toBe(true)
  expect(
    document.activeElement,
    'GD1.9: the pressed button keeps the focus in the moved row',
  ).toBe(moved)
  // The way back: ROCm0 is first now, so its Move down lands it last.
  move(main, 'ROCm0', DOWN)
  expect(live()[0]!.textContent, 'GD1.9: the last move only').toBe(
    words('model-profile-gpu-moved', 'ROCm0', '2', '2'),
  )
})

test('GD1.9: the move status region is in the DOM and empty with no row checked', async () => {
  const { main } = await loaded({ device: '' })
  expect(gpuRowIds(main), 'the rows are all shown').toEqual(['CUDA0', 'ROCm0'])
  const boxes = [
    ...gpuFieldset(main).querySelectorAll<HTMLInputElement>(
      'input[id^="model-profile-gpu-box-"]',
    ),
  ]
  expect(boxes.length, 'GD1.9: the rows are there').toBeGreaterThan(0)
  expect(
    boxes.filter((b) => b.checked),
    'GD1.9: no row checked',
  ).toHaveLength(0)
  const live = within(card(main, COMMON)).queryAllByRole('status')
  expect(live, 'GD1.9: the region is there with no row checked').toHaveLength(1)
  expect(live[0]!.textContent, 'GD1.9: and empty').toBe('')
})

// ── 32 L3.3 and L3.4: the GPU rows' list and its Move buttons ─────────────

test('32 L3.3: the GPUs list is ul.check-list.gpu-rows', async () => {
  const { main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  const list = gpuFieldset(main).querySelector('ul.check-list')
  expect(list, 'the GPUs list').not.toBeNull()
  expect(list!.classList.contains('gpu-rows'), 'it carries gpu-rows').toBe(true)
})

test('32 L3.4: a checked row of two checked ends with span.check-list-actions holding Move up then Move down, as its last child', async () => {
  const { main } = await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3/1',
  })
  const last = gpuRow(main, 'CUDA0').lastElementChild as HTMLElement
  expect(last.tagName, 'the last child is a span').toBe('SPAN')
  expect(last.classList.contains('check-list-actions'), 'its class').toBe(true)
  expect(
    [...last.querySelectorAll(':scope > button')].map((b) =>
      nameOf(b as HTMLElement),
    ),
    'Move up, then Move down, of CUDA0',
  ).toEqual([`${UP} CUDA0`, `${DOWN} CUDA0`])
})

test('32 L3.4: with one checked row no Move button and no actions span is rendered in its row', async () => {
  const { main } = await loaded({ device: 'CUDA0', 'tensor-split': '1' })
  const row = gpuRow(main, 'CUDA0')
  expect(row.querySelector('.check-list-actions'), 'no actions span').toBeNull()
  expect(
    within(row)
      .queryAllByRole('button')
      .filter((b) => nameOf(b).startsWith(UP) || nameOf(b).startsWith(DOWN)),
    'no Move button',
  ).toEqual([])
})
