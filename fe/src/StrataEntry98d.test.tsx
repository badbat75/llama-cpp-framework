// Brief 98d (S7wd, fe/briefs/98d-strata-configuration.md) criteria 98d.1,
// 98d.2, 98d.3 and the About part of 98d.8: the configuration page of a Strata
// instance profile entry at #/profiles/instance/<p>/models/<m>, drawn by the
// Strata form when the entry's engine is strata. The one-model rule on the
// instance profile page (98d.4 to 98d.6) is in StrataConfigurations98d.test.tsx.
// Criterion 98d.8's 320 px, 200 % text and dark parts are geometry and
// contrast: the UX check's (fe/ux/check.js STRATA_STATES). A llama.cpp
// configuration keeps its page (the guard at the end). Names: `98 98d.n:`.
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
import { instanceProfileModelHref, modelProfileHref } from './route.ts'
import {
  before,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const PROFILE = 'strata-ip'
const SERVER = 'strata-edge'
const ORIGINAL = 'strata-a'
/** The configuration this page edits, and a second one of the same profile. */
const ENTRY = 'a1b2c3d4'
const OTHER = 'b2c3d4e5'
const ENTRY_PATH = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`
const NAME = 'Qwen-fast'
/** The names the page reads: every profile the fixture refers to. */
const NAMES = {
  server: { [SERVER]: 'Edge' },
  instance: { [PROFILE]: 'Strata' },
  model: { [ORIGINAL]: 'strata-a' },
}
/** The model profile's file, as GET /api/profiles/model/strata-a answers it
 * (brief 98c section 1): a projector is set only when a test gives one. */
const MODEL_BASE = {
  pack: '/var/lib/private-ai/strata/packs/qwen',
  native: '/var/lib/private-ai/strata/models/qwen.gguf',
}
/** The four cards, in the order the page draws them (brief 98d section 2). */
const CARDS = [
  'strata-entry-placement',
  'strata-entry-memory',
  'strata-entry-vision',
  'strata-entry-adaptive',
] as const
/** The label key of each row (brief 98d section 2): the row's fieldset and its
 * control are named by it. */
const LABEL = {
  gpu: 'strata-entry-gpu',
  'layer-split': 'strata-entry-layer-split',
  replicas: 'strata-entry-replicas',
  'max-context': 'strata-entry-context',
  kv: 'strata-entry-kv',
  prefill: 'strata-entry-prefill',
  'expert-cache': 'strata-entry-expert-cache',
  'vram-reserve-mib': 'strata-entry-reserve',
  'conversation-cache-mib': 'strata-entry-conv-mib',
  'conversation-cache-slots': 'strata-entry-conv-slots',
  'mmap-experts': 'strata-entry-mmap',
  vision: 'strata-entry-vision-label',
  'adapt-every': 'strata-entry-adapt-every',
  'adapt-swaps': 'strata-entry-adapt-swaps',
} as const
type RowKey = keyof typeof LABEL
/** The rows of the Placement card, in its table order. */
const PLACEMENT_ROWS = ['gpu', 'replicas'] as const
/** The rows of the Context and memory card, in its table order. */
const MEMORY_ROWS = [
  'max-context',
  'kv',
  'prefill',
  'expert-cache',
  'vram-reserve-mib',
  'conversation-cache-mib',
  'conversation-cache-slots',
  'mmap-experts',
] as const
/** The llama.cpp cards a Strata configuration draws none of (98d.1). */
const LLAMA_CARDS = [
  'model-profile-gpu-distribution',
  'model-profile-tensor-placement',
  'model-profile-kv-cache',
  'model-profile-speculative-decoding',
  'instance-profile-entry-common-card',
] as const

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** A Strata configuration's entry as GET .../models/{m} answers it (brief
 * 98d section 1). `values` holds the Strata keys the file has. */
function strataEntry(
  values: Record<string, string | null> = {},
  extra: Record<string, unknown> = {},
) {
  // The llama.cpp keys of the shared fixture are null here: a Strata entry
  // holds no key of them.
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  return instanceProfileModelEntryDoc(
    { ...none, ...values },
    {
      profile: PROFILE,
      server: SERVER,
      model: ENTRY,
      name: NAME,
      shadowOf: { id: ORIGINAL, name: 'strata-a' },
      engine: 'strata',
      engineAvailable: true,
      enabled: true,
      revision: 'r-98d-1',
      ...extra,
    },
  )
}

/** The model profile document the entry reads for its projector (98d.3). */
function modelDoc(values: Record<string, string> = MODEL_BASE) {
  return {
    id: ORIGINAL,
    name: ORIGINAL,
    engine: 'strata',
    engineAvailable: true,
    values,
    projectUrl: null,
    revision: 'r-strata-m1',
    usedBy: [],
    tags: [],
    shadows: [],
  }
}

/** The Strata configuration page, once its name field is drawn. */
async function strata(
  entry: Record<string, unknown> = strataEntry(),
  options: BffOptions = {},
) {
  const bff = fakeBff({
    instanceProfiles: [
      {
        id: PROFILE,
        engine: 'strata',
        engineAvailable: true,
        server: SERVER,
        models: [ORIGINAL],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: SERVER, engine: 'strata', engineAvailable: true, tags: [] },
    ],
    modelProfiles: [
      {
        id: ORIGINAL,
        engine: 'strata',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '',
      },
    ],
    profileNames: NAMES,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [
          { id: ENTRY, name: NAME, keys: 3, enabled: true, shadowOf: null },
          {
            id: OTHER,
            name: 'Qwen-slow',
            keys: 2,
            enabled: false,
            shadowOf: null,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, entry),
    serverProfile: () => reply(200, serverDoc({})),
    modelProfile: () => reply(200, modelDoc()),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  return { bff, main }
}

/** A row's fieldset, named by its label. */
function row(main: HTMLElement, key: RowKey) {
  return within(main).getByRole('group', { name: en(LABEL[key]) })
}

/** A text or number row's text input. */
function textOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('textbox', {
    name: en(LABEL[key]),
  }) as HTMLInputElement
}

/** A select row (KV cache format, Read experts from the file, Picture reader). */
function selectOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('combobox', {
    name: en(LABEL[key]),
  }) as HTMLSelectElement
}

/** A DefaultBox row's box: ticked = the default. */
function boxOf(main: HTMLElement, key: RowKey) {
  return within(row(main, key)).getByRole('checkbox', {
    name: en('option-default'),
  }) as HTMLInputElement
}

/** A row's text input, or its Default box while a words default shows in the
 * input's place (108e.4b). */
function inputOrBox(main: HTMLElement, key: RowKey): HTMLInputElement {
  return (within(row(main, key)).queryByRole('textbox') ??
    boxOf(main, key)) as HTMLInputElement
}

/** Opens a folded card by its toggle (98c.8 pattern: the toggle's name is the
 * card's title). */
function openCard(main: HTMLElement, card: (typeof CARDS)[number]) {
  const toggle = within(main).getByRole('button', { name: en(card) })
  if (toggle.getAttribute('aria-expanded') === 'false') fireEvent.click(toggle)
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** Ticks a DefaultBox row off before typing: its input is disabled while the
 * box is ticked. */
function untickRow(main: HTMLElement, key: RowKey) {
  const box = boxOf(main, key)
  if (box.checked) fireEvent.click(box)
}

/** Chooses the option of a select whose text is the words of `key`. */
function choose(select: HTMLSelectElement, text: string) {
  const option = [...select.options].find((o) => o.textContent === text)
  expect(option, `the option ${text}`).toBeDefined()
  fireEvent.change(select, { target: { value: option!.value } })
}

/** The text of a select's selected option. */
function selectedText(select: HTMLSelectElement): string {
  return select.options[select.selectedIndex]?.textContent ?? ''
}

/** A refusal shown under a control: aria-invalid, and an error the
 * aria-describedby names that holds `text`, after the control. */
function errorUnder(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid'), 'aria-invalid').toBe('true')
  const error = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((e) => e !== null && e.textContent === text)
  expect(error, `the error ${text} is linked`).toBeDefined()
  expect(before(el, error!), 'the error follows the control').toBe(true)
}

/** The About toggle of a row: its name is "About" and the label. */
function about(main: HTMLElement, key: RowKey) {
  return within(main).getByRole('button', {
    name: `${en('field-about')} ${en(LABEL[key])}`,
  })
}

/** The PUTs the page sent to this configuration, in order. */
function saves(bff: { to: (m: string, p: string) => { body: unknown }[] }) {
  return bff.to('PUT', ENTRY_PATH)
}

// ── 98d.1: the page's parts ─────────────────────────────────────────────

test('98 98d.1: the page draws the heading, the name field, the intro, the copy button, then the four cards in order', async () => {
  const { main } = await strata(strataEntry({ gpu: '0,1' }))
  const h1 = within(main).getByRole('heading', { level: 1 })
  const name = within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  const intro = within(main).getByText(en('entry-strata-intro'))
  const copy = within(main).getByRole('button', {
    name: en('instance-profile-entry-copy-open'),
  })
  const order: Element[] = [h1, name, intro, copy]
  for (const card of CARDS)
    order.push(within(main).getByRole('button', { name: en(card) }))
  for (let i = 1; i < order.length; i++) {
    expect(
      before(order[i - 1]!, order[i]!),
      `item ${i - 1} comes before item ${i}`,
    ).toBe(true)
  }
})

test('98 98d.1: the page draws the engine line under its heading', async () => {
  const { main } = await strata()
  const h1 = within(main).getByRole('heading', { level: 1 })
  const line = within(main).getByText(
    en('entry-engine', en('engine-name-strata')),
  )
  expect(before(h1, line), 'the engine line follows the h1').toBe(true)
})

test('98 98d.1: a Strata configuration draws none of the llama.cpp cards', async () => {
  const { main } = await strata()
  // A positive control: the Strata page does draw its cards, so the absence below is not a blank page.
  within(main).getByRole('button', { name: en(CARDS[0]) })
  for (const title of LLAMA_CARDS) {
    const drawn = [
      ...within(main).queryAllByRole('heading', { name: en(title) }),
      ...within(main).queryAllByRole('button', { name: en(title) }),
    ]
    expect(drawn, `no ${title} card`).toHaveLength(0)
  }
})

test('98 98d.1 (guard): a llama.cpp configuration draws its Common card and no Strata card', async () => {
  const llama = instanceProfileModelEntryDoc(
    {},
    {
      profile: PROFILE,
      server: SERVER,
      model: ENTRY,
      name: NAME,
      shadowOf: { id: ORIGINAL, name: 'strata-a' },
      revision: 'r-llama',
    },
  )
  const { main } = await strata(llama)
  within(main).getByRole('heading', {
    name: en('instance-profile-entry-common-card'),
  })
  expect(
    within(main).queryByRole('button', { name: en('strata-entry-placement') }),
  ).toBeNull()
})

test('98 98d.1: the four cards: Placement, Context and memory and Picture reader open, Adaptive experts folded', async () => {
  const { main } = await strata()
  for (const card of CARDS.slice(0, 3))
    within(main).getByRole('button', { name: en(card), expanded: true })
  within(main).getByRole('button', {
    name: en('strata-entry-adaptive'),
    expanded: false,
  })
})

// ── 98d.2: the read and the save ────────────────────────────────────────

test('98 98d.2: a row shows the value the file has, as the file spells it', async () => {
  const { main } = await strata(
    strataEntry({ prefill: '2048', kv: 'q4_0', 'max-context': '8192' }),
  )
  openCard(main, CARDS[1])
  expect(textOf(main, 'prefill').value).toBe('2048')
  expect(selectedText(selectOf(main, 'kv'))).toBe('q4_0')
  expect(boxOf(main, 'max-context').checked, 'the box is unticked').toBe(false)
  expect(textOf(main, 'max-context').value).toBe('8192')
})

test('98 98d.2: an absent KV cache format reads fp16, the engine default, its box ticked (108c)', async () => {
  const { main } = await strata(strataEntry({}))
  openCard(main, CARDS[1])
  expect(boxOf(main, 'kv').checked).toBe(true)
  expect(selectedText(selectOf(main, 'kv'))).toBe('fp16')
})

test('98 98d.2: an absent max-context reads as the default: its box ticked', async () => {
  const { main } = await strata(strataEntry({}))
  openCard(main, CARDS[1])
  expect(boxOf(main, 'max-context').checked).toBe(true)
})

test('98 98d.2: a changed text row is sent alone, with the revision it read', async () => {
  const { bff, main } = await strata(
    strataEntry({ prefill: '1024', kv: 'q4_0' }),
  )
  openCard(main, CARDS[1])
  type(textOf(main, 'prefill'), '2048')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(saves(bff)[0]!.body).toEqual({
    values: { prefill: '2048' },
    revision: 'r-98d-1',
  })
})

test('98 98d.2: a number row sends its text trimmed', async () => {
  const { bff, main } = await strata(strataEntry({ 'max-context': '8192' }))
  openCard(main, CARDS[1])
  untickRow(main, 'max-context')
  type(textOf(main, 'max-context'), '  4096 ')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ 'max-context': '4096' })
})

test('98 98d.2: a number row ticked back to its default sends null for its key', async () => {
  const { bff, main } = await strata(strataEntry({ 'max-context': '8192' }))
  openCard(main, CARDS[1])
  fireEvent.click(boxOf(main, 'max-context'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ 'max-context': null })
})

test('98 98d.2: a 422 naming a row shows its text under the row, aria-invalid, and focuses the control', async () => {
  const { main } = await strata(strataEntry({ prefill: '1024' }), {
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'strata-gpu-list',
        args: ['abc'],
        field: 'prefill',
      }),
  })
  openCard(main, CARDS[1])
  type(textOf(main, 'prefill'), 'abc')
  fireEvent.click(saveButton(main))
  const text = en('api-strata-gpu-list', 'abc')
  await within(main).findByText(text)
  errorUnder(textOf(main, 'prefill'), text)
  await waitFor(() =>
    expect(document.activeElement, 'focus on the control').toBe(
      textOf(main, 'prefill'),
    ),
  )
})

test('98 98d.2: after a refusal the draft stays, and the other rows are untouched', async () => {
  const { main } = await strata(strataEntry({ prefill: '1024', kv: 'q4_0' }), {
    instanceProfileModelSave: () =>
      reply(422, { key: 'strata-gpu-list', args: ['abc'], field: 'prefill' }),
  })
  openCard(main, CARDS[1])
  type(textOf(main, 'prefill'), 'abc')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('api-strata-gpu-list', 'abc'))
  expect(textOf(main, 'prefill').value, 'the draft stays').toBe('abc')
  expect(selectedText(selectOf(main, 'kv')), 'KV untouched').toBe('q4_0')
})

test('98 98d.2: a 422 not-whole-number-in-range on Replicas shows its text under the row, aria-invalid', async () => {
  const { main } = await strata(strataEntry({}), {
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        args: ['replicas', '0', '1', '8'],
        field: 'replicas',
      }),
  })
  untickRow(main, 'replicas')
  type(textOf(main, 'replicas'), '0')
  fireEvent.click(saveButton(main))
  const text = en('api-not-whole-number-in-range', 'replicas', '0', '1', '8')
  await within(main).findByText(text)
  errorUnder(textOf(main, 'replicas'), text)
})

test('98 98d.2: a 422 not-one-of on Read experts from the file shows its text under the row, aria-invalid', async () => {
  const { main } = await strata(strataEntry({}), {
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'not-one-of',
        args: ['mmap-experts', 'maybe', 'on, off'],
        field: 'mmap-experts',
      }),
  })
  openCard(main, CARDS[1])
  untickRow(main, 'mmap-experts')
  choose(selectOf(main, 'mmap-experts'), en('option-on'))
  fireEvent.click(saveButton(main))
  const text = en('api-not-one-of', 'mmap-experts', 'maybe', 'on, off')
  await within(main).findByText(text)
  errorUnder(selectOf(main, 'mmap-experts'), text)
})

// ── 98d.3: the picture reader and the model profile's projector ─────────

/** The Picture reader card's select, after its card is open. */
function vision(main: HTMLElement): HTMLSelectElement {
  return selectOf(main, 'vision')
}

test('98 98d.3: with no projector in the model profile, Picture reader is disabled, set to off, with its line and a link to the model profile', async () => {
  const { main } = await strata(strataEntry({}), {
    modelProfile: () => reply(200, modelDoc({ ...MODEL_BASE })),
  })
  const select = vision(main)
  expect(select.disabled, 'the select is disabled').toBe(true)
  expect(selectedText(select)).toBe(en('strata-vision-off'))
  const line = within(main).getByText(en('strata-entry-vision-needs'))
  const link = main.querySelector(`a[href="${modelProfileHref(ORIGINAL)}"]`)
  expect(link, 'a link to the model profile').not.toBeNull()
  expect(
    line.closest('p, div')?.contains(link),
    'the link is in the line',
  ).toBe(true)
})

test('98 98d.3: with a projector in the model profile, Picture reader is enabled and its line is not drawn', async () => {
  const { main } = await strata(strataEntry({}), {
    modelProfile: () =>
      reply(200, modelDoc({ ...MODEL_BASE, mmproj: '/m/mmproj.gguf' })),
  })
  expect(vision(main).disabled, 'the select is enabled').toBe(false)
  expect(
    within(main).queryByText(en('strata-entry-vision-needs')),
    'no line',
  ).toBeNull()
})

test('98 98d.3: a saved CPU whose model profile lost its projector is read, disabled, with the line', async () => {
  const { main } = await strata(strataEntry({ vision: 'cpu' }), {
    modelProfile: () => reply(200, modelDoc({ ...MODEL_BASE })),
  })
  const select = vision(main)
  expect(selectedText(select), 'the saved value is shown').toBe(
    en('strata-vision-cpu'),
  )
  expect(select.disabled).toBe(true)
  within(main).getByText(en('strata-entry-vision-needs'))
})

test('98 98d.3: the Picture reader lists off, the CPU and the GPU, in that order', async () => {
  const { main } = await strata(strataEntry({}), {
    modelProfile: () =>
      reply(200, modelDoc({ ...MODEL_BASE, mmproj: '/m/mmproj.gguf' })),
  })
  expect(vision(main).options.length).toBe(3)
  expect([...vision(main).options].map((o) => o.textContent)).toEqual([
    en('strata-vision-off'),
    en('strata-vision-cpu'),
    en('strata-vision-gpu'),
  ])
})

test('98 98d.3: a changed Picture reader sends its word', async () => {
  const { bff, main } = await strata(strataEntry({}), {
    modelProfile: () =>
      reply(200, modelDoc({ ...MODEL_BASE, mmproj: '/m/mmproj.gguf' })),
  })
  choose(vision(main), en('strata-vision-gpu'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  expect(saves(bff)[0]!.body).toEqual({
    values: { vision: 'gpu' },
    revision: 'r-98d-1',
  })
})

// ── 98d.8: the About toggles and the order (keyboard and reader parts) ──

test('98 98d.8: each row has a closed About toggle named by its label', async () => {
  const { main } = await strata()
  openCard(main, CARDS[1])
  for (const key of [...PLACEMENT_ROWS, ...MEMORY_ROWS])
    expect(about(main, key).getAttribute('aria-expanded'), key).toBe('false')
})

test('98 98d.8: About opens its row hint, which its aria-controls names', async () => {
  const { main } = await strata()
  const toggle = about(main, 'gpu')
  fireEvent.click(toggle)
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  const hint = en('strata-entry-gpu-hint').split('\n')[0]!
  const region = document.getElementById(
    toggle.getAttribute('aria-controls') ?? '',
  )
  expect(region?.textContent, 'the hint is the controlled region').toContain(
    hint,
  )
})

test('98 98d.8: the Placement rows follow the table order, each About inside its row and before its control', async () => {
  const { main } = await strata()
  // The GPUs row is a group of checkboxes (SG109.1) and the Layer split is
  // drawn only with two cards checked (SG109.6): the About sits in the group.
  const rows = PLACEMENT_ROWS.map((key) => row(main, key))
  for (let i = 0; i < PLACEMENT_ROWS.length; i++) {
    const key = PLACEMENT_ROWS[i]!
    expect(
      rows[i]!.contains(about(main, key)),
      `${key}'s About is in its row`,
    ).toBe(true)
    if (key !== 'gpu')
      expect(
        before(about(main, key), inputOrBox(main, key)),
        `the About of ${key} is before its control`,
      ).toBe(true)
    if (i > 0) {
      expect(
        before(rows[i - 1]!, rows[i]!),
        `${PLACEMENT_ROWS[i - 1]} comes before ${key}`,
      ).toBe(true)
    }
  }
})

test('98 98d.8: a change writes nothing until Save', async () => {
  const { bff, main } = await strata(strataEntry({ prefill: '1024' }))
  openCard(main, CARDS[1])
  type(textOf(main, 'prefill'), '2048')
  await waitFor(() => expect(textOf(main, 'prefill').value).toBe('2048'))
  expect(saves(bff), 'no write before Save').toHaveLength(0)
})

test('98 98d.1: a Strata configuration whose engine is not installed freezes its controls, draws no Save bar and the unavailable Notice', async () => {
  const { main } = await strata(
    strataEntry({ gpu: '0,1', kv: 'q4_0' }, { engineAvailable: false }),
  )
  openCard(main, CARDS[1])
  for (const key of ['prefill', 'replicas', 'max-context'] as const)
    expect(inputOrBox(main, key).disabled, `${key} is frozen`).toBe(true)
  for (const key of ['kv', 'mmap-experts', 'vision'] as const)
    expect(selectOf(main, key).disabled, `${key} is frozen`).toBe(true)
  expect(
    within(main).queryByRole('button', { name: en('save-button') }),
    'no Save bar',
  ).toBeNull()
  within(main).getByText(
    en('entry-engine-unavailable', en('engine-name-strata')),
  )
})

test('98 98d.2: a text row cleared to empty sends null for its key', async () => {
  const { bff, main } = await strata(strataEntry({ prefill: '1024' }))
  openCard(main, CARDS[1])
  type(textOf(main, 'prefill'), '')
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ prefill: null })
})

test('98 98d.3: a Picture reader put back to off sends null for its key', async () => {
  const { bff, main } = await strata(strataEntry({ vision: 'gpu' }), {
    modelProfile: () =>
      reply(200, modelDoc({ ...MODEL_BASE, mmproj: '/m/mmproj.gguf' })),
  })
  choose(vision(main), en('strata-vision-off'))
  fireEvent.click(saveButton(main))
  await within(main).findByText(en('save-saved'))
  const body = saves(bff)[0]!.body as { values: Record<string, unknown> }
  expect(body.values).toEqual({ vision: null })
})
