// Brief 126 (fe/briefs/126-nemochonk-web-ui.md), slice NM4b: the model profile
// page of a `nemochonk` model, and the shape table both Strata pages share.
// Names `126 NM126.n:`. The brief's new English is written here as literals.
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
import { shapeEmits, shapeFewer, shapeKv, shapeTakes } from './strataShape.ts'
import { en, fakeBff, quiet, reply, startAt, stubDialog } from './test/bff.ts'

const ID = 'strata-a'
const MODEL_PATH = `/api/profiles/model/${ID}`
const PACK = '/var/lib/private-ai/strata/packs/nemo.strata'
const TOKENIZER = '/var/lib/private-ai/strata/tokenizers/nemo'
const NATIVE = '/var/lib/private-ai/strata/models/nemo.gguf'

const HINT = {
  pack: "Required to start. The model's .strata file.\nKey: pack (flag --model)",
  native:
    "The first file of the model's GGUF. The nemochonk program reads no GGUF: clear it.\nKey: native (flag --native)",
  arch: "The model family, which selects the model card's sampling defaults. Leave it empty.\ndefault = nemochonk, the framework's.\nKey: arch",
  tokenizer:
    "Required to start. The tokenizer's folder. Name it here even when it sits beside the pack.\nKey: tokenizer",
  mmproj:
    "The model's vision .strata file. Set it to turn vision on in a configuration.\nKey: mmproj",
}
const INCOMPLETE =
  'This model profile cannot start an instance until its pack and its tokenizer folder are named.'

/** The rows, by their label; `Pack` is the brief's new one (NM126.7). */
const L = {
  shape: () => en('strata-model-shape'),
  arch: () => en('strata-model-arch'),
  pack: () => 'Pack',
  native: () => en('strata-model-native'),
  tokenizer: () => en('strata-model-tokenizer'),
  mmproj: () => en('strata-model-mmproj'),
  spec: () => en('strata-model-spec'),
}
const ABSENT = [
  'strata-model-native',
  'strata-model-ple',
  'strata-model-dense',
  'strata-model-mtp',
  'strata-model-expert',
  'strata-model-expert-save',
  'strata-model-spec',
  'strata-model-spec-min-p',
]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

async function page(values: Record<string, string>) {
  startAt(`#/profiles/model/${ID}`)
  const bff = fakeBff({
    profileNames: { server: {}, instance: {}, model: { [ID]: ID } },
    modelProfile: () =>
      reply(200, {
        id: ID,
        name: ID,
        engine: 'strata',
        engineAvailable: true,
        values,
        projectUrl: null,
        revision: 'r1',
        usedBy: [],
        tags: [],
        shadows: [],
      }),
    modelProfileSave: () => reply(200, { revision: 'r2', running: false }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en('strata-model-files') },
    { timeout: 1500 },
  )
  return { bff, main }
}

const rowOf = (main: HTMLElement, name: string) =>
  within(main).queryByRole('group', { name, hidden: true })
const group = (main: HTMLElement, name: string) =>
  within(main).getByRole('group', { name, hidden: true })
const textOf = (main: HTMLElement, name: string) =>
  within(group(main, name)).getByRole('textbox', {
    name,
    hidden: true,
  }) as HTMLInputElement
const shapeSelect = (main: HTMLElement) =>
  within(group(main, L.shape())).getByRole('combobox', {
    name: L.shape(),
  }) as HTMLSelectElement

/** What an element's aria-describedby names, as one text; a hint's lines are
 * paragraphs, so its newlines are gone. */
const describedText = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
const flat = (hint: string) => hint.replaceAll('\n', '')

const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })
const save = (main: HTMLElement) =>
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
const puts = (bff: Awaited<ReturnType<typeof page>>['bff']) =>
  bff
    .to('PUT', MODEL_PATH)
    .map((p) => (p.body as { values: Record<string, unknown> }).values)

test('126 NM126.4: the shape table: what nemochonk takes, what ram-gib and layer-split are elsewhere, what they emit, no kv', () => {
  const taken = [
    'pack',
    'max-context',
    'conversation-cache-mib',
    'conversation-cache-slots',
    'ram-gib',
    // no flag, so every shape takes them
    'gpu',
    'replicas',
    'vision',
    'arch',
    'tokenizer',
    'mmproj',
  ]
  const refused = [
    'native',
    'ple-gguf',
    'native-dense-gguf',
    'mtp',
    'expert-profile',
    'expert-profile-save',
    'spec',
    'spec-min-p',
    'kv',
    'layer-split',
    'prefill',
    'expert-cache',
    'vram-reserve-mib',
    'conversation-cache-min-free-mib',
    'mmap-experts',
    'adapt-every',
    'adapt-swaps',
    'ple-io',
    'expert-profile-learn',
  ]
  const others = ['default', 'q4_lite', 'hy4', 'inkling2']
  expect({
    taken: taken.filter((k) => shapeTakes('nemochonk', k)),
    refused: refused.filter((k) => !shapeTakes('nemochonk', k)),
    ramElsewhere: others.filter((s) => shapeTakes(s, 'ram-gib')),
    splitElsewhere: others.filter((s) => shapeTakes(s, 'layer-split')),
    emits: [
      ['ram-gib', '0'],
      ['ram-gib', '8'],
      ['ram-gib', ''],
      ['layer-split', '1,1'],
      ['layer-split', 'auto'],
      ['layer-split', ''],
    ].map(([k, v]) => shapeEmits(k!, v!)),
    kv: shapeKv('nemochonk'),
    fewer: shapeFewer('nemochonk'),
  }).toEqual({
    taken,
    refused,
    ramElsewhere: [],
    splitElsewhere: others,
    emits: [true, true, false, true, false, false],
    kv: [],
    fewer: true,
  })
})

test('126 NM126.5, NM126.6, NM126.7: on nemochonk the Shape list, the five rows in page order with their placeholders and hints, and no other row', async () => {
  const { main } = await page({ shape: 'nemochonk' })
  expect([...shapeSelect(main).options].map((o) => o.textContent)).toEqual([
    'q4_lite',
    'hy4',
    'inkling2',
    'nemochonk',
  ])
  expect(describedText(shapeSelect(main))).toContain(
    en('strata-shape-fewer', 'nemochonk'),
  )
  const rows = [L.shape(), L.arch(), L.pack(), L.tokenizer(), L.mmproj()].map(
    (name) => group(main, name),
  )
  rows.slice(1).forEach((row, i) => {
    expect(
      rows[i]!.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING,
      `row ${i + 1} follows row ${i}`,
    ).toBeTruthy()
  })
  for (const [name, placeholder, hint] of [
    [L.arch(), 'nemochonk', HINT.arch],
    [L.pack(), en('strata-model-pack-placeholder'), HINT.pack],
    [L.tokenizer(), '', HINT.tokenizer],
    [L.mmproj(), en('strata-model-mmproj-placeholder'), HINT.mmproj],
  ] as const) {
    const input = textOf(main, name)
    expect(input.getAttribute('placeholder') ?? '', name).toBe(placeholder)
    expect(describedText(input), name).toContain(flat(hint))
  }
  for (const key of ABSENT)
    expect(rowOf(main, en(key)), `${key} is absent`).toBeNull()
  expect(
    within(main).queryByRole('button', {
      name: en('strata-model-speculation'),
    }),
    'no Speculation card',
  ).toBeNull()
})

test('126 NM126.7, NM126.9: default to nemochonk keeps Pack unmarked, marks Model file, drops the empty rows, sends nothing and keeps the focus', async () => {
  const { bff, main } = await page({ pack: PACK, native: NATIVE })
  expect(textOf(main, L.pack()).value, 'the label is Pack here too').toBe(PACK)
  fireEvent.click(
    within(group(main, L.shape())).getByRole('checkbox', {
      name: en('option-default'),
    }),
  )
  const select = shapeSelect(main)
  select.focus()
  expect([...select.options].map((o) => o.textContent)).toContain('nemochonk')
  type(select, 'nemochonk')
  expect(document.activeElement).toBe(shapeSelect(main))
  const notice = en('strata-shape-not-taken', 'nemochonk')
  expect(describedText(textOf(main, L.native()))).toContain(notice)
  expect(describedText(textOf(main, L.pack()))).not.toContain(notice)
  expect(rowOf(main, en('strata-model-ple'))).toBeNull()
  expect(rowOf(main, en('strata-model-mtp'))).toBeNull()
  await quiet(bff)
  expect(puts(bff)).toEqual([])
})

test('126 NM126.8, NM126.10: a held Model file is enabled and marked; Save is refused on it, before the Draft window, and sends native null once cleared', async () => {
  const { bff, main } = await page({
    shape: 'nemochonk',
    pack: PACK,
    native: NATIVE,
    spec: '4',
  })
  const native = textOf(main, L.native())
  expect(native.disabled).toBe(false)
  const notice = en('strata-shape-not-taken', 'nemochonk')
  expect(describedText(native)).toContain(notice)
  expect(describedText(native)).toContain(flat(HINT.native))
  expect(within(main).getAllByText(notice)).toHaveLength(1)
  expect(
    within(main).getAllByText(
      en('strata-shape-not-taken-default', 'nemochonk'),
    ),
    'the Draft window has a default box',
  ).toHaveLength(1)
  type(textOf(main, L.tokenizer()), TOKENIZER)
  save(main)
  await within(main).findByText(
    en('api-strata-shape-key', 'native', 'nemochonk'),
  )
  expect(puts(bff)).toEqual([])
  expect(native.getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(document.activeElement).toBe(native))
  type(native, '')
  fireEvent.click(
    within(group(main, L.spec())).getByRole('checkbox', {
      name: en('option-default'),
      hidden: true,
    }),
  )
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(puts(bff)).toEqual([
    { native: null, spec: null, tokenizer: TOKENIZER },
  ])
})

test.each([
  ['the pack', { tokenizer: TOKENIZER }, true],
  ['the tokenizer folder', { pack: PACK }, true],
  ['nothing (no Model file)', { pack: PACK, tokenizer: TOKENIZER }, false],
])(
  '126 NM126.11: on nemochonk, with %s unnamed, the Notice is the pack and tokenizer one or absent',
  async (_n, values, there) => {
    const { main } = await page({ shape: 'nemochonk', ...values })
    expect(within(main).queryByText(INCOMPLETE) !== null).toBe(there)
    expect(
      within(main).queryByText(en('strata-model-incomplete-own')),
    ).toBeNull()
    expect(within(main).queryByText(en('strata-model-incomplete'))).toBeNull()
  },
)

test('126 NM126.12: a new profile is made in one Save of shape, pack and tokenizer, the Notice gone once both are filled', async () => {
  const { bff, main } = await page({})
  fireEvent.click(
    within(group(main, L.shape())).getByRole('checkbox', {
      name: en('option-default'),
    }),
  )
  const select = shapeSelect(main)
  expect([...select.options].map((o) => o.textContent)).toContain('nemochonk')
  type(select, 'nemochonk')
  type(textOf(main, L.pack()), PACK)
  expect(within(main).queryByText(INCOMPLETE)).not.toBeNull()
  type(textOf(main, L.tokenizer()), TOKENIZER)
  expect(within(main).queryByText(INCOMPLETE)).toBeNull()
  save(main)
  await within(main).findByText(en('save-saved'))
  expect(puts(bff)).toEqual([
    { shape: 'nemochonk', pack: PACK, tokenizer: TOKENIZER },
  ])
})
