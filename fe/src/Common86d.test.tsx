// Brief 86, slice 86d (fe/briefs/86-instance-profile-follow-ups.md, section
// 86d, criteria 86.21 to 86.27): the Common card of the instance profile's model
// entry page at `#/profiles/instance/<p>/models/<m>`. The card is first on the
// page and holds eight rows moved out of the cards that held them: each key is
// edited in one place only. The model profile page's cards are not changed.
//
// The words are read from strings/en_US.json, as the other entry suites do.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import { cardHeadingId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref } from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const STORAGE = 'pai-cards:instance-profile-entry'
const COMMON = 'instance-profile-entry-common-card'
const COMMON_INTRO =
  'What is changed most often for one entry: its context, parallel requests, batch sizes, cache types and GPUs. Everything else is in the cards below.'

/** The eight cards of the entry page after the Common card, in page order
 * (the keys strings/en_US.json names their titles by). */
const CARDS = [
  'model-profile-gpu-distribution',
  'model-profile-tensor-placement',
  'model-profile-hardware-config',
  'model-profile-resource-context',
  'model-profile-kv-cache',
  'model-profile-advanced',
  'model-profile-vision',
  'model-profile-speculative-decoding',
]

/** The ids of the cards after the Common one, as `cardHeadingId` spells them. */
const OLD_CARD_IDS = ['gpu', 'hardware', 'resource-context', 'kv-cache']

/** The nine rows the Common card holds, in the order 86.21 gives and 87.20
 * moves the layers to: the layers before the GPUs fieldset. The GPUs fieldset
 * is two rows: its `device` checkboxes, then its `tensor-split` weights. */
const COMMON_KEYS = [
  'ctx-size',
  'parallel',
  'batch-size',
  'ubatch-size',
  'cache-type-k',
  'cache-type-v',
  'n-gpu-layers',
  'device',
  'tensor-split',
]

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

const DEVICES_OF_SERVER = ['CUDA0', 'ROCm0']

beforeEach(() => {
  localStorage.clear()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The English of a key, read from strings/en_US.json as the page reads it. */
function words(key: string): string {
  return (strings as Record<string, string>)[key] ?? `[${key}]`
}

/** The text of an element with its runs of spaces folded. */
function text(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The entry's read: two GPUs checked with weights, the rest of the defaults. */
function entryDoc() {
  return instanceProfileModelEntryDoc(
    { device: 'CUDA0,ROCm0', 'tensor-split': '5,1' },
    { profile: PROFILE, server: SERVER },
  )
}

/** The entry page with its reads in and the bff quiet. `remembered` is the
 * stored layout (the closed cards), or none. */
async function loaded(options: BffOptions = {}, remembered?: string[]) {
  if (remembered !== undefined)
    localStorage.setItem(STORAGE, JSON.stringify(remembered))
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, entryDoc()),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp' },
          { enabled: undefined, usedBy: [PROFILE] },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: DEVICES_OF_SERVER })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

/** The card sections of the page, in DOM order. */
function sections(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('section.card')]
}

/** The section of the card whose heading id is `cardHeadingId(id)`. */
function cardOf(id: string): HTMLElement {
  const h3 = document.getElementById(cardHeadingId(id))
  expect(h3, `the heading of the card ${id}`).not.toBeNull()
  const section = h3!.closest<HTMLElement>('section.card')
  expect(section, `the card section of ${id}`).not.toBeNull()
  return section!
}

/** The title a card's heading reads (its toggle's text). */
function titleOf(section: HTMLElement): string {
  const h3 = section.querySelector('h3')
  return text(h3?.querySelector('button[aria-expanded]') ?? h3)
}

/** The key a control id stands for: a field's `-control`, a GPU checkbox
 * (`device`), a GPU weight (`tensor-split`); anything else is no row. */
function keyOfControl(id: string): string | undefined {
  const field = /^model-profile-(.+)-control(?:-default)?$/.exec(id)
  if (field !== null) return field[1]
  if (id.startsWith('model-profile-gpu-box-')) return 'device'
  if (id.startsWith('model-profile-gpu-weight-')) return 'tensor-split'
  return undefined
}

/** The keys of the rows a card draws, in DOM order, each once. */
function rowKeysOf(section: HTMLElement): string[] {
  const out: string[] = []
  for (const el of section.querySelectorAll<HTMLElement>('[id]')) {
    const key = keyOfControl(el.id)
    if (key !== undefined && !out.includes(key)) out.push(key)
  }
  return out
}

/** The toggle of a collapsible card's heading. */
function toggleOf(section: HTMLElement): HTMLButtonElement {
  const toggle = section.querySelector<HTMLButtonElement>(
    'h3 button[aria-expanded]',
  )
  expect(toggle, 'the heading holds the toggle').not.toBeNull()
  return toggle!
}

function isOpen(section: HTMLElement): boolean {
  return toggleOf(section).getAttribute('aria-expanded') === 'true'
}

function bar(main: HTMLElement): HTMLElement {
  const el = main.querySelector<HTMLElement>('.save-bar')
  expect(el, 'the sticky Save bar').not.toBeNull()
  return el!
}

// ── 86.24: a refusal and the remembered layout reach the card ──────────

test('86.24: a refusal naming ctx-size opens the Common card, which the user had closed, before the focus goes to the field', async () => {
  const { bff, main } = await loaded(
    {
      instanceProfileModelSave: () =>
        reply(422, {
          key: 'not-whole-number-in-range',
          field: 'ctx-size',
          args: ['ctx-size', '0', '1', '2147483647'],
        }),
    },
    ['common'],
  )
  const common = cardOf('common')
  expect(isOpen(common), 'closed by the stored layout').toBe(false)
  const ctx = document.getElementById('model-profile-ctx-size-control')
  expect(ctx, 'the ctx-size field').not.toBeNull()
  fireEvent.change(ctx!, { target: { value: '0' } })
  fireEvent.click(
    within(bar(main)).getByRole('button', { name: words('save-button') }),
  )
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
  await waitFor(() =>
    expect(isOpen(common), 'opened by the refusal').toBe(true),
  )
  expect(document.activeElement?.id, 'the focus on the field').toBe(
    'model-profile-ctx-size-control',
  )
})

test('86.24: a layout remembered before the Common card existed has no common in it, so the card opens on arrival and the card it names stays closed', async () => {
  const { main } = await loaded({}, ['gpu'])
  expect(isOpen(cardOf('common')), 'opens: not in the stored layout').toBe(true)
  expect(isOpen(cardOf('gpu')), 'the stored closed card stays closed').toBe(
    false,
  )
  expect(sections(main)[0], 'it is drawn first').toBe(cardOf('common'))
})

// ── 86.21: the card is first and holds the eight rows, each in one place ─

test('86.21: the Common card is the first card of the entry page, titled Common, before GPU distribution', async () => {
  const { main } = await loaded()
  expect(
    sections(main).map(titleOf),
    'the nine cards, Common first, then the eight in card order',
  ).toEqual([COMMON, ...CARDS].map(words))
  expect(words(COMMON), 'the title is Common').toBe('Common')
  expect(sections(main)[0]!.querySelector('h3')!.id).toBe(
    cardHeadingId('common'),
  )
})

test('86.21: the Common card holds exactly the rows of the brief, in its order: context, parallel, batch sizes, cache types, the layers (87.20) and the GPUs', async () => {
  const { main } = await loaded()
  expect(rowKeysOf(cardOf('common')), 'the Common card rows').toEqual(
    COMMON_KEYS,
  )
  expect(
    main.querySelector('#model-profile-n-gpu-layers-control'),
    'n-gpu-layers is drawn once, in the card',
  ).not.toBeNull()
})

test('86.21: each moved key sits in the Common card and in no other card: the GPU, Resource / context, KV cache and Hardware cards keep their other rows', async () => {
  const { main } = await loaded()
  for (const key of COMMON_KEYS.filter(
    (k) => k !== 'device' && k !== 'tensor-split',
  )) {
    const drawn = main.querySelectorAll(
      `#model-profile-${key}-control, #model-profile-${key}-control-default`,
    )
    expect(drawn.length, `${key} is drawn once on the page`).toBe(1)
  }
  for (const id of OLD_CARD_IDS) {
    const keys = rowKeysOf(cardOf(id))
    expect(keys.length, `${id} keeps a row of its own`).toBeGreaterThan(0)
    for (const key of COMMON_KEYS) {
      expect(keys, `${id} no longer holds ${key}`).not.toContain(key)
    }
  }
  expect(
    rowKeysOf(cardOf('gpu')),
    'the GPU card keeps the Split mode select',
  ).toContain('split-mode')
})

// ── 86.22: the strings and the intro ───────────────────────────────────

test('86.22: strings/en_US.json holds the Common card title and its intro, with the English of the brief', () => {
  const english = strings as Record<string, string>
  expect(english[COMMON], 'the card title').toBe('Common')
  expect(
    english['instance-profile-entry-common-intro'],
    'the intro of the card',
  ).toBe(COMMON_INTRO)
})

test('86.22: the Common card draws its intro as one paragraph under its heading and has no About', async () => {
  const { main } = await loaded()
  const common = cardOf('common')
  expect(
    [...common.querySelectorAll('p')].map(text),
    'the intro is one paragraph of the card',
  ).toContain(COMMON_INTRO)
  expect(
    within(common).queryByRole('button', {
      name: `${words('field-about')} ${words(COMMON)}`,
    }),
    'the Common card has no About',
  ).toBeNull()
  expect(main.contains(common), 'the card is on the page').toBe(true)
})

// ── 86.24: the jump list reads Common first ────────────────────────────

test('86.24: the jump list lists Common first, then the eight cards in card order', async () => {
  const { main } = await loaded()
  const list = main.querySelector<HTMLElement>('[id$="jump-list"]')
  expect(list, 'the entry page has its jump list').not.toBeNull()
  expect(
    [...list!.querySelectorAll('button')].map(text),
    'the ten jumps of the nine cards',
  ).toEqual([COMMON, ...CARDS].map(words))
  expect(cardHeadingId('common')).toBe('model-profile-card-common')
})

// ── 86.25: a value saved from the card is sent as before ───────────────

test('86.25: a context typed in the Common card is sent by Save as ctx-size, and the bar says it saved', async () => {
  const { bff, main } = await loaded()
  const ctx = document.getElementById('model-profile-ctx-size-control')
  expect(ctx, 'the ctx-size field of the Common card').not.toBeNull()
  expect(cardOf('common').contains(ctx), 'it is in the Common card').toBe(true)
  fireEvent.change(ctx!, { target: { value: '16384' } })
  fireEvent.click(
    within(bar(main)).getByRole('button', { name: words('save-button') }),
  )
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
  const body = bff.to('PUT', ENTRY)[0]!.body as {
    values: Record<string, unknown>
  }
  expect(body.values['ctx-size'], 'the edit from the Common card').toBe('16384')
  expect(
    text(within(bar(main)).getByRole('status')),
    'the bar says it saved',
  ).toBe(words('save-saved'))
})

// ── 86.22b: where the GPU sentences go ─────────────────────────────────

/** The English of 86.22b, pinned here so a stale strings file fails by name. */
const GPU_INTRO =
  'How this model is split across the GPUs. Which GPUs, and how much each holds, are set in Common.'
/** The intro as strings/en_US.json holds it from 87.22: `{0}` is the link. */
const GPU_INTRO_TEMPLATE =
  'How this model is split across the GPUs. Which GPUs, and how much each holds, are set in {0}.'
/** The devices sentence, as 86.22b keeps it (unchanged), for the server profile. */
const DEVICES_OF = 'The devices of the server profile office-server.'
const GPU_FIELDSET = 'model-profile-gpu-devices'

/** The elements a fieldset names in its `aria-describedby`, in that order. */
function describedBy(el: Element): HTMLElement[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id))
    .filter((found): found is HTMLElement => found !== null)
}

test('86.22b.1: the devices sentence is the hint of the GPUs fieldset in the Common card, under its legend and named by its aria-describedby', async () => {
  const { main } = await loaded()
  const common = cardOf('common')
  const fieldset = common.querySelector<HTMLElement>(`#${GPU_FIELDSET}`)
  expect(fieldset, 'the GPUs fieldset is in the Common card').not.toBeNull()
  const legend = fieldset!.querySelector('legend')
  expect(legend, 'the fieldset has its legend').not.toBeNull()
  const hint = describedBy(fieldset!).find((el) => text(el) === DEVICES_OF)
  expect(
    hint,
    'the fieldset names the devices sentence in its aria-describedby',
  ).toBeDefined()
  expect(fieldset!.contains(hint!), 'the hint sits in the fieldset').toBe(true)
  expect(
    legend!.compareDocumentPosition(hint!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the hint is under the legend',
  ).toBeTruthy()
  expect(main.contains(common), 'the card is on the page').toBe(true)
})

test('86.22b.1: the devices sentence is in no intro: not the Common card intro, not the GPU card', async () => {
  await loaded()
  expect(
    text(cardOf('common').querySelector('.intro')),
    'the Common intro is its own sentence only',
  ).not.toContain(DEVICES_OF)
  expect(
    text(cardOf('gpu')),
    'the GPU card holds no devices sentence',
  ).not.toContain(DEVICES_OF)
})

test('86.22b.2: the GPU card intro is the new English alone, one paragraph', async () => {
  await loaded()
  const gpu = cardOf('gpu')
  const intros = gpu.querySelectorAll('.intro')
  expect(intros.length, 'one intro paragraph on the GPU card').toBe(1)
  expect(
    text(intros[0]),
    'the intro is the new English, with nothing joined to it',
  ).toBe(GPU_INTRO)
})

test('86.22b.2 (87.22): strings/en_US.json holds the new English of the GPU intro, under the same key, with the link word in its place', () => {
  const english = strings as Record<string, string>
  expect(
    english['instance-profile-entry-gpu-intro'],
    'the value of the key the GPU card intro reads',
  ).toBe(GPU_INTRO_TEMPLATE)
})

test('86.22b.3: the GPU card keeps its About; the Common card has none', async () => {
  const { main } = await loaded()
  const aboutName = `${words('field-about')} ${words('model-profile-gpu-distribution')}`
  expect(
    within(cardOf('gpu')).getByRole('button', { name: aboutName }),
    'the GPU card has its About',
  ).toBeTruthy()
  expect(
    within(cardOf('common')).queryByRole('button', { name: aboutName }),
    'the Common card has no About for the GPU card',
  ).toBeNull()
  expect(main.contains(cardOf('gpu')), 'the GPU card is on the page').toBe(true)
})

// ── 86.22b (review): the devices sentence waits for the names ──────────

test('86.22b.1 (review): while the names read is pending, the GPUs fieldset shows no devices hint and no broken sentence, its aria-describedby names no missing id; once the names arrive the hint shows', async () => {
  let release: (r: Response) => void = () => {}
  const pending = new Promise<Response>((resolve) => {
    release = resolve
  })
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () => reply(200, entryDoc()),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp' },
          { enabled: undefined, usedBy: [PROFILE] },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: DEVICES_OF_SERVER })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames: () => pending,
  })
  render(<App />)
  await waitFor(() =>
    expect(document.getElementById(cardHeadingId('common'))).not.toBeNull(),
  )
  await quiet(bff)
  const fieldset = cardOf('common').querySelector<HTMLElement>(
    `#${GPU_FIELDSET}`,
  )
  expect(fieldset, 'the GPUs fieldset is in the Common card').not.toBeNull()
  expect(
    document.getElementById(`${GPU_FIELDSET}-hint`),
    'no devices hint while the first names read is awaited',
  ).toBeNull()
  expect(
    text(fieldset),
    'no broken devices sentence while the names are pending',
  ).not.toContain('The devices of the server profile')
  for (const id of (fieldset!.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter((id) => id !== '')) {
    expect(
      document.getElementById(id),
      `aria-describedby names ${id}, which is in the page`,
    ).not.toBeNull()
  }
  release(
    reply(200, {
      server: { [SERVER]: SERVER },
      instance: { [PROFILE]: 'Office profile' },
      model: { [MODEL]: 'Qwen3 27B' },
    }),
  )
  const hint = await waitFor(() => {
    const el = document.getElementById(`${GPU_FIELDSET}-hint`)
    expect(el, 'the devices hint once the names answer').not.toBeNull()
    return el!
  })
  expect(text(hint), 'the devices sentence with the server name').toBe(
    DEVICES_OF,
  )
})
