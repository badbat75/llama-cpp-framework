// Brief 26, slice IP6c, the page half (fe/briefs/26-instance-profiles.md,
// section 4): the model entry page at `#/profiles/instance/<p>/models/<m>`,
// 26.9 (the head), 26.10 (the cards) and 26.11 (the Save bar).
//
// The head (26.9) is the back link, the h1 of the model id, the summary line
// naming the instance profile and the server profile as links, and the link to
// the model profile; a 404 leaves `instance-profile-entry-missing` with the
// back link and no form.
//
// The cards (26.10) are the model profile page's cards filtered to
// `checks::PLACEMENT_KEYS`: the eight that keep one, in the model page's order,
// the three left with none not drawn, and no field, note or intro of a key that
// stayed on the model profile page. A rule that names a model profile key
// (`mmproj`, `model-draft`) reads the model profile document, which this page
// does not save. The GPU list and every device select are the server profile's
// `Devices` of this instance profile, and the hint names that profile
// (`instance-profile-entry-devices-of`).
//
// The Save bar (26.11) has Discard and Save changes and no Delete; Save is a
// `PUT .../models/{m}` of the values (null for a cleared key) with the
// revision; a refusal with a `field` goes under that field and the rest in the
// bar's alert with the model profile save's keys and texts; 409
// `stale-revision` reads the entry again and keeps the edits (brief 41: the
// rebase, `save-rebased` or `save-rebased-clash`, pinned in Rebase41.test.tsx;
// section 3 of this test's header); a save answering `running` leaves the offer
// of 26.12 in the bar.
//
// The IP6b review's notes that reach this page are pinned here too: R9, the
// device rule of an instance profile entry speaks with
// `api-instance-profile-device-outside` and its three args (model, key,
// device), and R11, `api-no-model-profile-named` is one entry of
// strings/en_US.json, not two.
//
// The IP6c review's notes on the cards are pinned here too: R12, the GPU card's
// intro speaks for the entry (`instance-profile-entry-gpu-intro`, the entry is
// not saved to models.ini), and R13 as withdrawn: the Draft model group's label
// stays on the entry (`model-profile-draft-model-group`, its text unchanged)
// with its four rows under it.
//
// What jsdom cannot see is left to the designer's `fe/ux` run: the state this
// slice adds, `instance-profile-entry`, in `fe/ux/check.js` (the bar sticky at
// the bottom of a long form, the cards at 320 px, no word broken in two).
//
// The words are read from strings/en_US.json, as the IP6a review's R4 does: a
// key the slice has not added reads as the key in brackets, so a section test
// fails on the page it cannot find and the strings test at the end names the
// missing key. The fake bff's EN map carries the six sentences section 3 and
// section 4 give, which `1a strings` in App.test.tsx pins against the file.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { cardHeadingId, fieldId } from './ModelProfileCards.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  deferred,
  fakeBff,
  instanceProfileModelEntryDoc,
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

// ── The fixture ─────────────────────────────────────────────────────────

/** The pair every test opens, and its routes (IP4's paths). */
const PROFILE = 'office'
const MODEL = MODEL_PROFILE_ID
const SERVER = 'office-server'
const ENTRY = `/api/profiles/instance/${PROFILE}/models/${encodeURIComponent(MODEL)}`
const SERVER_READ = `/api/profiles/server/${SERVER}`
const DEVICES_READ = '/api/node/devices'

/** The entry's read: the contract's body (IP4), over `values` and `extra`. Its
 *  `values` hold placement keys only; `model-draft` and `mmproj` are the model
 *  profile's, which the page reads by itself (26.10). */
function entryDoc(
  values: Record<string, string | null> = {},
  extra: Record<string, unknown> = {},
) {
  return instanceProfileModelEntryDoc(values, {
    profile: PROFILE,
    server: SERVER,
    ...extra,
  })
}

/** The instance profile of the pair, for the app's own reads (the nav, the
 *  page the back link leads to). */
const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    server: SERVER,
    models: [MODEL],
    usedBy: ['default'],
  },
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

/** The server profile of this instance profile: two of the node's three GPUs.
 *  The fake's probe (`DEVICES`) names CUDA0, ROCm0 and Vulkan0, so the
 *  filtering shows on the page: Vulkan0 is outside. */
const DEVICES_OF_SERVER = ['CUDA0', 'ROCm0']

/** The model profile of the pair, over `values`: the keys 26.10's rules read. */
function modelDoc(values: Record<string, string> = {}) {
  return modelProfileDoc(
    {
      'spec-type': 'draft-mtp',
      ...values,
    },
    { enabled: undefined, usedBy: [PROFILE] },
  )
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The English of a key, read from strings/en_US.json as the page reads it. */
function words(key: string, ...args: string[]): string {
  const english = (strings as Record<string, string>)[key] ?? `[${key}]`
  let out = english
  args.forEach((a, i) => {
    out = out.replace(`{${i}}`, a)
  })
  return out
}

/** The app on the entry page. Every read the page needs answers by default:
 *  its own, the model profile's, the model file's, the server profile's (the
 *  devices) and the probe. */
function open(options: BffOptions = {}) {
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
async function loaded(options: BffOptions = {}) {
  const r = open(options)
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

/** The `role="alert"` of `root` holding `wanted`. */
function alertOf(root: HTMLElement, wanted: string): HTMLElement {
  const el = within(root).getByText(wanted)
  const alert = el.closest('[role="alert"]')
  expect(alert, `${wanted}: in a role="alert"`).not.toBeNull()
  return alert as HTMLElement
}

/** What a control says about itself: the texts of its `aria-describedby`. */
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

/** The cards' titles, in page order. A descendant, not a child: the cards
 *  with a card About sit their h3 in the `.card-heading` row (Card.tsx, 22
 *  D4.31 review A2), the way the model page's GPU and Tensor cards do, so a
 *  child selector would miss the two (the HearthAssets census' shape). */
function cardTitles(main: HTMLElement): string[] {
  // 23 K.1: a card's h3 holds the toggle (its title) and, beside it, the
  // card's About: the title is the toggle's text.
  return [...main.querySelectorAll('.card h3')].map((h) =>
    text(h.querySelector('button[aria-expanded]') ?? h),
  )
}

/** The jump list, wherever the page puts it, and its titles in order. */
function jumpTitles(main: HTMLElement): string[] {
  const lists = [...main.querySelectorAll('[id$="jump-list"]')]
  expect(lists, 'the page has one jump list').toHaveLength(1)
  return [...lists[0]!.querySelectorAll('button')].map((b) => text(b))
}

/** The GPUs fieldset's rows, by the id of each row's checkbox. */
function gpuRowIds(main: HTMLElement): string[] {
  return [
    ...main.querySelectorAll<HTMLInputElement>(
      'input[id^="model-profile-gpu-box-"]',
    ),
  ].map((box) => box.id.slice('model-profile-gpu-box-'.length))
}

/** A field's control, by the key of its row (`ModelProfileCards.tsx`). */
function controlOf(key: string): HTMLElement | null {
  return document.getElementById(`${fieldId(key)}-control`)
}

function boxOf(key: string): HTMLInputElement {
  const el = controlOf(key)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  expect(el!.tagName, `${key}: its input`).toBe('INPUT')
  return el as HTMLInputElement
}

/** The Default box of a number field (`Field.tsx`: `<id>-box`). A rule that
 *  locks the field disables the box; the box, when ticked, disables its
 *  input. So the box reads the rule, the input reads the box: a boxed field
 *  whose key the file lacks has its input disabled by the design, rule
 *  locked or not. */
function defaultBoxOf(key: string): HTMLInputElement {
  const el = document.getElementById(`${fieldId(key)}-box`)
  expect(el, `#${fieldId(key)}-box`).not.toBeNull()
  return el as HTMLInputElement
}

function selectOf(key: string): HTMLSelectElement {
  const el = controlOf(key)
  expect(el, `#${fieldId(key)}-control`).not.toBeNull()
  expect(el!.tagName, `${key}: its select`).toBe('SELECT')
  return el as HTMLSelectElement
}

function typeInto(el: HTMLInputElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The sticky Save bar, its status line, its alerts and its buttons. */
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

function barStatus(main: HTMLElement): HTMLElement {
  const el = within(bar(main)).getByRole('status')
  return el
}

function saveButton(main: HTMLElement): HTMLElement {
  return within(bar(main)).getByRole('button', { name: words('save-button') })
}

async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  press(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', ENTRY)).toHaveLength(1))
}

/** The whole body of the n-th PUT of the entry. */
function sentSave(
  bff: ReturnType<typeof fakeBff>,
  n = 1,
): Record<string, unknown> {
  const calls = bff.to('PUT', ENTRY)
  expect(calls.length, `the page sent ${n} save`).toBeGreaterThanOrEqual(n)
  return calls[n - 1]!.body as Record<string, unknown>
}

/** The elements of `root` whose whole text is `wanted`, the deepest ones: a name
 *  inside a link splits the sentence over text nodes, so a text query no longer
 *  finds it (118 RC118.3). */
function wholeAll(
  root: HTMLElement,
  wanted: string,
  selector = '*',
): HTMLElement[] {
  const norm = (el: Element) =>
    (el.textContent ?? '').replace(/\s+/g, ' ').trim()
  return [...root.querySelectorAll<HTMLElement>(selector)].filter(
    (el) =>
      norm(el) === wanted && ![...el.children].some((c) => norm(c) === wanted),
  )
}

/** The links of an element: their text and href, in order. */
function linksOf(el: Element): [string, string | null][] {
  return [...el.querySelectorAll('a')].map((a) => [
    a.textContent ?? '',
    a.getAttribute('href'),
  ])
}

/** The bar's restart offer buttons, in order. */
function offerButtons(root: HTMLElement): HTMLButtonElement[] {
  return within(root).queryAllByRole('button', {
    name: /^Restart /,
  }) as HTMLButtonElement[]
}

function statusOf(root: HTMLElement, wanted: string): HTMLElement {
  const el = wholeAll(root, wanted)[0]
  expect(el, `${wanted}: found by its whole text`).toBeTruthy()
  const status = el!.closest('[role="status"]')
  expect(status, `${wanted}: in a status line`).not.toBeNull()
  return status as HTMLElement
}

// ── 26.9: the head ─────────────────────────────────────────────────────

test('26.9: the head is the back link to the instance profile, the h1 of the model id, the summary naming the instance profile and the server profile as links, and the link to the model profile', async () => {
  const { main } = await loaded()
  const back = within(main).getByRole('link', {
    name: words('instance-profile-entry-back', PROFILE),
  })
  expect(
    back.getAttribute('href'),
    'the back link goes to the instance profile',
  ).toBe(instanceProfileHref(PROFILE))
  within(main).getByRole('heading', { level: 1, name: MODEL })
  const summary = main.querySelector('#instance-profile-entry-summary')
  expect(summary, 'the summary line').not.toBeNull()
  // 88.19: the sentence names the original model first (plain text), then the
  // instance profile and the server profile (both links).
  expect(text(summary), 'the sentence, with the names').toBe(
    words('instance-profile-entry-summary', MODEL, PROFILE, SERVER),
  )
  expect(
    text(within(summary as HTMLElement).getByRole('link', { name: PROFILE })),
    'the instance profile is a link, named by its id',
  ).toBe(PROFILE)
  expect(
    within(summary as HTMLElement)
      .getByRole('link', { name: PROFILE })
      .getAttribute('href'),
  ).toBe(instanceProfileHref(PROFILE))
  expect(
    text(within(summary as HTMLElement).getByRole('link', { name: SERVER })),
    'the server profile is a link, named by its id',
  ).toBe(SERVER)
  expect(
    within(summary as HTMLElement)
      .getByRole('link', { name: SERVER })
      .getAttribute('href'),
  ).toBe(serverProfileHref(SERVER))
  // 85.3: the model profile link sits in the split paragraph, named by the model.
  const split = main.querySelector('#instance-profile-entry-split')
  expect(split, 'the split paragraph is on the page').not.toBeNull()
  const model = within(split as HTMLElement).getByRole('link', { name: MODEL })
  expect(
    model.getAttribute('href'),
    'the model profile link goes to the model profile page',
  ).toBe(modelProfileHref(MODEL))
})

test('26.9: a 404 leaves instance-profile-entry-missing with the back link, and no cards and no Save bar', async () => {
  // 28 V2b.2: a 404 leaves the h1 the model profile's kind heading, not the name.
  const r = open({
    instanceProfileModelEntry: () =>
      reply(404, { key: 'no-instance-profile-model', args: [PROFILE, MODEL] }),
  })
  const main = r.main
  await within(main).findByRole('heading', {
    level: 1,
    name: words('instance-profile-entry-heading'),
  })
  await quiet(r.bff)
  expect(
    text(
      within(main).getByText(
        words('instance-profile-entry-missing', MODEL, PROFILE),
      ),
    ),
    'the page says the model is not in the profile',
  ).toBe(words('instance-profile-entry-missing', MODEL, PROFILE))
  expect(
    within(main)
      .getByRole('link', {
        name: words('instance-profile-entry-back', PROFILE),
      })
      .getAttribute('href'),
    'with the way back',
  ).toBe(instanceProfileHref(PROFILE))
  expect(main.querySelectorAll('.card'), 'no cards').toHaveLength(0)
  expect(main.querySelector('.save-bar'), 'no Save bar').toBeNull()
})

// ── 26.10: the cards ────────────────────────────────────────────────────

/** The eight cards that keep a placement key, in the model page's order
 *  (26.10), and the three that keep none. */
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
const NO_PLACEMENT = [
  'model-profile-embeddings',
  'model-profile-chat-reasoning',
  'model-profile-sampling-overrides',
]

/** The keys of the rows and notes the model profile page draws that are NOT in
 *  `PLACEMENT_KEYS` (the mirror of `checks::PLACEMENT_KEYS` and
 *  `checks::MODEL_PROFILE_STAY_KEYS`, read off `ModelProfileCards.tsx`): this
 *  page draws no field, note or intro of any of them. */
const NOT_ON_ENTRY = [
  'backend-sampling',
  'cache-reuse',
  'chat-template-kwargs',
  'draft-cache-note',
  'draft-file-off-note',
  'draft-model',
  'embeddings',
  'image-max-tokens',
  'image-min-tokens',
  'image-tokens-note',
  'jinja',
  'min-p',
  'mmproj',
  'moe-dense-note',
  'moe-reading-note',
  'n-predict',
  'ngram-map-k',
  'ngram-map-k4v',
  'ngram-mod',
  'ngram-simple',
  'output-budget-note',
  'pooling',
  'prefill-assistant',
  'presence-penalty',
  'reasoning',
  'reasoning-budget',
  'reasoning-budget-message',
  'reasoning-effort',
  'reasoning-format',
  'reasoning-preserve',
  'repeat-penalty',
  'spec-draft-n-max',
  'spec-draft-n-min',
  'spec-draft-p-min',
  'spec-ngram-map-k-size-m',
  'spec-ngram-map-k-size-n',
  'spec-ngram-map-k4v-min-hits',
  'spec-ngram-map-k4v-size-m',
  'spec-ngram-map-k4v-size-n',
  'spec-ngram-mod-n-match',
  'spec-ngram-mod-n-max',
  'spec-ngram-mod-n-min',
  'spec-ngram-simple-size-m',
  'spec-ngram-simple-size-n',
  'temp',
  'top-k',
  'top-p',
]

/** One key the eight cards keep, so a card is shown to hold its fields and not
 *  only to hide the other's. */
const ONE_KEY_PER_CARD: Record<string, string> = {
  // 86.21: the Common card holds ctx-size, cache-type-k and n-gpu-layers; the
  // cards they left keep the rows named here.
  'instance-profile-entry-common-card': 'ctx-size',
  'model-profile-gpu-distribution': 'split-mode',
  'model-profile-tensor-placement': 'override-tensor',
  'model-profile-hardware-config': 'fit',
  'model-profile-resource-context': 'kv-unified',
  'model-profile-kv-cache': 'flash-attn',
  'model-profile-advanced': 'load-on-startup',
  'model-profile-vision': 'mmproj-device',
  'model-profile-speculative-decoding': 'spec-draft-n-ubatch',
}

test('26.10 (86.21 amends it): the Common card first, then the eight that keep a placement key, in the model page order, the three left with none are not drawn, and the jump list reads the same nine', async () => {
  const { main } = await loaded()
  const titles = ['instance-profile-entry-common-card', ...CARDS].map((key) =>
    words(key),
  )
  expect(cardTitles(main), 'the nine cards, in this order').toEqual(titles)
  expect(jumpTitles(main), 'the jump list of the same nine').toEqual(titles)
  for (const key of NO_PLACEMENT) {
    expect(
      within(main).queryByRole('heading', { level: 3, name: words(key) }),
      `${key}: no card of a key that stayed`,
    ).toBeNull()
  }
})

test('26.10: every card keeps a field of its own, and no card draws a field, a note or an intro of a key that stayed on the model profile page', async () => {
  const { main } = await loaded()
  for (const [title, key] of Object.entries(ONE_KEY_PER_CARD)) {
    const c = card(main, title)
    const found =
      c.querySelector(`[id^="${fieldId(key)}"]`) ??
      // The GPUs list and the rules list name themselves by the card's own key.
      (key === 'override-tensor'
        ? c.querySelector('#model-profile-ot-rules')
        : null)
    expect(found, `${title}: keeps a field of ${key}`).not.toBeNull()
  }
  for (const key of NOT_ON_ENTRY) {
    for (const suffix of ['', '-control', '-error', '-hint']) {
      expect(
        document.getElementById(`${fieldId(key)}${suffix}`),
        `${key}: no field, note or intro of a key that stayed`,
      ).toBeNull()
    }
  }
})

test('26.10: the Vision card and the draft group read mmproj and model-draft from the model profile document, which this page does not save', async () => {
  // The model profile has neither: the Vision card says so and its controls are
  // switched off, and the draft group is off with its note.
  // No drafter named: the model profile's spec-type holds n-gram entries only.
  // A `draft-` entry alone switches the group on (DR1), so the default doc
  // would not be off.
  const off = await loaded({
    modelProfile: () => reply(200, modelDoc({ 'spec-type': 'ngram-mod' })),
  })
  const vision = card(off.main, 'model-profile-vision')
  expect(
    text(vision.querySelector('.intro')),
    'the card keeps its needsFile note, read from the model profile',
  ).toBe(words('model-profile-vision-off'))
  expect(
    boxOf('mmproj-offload').disabled,
    'no MMProj: Vision on GPU is switched off',
  ).toBe(true)
  const specOff = card(off.main, 'model-profile-speculative-decoding')
  expect(text(specOff), 'the draft group names the reason it is off').toContain(
    words('model-profile-draft-group-off'),
  )
  // The rule's lock reads the box, not the input: the key is absent from the
  // entry, so the Default box is ticked and the input is disabled by the
  // design of a boxed field (Field.tsx: `disabled || ticked`), rule locked or
  // not. Only the box tells the rule.
  expect(
    defaultBoxOf('spec-draft-n-ubatch').disabled,
    'no draft: the group is off',
  ).toBe(true)
  cleanup()
  // The model profile has both: the same page reads them and switches the two
  // on, with no note. The entry's own values carry neither key.
  const on = await loaded({
    modelProfile: () =>
      reply(
        200,
        modelDoc({
          mmproj: '/m/mmproj-Qwen3-27B-F16.gguf',
          'model-draft': '/m/Qwen3-27B-draft-Q4_K_M.gguf',
        }),
      ),
  })
  expect(
    card(on.main, 'model-profile-vision').querySelector('.intro'),
    'the note is gone',
  ).toBeNull()
  expect(
    boxOf('mmproj-offload').disabled,
    'the model profile has an MMProj: Vision on GPU works',
  ).toBe(false)
  expect(
    card(on.main, 'model-profile-speculative-decoding').querySelector('.intro')
      ?.textContent ?? '',
    'the draft group is on',
  ).not.toContain(words('model-profile-draft-group-off'))
  expect(
    defaultBoxOf('spec-draft-n-ubatch').disabled,
    'the draft model switches the group on: the rule no longer locks the field',
  ).toBe(false)
})

test('26.10 (38 F.8, reviewer): a model profile with only hf-repo-draft set switches the entry draft group on: no group-off note, the draft rows enabled', async () => {
  const { main } = await loaded({
    modelProfile: () =>
      reply(
        200,
        modelDoc({ 'hf-repo-draft': 'ggml-org/gemma-3-1b-it-GGUF:Q4_K_M' }),
      ),
  })
  expect(
    card(main, 'model-profile-speculative-decoding').querySelector('.intro')
      ?.textContent ?? '',
    'the draft group is on',
  ).not.toContain(words('model-profile-draft-group-off'))
  expect(
    defaultBoxOf('spec-draft-n-ubatch').disabled,
    'a draft repo switches the group on, as a draft file does',
  ).toBe(false)
})

test('26.10, IP6c review R13 withdrawn: the entry draws the Draft model group label, its text of brief 43 1.2, with its four rows under it', async () => {
  // R13 withdrawn (2026-11-28): the label names the draft kinds that the four
  // rows of the group apply to, and that stays true of the entry, so the label
  // stays here with its key `model-profile-draft-model-group`, its text now `Draft model`.
  // The words are the literal, not `words(key)`: the page and this test read
  // the same file, so only a literal reddens a rewritten text.
  // Brief 43 1.2: the heading is `Draft model`; the four drafter types moved
  // into the card's intro.
  const LABEL = 'Draft model'
  expect(
    words('model-profile-draft-model-group'),
    'the key of 26.10 keeps the text it has today',
  ).toBe(LABEL)
  const { main } = await loaded()
  const spec = card(main, 'model-profile-speculative-decoding')
  const h4 = within(spec).getByRole('heading', { level: 4, name: LABEL })
  expect(text(h4), 'the label the card draws, in its words').toBe(LABEL)
  const id = h4.getAttribute('id') ?? ''
  expect(id, 'the label carries an id').not.toBe('')
  const box = spec.querySelector(`[role="group"][aria-labelledby="${id}"]`)
  expect(box, `the group box the label names (#${id})`).not.toBeNull()
  // The four rows of the brief, all under that label, in the brief's order: the
  // three fields by their controls, the note by the text of its key.
  const note = [...box!.querySelectorAll('p')].find(
    (p) => text(p) === words('model-profile-draft-cache-note'),
  )
  expect(
    note,
    'the draft cache note, the row of key draft-cache-note',
  ).toBeTruthy()
  const rows = [
    controlOf('spec-draft-n-ubatch'),
    note!,
    controlOf('spec-draft-type-k'),
    controlOf('spec-draft-type-v'),
  ]
  const names = [
    'spec-draft-n-ubatch',
    'draft-cache-note',
    'spec-draft-type-k',
    'spec-draft-type-v',
  ]
  let before: Element = h4
  rows.forEach((el, i) => {
    expect(el, `${names[i]}: the row is drawn`).not.toBeNull()
    expect(box!.contains(el!), `${names[i]}: the row sits in the box`).toBe(
      true,
    )
    expect(
      before.compareDocumentPosition(el!) & Node.DOCUMENT_POSITION_FOLLOWING,
      `${names[i]}: under the label and after ${i === 0 ? 'the label' : names[i - 1]}`,
    ).toBeTruthy()
    before = el!
  })
  // The rows of the group that stayed with the model profile are not under it.
  for (const key of [
    'spec-draft-n-max',
    'spec-draft-p-min',
    'spec-draft-n-min',
  ]) {
    expect(controlOf(key), `${key}: stays on the model profile page`).toBeNull()
  }
})

test('26.10, IP6c review R12, 86.22b: the GPU card intro speaks for the entry alone, and the sentence naming the server profile is not in it', async () => {
  const { main } = await loaded()
  const gpu = card(main, 'model-profile-gpu-distribution')
  const intro = text(gpu.querySelector('.intro'))
  expect(intro, 'the GPU card intro is the entry intro, alone').toBe(
    words('instance-profile-entry-gpu-intro').replace(
      '{0}',
      words('instance-profile-entry-gpu-intro-link'),
    ),
  )
  expect(
    text(gpu),
    'the sentence naming the server profile is the Common card hint, not the GPU card',
  ).not.toContain(words('instance-profile-entry-devices-of', SERVER))
  expect(
    intro,
    'the entry is saved to the instance profile: the intro says no models.ini',
  ).not.toMatch(/models\.ini/)
})

test('26.10: the GPU list and every device select are the server profile of this instance profile, and the hint names it', async () => {
  const { bff, main } = await loaded()
  expect(
    gpuRowIds(main),
    'the GPUs list is the server profile Devices, and names no GPU outside it',
  ).toEqual(DEVICES_OF_SERVER)
  expect(
    [...selectOf('mmproj-device').options].map((o) => o.value),
    'the Vision GPU select lists the same devices',
  ).toEqual(['', 'none', ...DEVICES_OF_SERVER])
  expect(
    [...selectOf('device-draft').options].map((o) => o.value),
    'the Draft device select lists the same devices',
  ).toEqual(['', ...DEVICES_OF_SERVER])
  expect(
    text(card(main, 'instance-profile-entry-common-card')),
    '86.22b: the hint of the GPUs fieldset in the Common card names the server profile the list comes from',
  ).toContain(words('instance-profile-entry-devices-of', SERVER))
  await waitFor(() =>
    expect(
      bff.to('GET', SERVER_READ).length,
      'the list is read from this instance profile server profile',
    ).toBe(1),
  )
  expect(
    bff.to('GET', DEVICES_READ).length,
    'and from the node probe, as on the model page',
  ).toBe(1)
})

test('26.10: the jump list reaches a card and the card About toggles, as on the model profile page', async () => {
  const { main } = await loaded()
  const list = main.querySelector('[id$="jump-list"]')!
  const jump = within(list as HTMLElement).getByRole('button', {
    name: words('model-profile-kv-cache'),
  })
  press(jump)
  expect(
    document.activeElement?.id,
    'the jump moves the focus to the card heading',
  ).toBe(cardHeadingId('kv-cache'))
  const about = within(card(main, 'model-profile-gpu-distribution')).getByRole(
    'button',
    {
      name: `${words('field-about')} ${words('model-profile-gpu-distribution')}`,
    },
  )
  const hintId = about.getAttribute('aria-controls')
  expect(hintId, 'the card About names its panel').toBeTruthy()
  expect(about.getAttribute('aria-expanded'), 'closed').toBe('false')
  press(about)
  expect(about.getAttribute('aria-expanded'), 'open').toBe('true')
  const panel = document.getElementById(hintId!)
  expect(
    text(panel),
    'the panel is the card About words the model page has today, moved',
  ).toContain(
    words('model-profile-gpu-distribution-about')
      .split('\n')
      .map((line) => line.trim())
      .find((line) => line !== '')!,
  )
  press(about)
  expect(about.getAttribute('aria-expanded'), 'closed again').toBe('false')
})

// ── 26.11: the Save bar ────────────────────────────────────────────────

test('26.11: the bar has Discard and Save changes, and no Delete', async () => {
  const { main } = await loaded()
  const b = bar(main)
  expect(
    within(b).getByRole('button', { name: words('save-discard') }),
    'Discard',
  ).toBeTruthy()
  expect(
    within(b).getByRole('button', { name: words('save-button') }),
    'Save changes',
  ).toBeTruthy()
  expect(
    within(b).queryByRole('button', { name: words('model-profile-delete') }),
    'the entry is removed on the profile page, so the bar has no Delete',
  ).toBeNull()
  expect(
    text(barStatus(main)),
    'a page with nothing to save says nothing',
  ).toBe('')
})

test('26.11: Save sends PUT of the values with the edit, null for a cleared key, and the revision of the read', async () => {
  const { bff, main } = await loaded()
  typeInto(boxOf('ctx-size'), '16384')
  typeInto(boxOf('n-gpu-layers'), '')
  await save(main, bff)
  const body = sentSave(bff)
  expect(body.revision, 'the save carries the revision the read gave').toBe(
    entryDoc().revision,
  )
  expect((body.values as Record<string, unknown>)['ctx-size'], 'the edit').toBe(
    '16384',
  )
  expect(
    (body.values as Record<string, unknown>)['n-gpu-layers'],
    'a cleared key is null',
  ).toBeNull()
  expect(
    (body.values as Record<string, unknown>)['cache-type-k'],
    'a key not touched keeps the value the read gave',
  ).toBe('f16')
  expect(text(barStatus(main)), 'the bar says it saved').toBe(
    words('save-saved'),
  )
})

test('26.11: a refusal with a field goes under that field, marked, and the bar says nothing', async () => {
  const sentence = words(
    'api-not-whole-number-in-range',
    'ctx-size',
    '0',
    '1',
    '2147483647',
  )
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'not-whole-number-in-range',
        field: 'ctx-size',
        args: ['ctx-size', '0', '1', '2147483647'],
      }),
  })
  const ctx = boxOf('ctx-size')
  typeInto(ctx, '0')
  await save(main, bff)
  await waitFor(() =>
    expect(ctx.getAttribute('aria-invalid'), 'the field is marked').toBe(
      'true',
    ),
  )
  expect(described(ctx), 'the field error is its description').toContain(
    sentence,
  )
  expect(barAlertTexts(main), 'the bar says nothing').toEqual([])
})

test('R9: a device outside the server profile is marked on that device field, with api-instance-profile-device-outside and its three args', async () => {
  const sentence = words(
    'api-instance-profile-device-outside',
    MODEL,
    'device-draft',
    'CUDA7',
  )
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(422, {
        key: 'instance-profile-device-outside',
        field: 'device-draft',
        args: [MODEL, 'device-draft', 'CUDA7'],
      }),
  })
  const draft = selectOf('device-draft')
  // The read gives CUDA0 (the shared fixture), so the edit moves away from it
  // and stays: back to CUDA0 would leave the form clean and send nothing.
  fireEvent.change(draft, { target: { value: 'ROCm0' } })
  expect(draft.value, 'an edit is needed to save').toBe('ROCm0')
  await save(main, bff)
  await waitFor(() =>
    expect(
      described(draft),
      'the field answers with the entry page rule',
    ).toContain(sentence),
  )
})

test('26.11: a refusal with no field answers in the bar with the keys and texts the model profile save uses, and the session answers as on the other pages', async () => {
  const cases: Array<[() => Response, string]> = [
    [
      () => reply(409, { key: 'no-instance-profile-model', args: [MODEL] }),
      words('api-no-instance-profile-model', MODEL),
    ],
    [
      () => reply(404, { key: 'no-model-profile-named', args: [MODEL] }),
      words('api-no-model-profile-named', MODEL),
    ],
    [
      () => reply(401, { key: 'session-required', args: [] }),
      words('session-ended-retry'),
    ],
    [
      () => reply(403, { key: 'session-not-administrator', args: [] }),
      words('session-revoked'),
    ],
    [() => reply(500), words('request-failed')],
  ]
  for (const [answer, sentence] of cases) {
    const { bff, main } = await loaded({ instanceProfileModelSave: answer })
    typeInto(boxOf('ctx-size'), '16384')
    await save(main, bff)
    await waitFor(() =>
      expect(text(alertOf(bar(main), sentence)), sentence).toBe(sentence),
    )
    cleanup()
  }
})

test('26.11, section 3 (brief 41 F1.1, F1.5, F1.6): a 409 stale-revision reads the entry again at once, keeps the edit with its clash line, and says save-rebased-clash with no Reload', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    instanceProfileModelEntry: () =>
      reply(
        200,
        entryDoc({
          'ctx-size': ++reads === 1 ? '8192' : '32768',
        }),
      ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  typeInto(boxOf('ctx-size'), '16384')
  await save(main, bff)
  await waitFor(() => expect(bff.to('GET', ENTRY)).toHaveLength(2))
  const sentence = words(
    'save-rebased-clash',
    words('model-profile-context-size'),
  )
  await within(bar(main)).findByText(sentence)
  expect(
    text(alertOf(bar(main), sentence)),
    'the bar says the entry was read again, with the clash',
  ).toBe(sentence)
  expect(boxOf('ctx-size').value, 'the edit is kept').toBe('16384')
  expect(
    within(bar(main)).queryByRole('button', { name: words('save-reload') }),
    'no Reload after a 409',
  ).toBeNull()
})

test('26.11, 26.12: a save answering running leaves the restart offer in the bar, one Restart per instance, and its press restarts that instance', async () => {
  const gate = deferred()
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(200, {
        revision: 'r-2',
        running: ['default', 'coder'],
        notConverged: [],
      }),
    run: () => gate.promise,
  })
  typeInto(boxOf('ctx-size'), '16384')
  await save(main, bff)
  await waitFor(() => expect(offerButtons(bar(main))).toHaveLength(2))
  const buttons = offerButtons(bar(main))
  expect(
    buttons.map((b) => text(b)),
    'one Restart per running instance, in the bar',
  ).toEqual([
    words('restart-offer-button', 'default'),
    words('restart-offer-button', 'coder'),
  ])
  press(buttons[1]!)
  await waitFor(() =>
    expect(
      bff.to('POST', '/api/instances/coder/restart').length,
      'the Restart of the instance pressed',
    ).toBe(1),
  )
  expect(
    text(statusOf(bar(main), words('restart-offer-running', 'coder'))),
    'the offer says it is restarting',
  ).toBe(words('restart-offer-running', 'coder'))
  gate.resolve(reply(204))
  await waitFor(() =>
    expect(
      text(statusOf(bar(main), words('restart-offer-sent', 'coder'))),
      'the answer',
    ).toBe(words('restart-offer-sent', 'coder')),
  )
  expect(
    linksOf(statusOf(bar(main), words('restart-offer-sent', 'coder'))),
    'the name links to its page (118 RC118.1)',
  ).toEqual([['coder', '#/instances/coder']])
})

test('26.11, 26.12: a save answering an empty running list leaves no restart offer in the bar', async () => {
  // IP4e's open item, the other half of acceptance 11: the offer is one
  // Restart per running id, and an empty list shows none.
  const { bff, main } = await loaded({
    instanceProfileModelSave: () =>
      reply(200, { revision: 'r-2', running: [], notConverged: [] }),
  })
  typeInto(boxOf('ctx-size'), '16384')
  await save(main, bff)
  await waitFor(() =>
    expect(
      text(barStatus(main)),
      'the save landed: the absence is the empty list, not a failed write',
    ).toBe(words('save-saved')),
  )
  expect(
    offerButtons(bar(main)),
    'no running instance: the bar shows no Restart',
  ).toHaveLength(0)
})

// ── The strings of the page ─────────────────────────────────────────────

/** Every key these tests read a control, a card or a sentence by: 26.9 for the
 *  head, 26.10 for the cards and their existing words (the card titles, the
 *  notes of the two rules, the card About), 26.11 for the bar and its answers,
 *  26.12 for the offer, and R9. */
const KEYS = [
  // 26.9, the head.
  'instance-profile-entry-back',
  'instance-profile-entry-summary',
  'instance-profile-entry-split',
  'instance-profile-entry-duplicate-hint',
  'instance-profile-entry-missing',
  // 26.10, the cards: the titles, the jump list's words, and the two notes of
  // the rules that read the model profile. No new text: these are the model
  // page's keys, moved.
  ...CARDS,
  ...NO_PLACEMENT,
  'model-profile-gpu-distribution-about',
  'model-profile-vision-off',
  'model-profile-draft-group-off',
  // R13 as withdrawn: the label of the draft group, drawn here with its rows.
  'model-profile-draft-model-group',
  'model-profile-draft-cache-note',
  'field-about',
  'instance-profile-entry-devices-of',
  // R12: the GPU card intro, spoken for the entry.
  'instance-profile-entry-gpu-intro',
  // 26.11, the bar, its answers and the dialog Reload asks in.
  'save-button',
  'save-discard',
  'save-reload',
  'save-saved',
  'model-profile-delete',
  'discard-title',
  'discard-keep',
  'discard-confirm',
  'api-not-whole-number-in-range',
  // R9: the device rule of an instance profile entry, with three args.
  'api-instance-profile-device-outside',
  // 26.11's refusal reasons, and the session answers.
  'api-no-instance-profile-model',
  'api-no-model-profile-named',
  'session-ended-retry',
  'session-revoked',
  'request-failed',
  // 26.12, the offer.
  'restart-offer-button',
  'restart-offer-running',
  'restart-offer-sent',
]

test('26.9, 26.10, 26.11, 26.12, R9: strings/en_US.json holds every key these tests read', () => {
  const table = strings as Record<string, string>
  const missing = KEYS.filter((key) => table[key] === undefined)
  expect(missing, 'keys the page reads that have no English').toEqual([])
})

test('R11: strings/en_US.json writes no key twice', () => {
  // The file is JSON, so a key written twice is no syntax error: the import
  // keeps the last one and the other is dead bytes. IP6b left
  // `api-no-model-profile-named` written twice, with two sentences, and this
  // page reads that key for a model profile the save lost.
  const raw = readFileSync(
    join(import.meta.dirname, 'strings', 'en_US.json'),
    'utf8',
  )
  const written = [...raw.matchAll(/^ {2}"([^"]+)":/gm)].map((m) => m[1]!)
  const twice = [
    ...new Set(written.filter((key, n) => written.indexOf(key) !== n)),
  ]
  expect(
    twice,
    'a key written twice: the import reads one, the other is dead',
  ).toEqual([])
  expect(
    written.length,
    'the census sees every entry the import has (a file shape the census cannot read?)',
  ).toBe(Object.keys(strings as Record<string, string>).length)
})

// ── DR1: the Draft group follows the model profile's spec-type too ───────
// The model profile page switches the Draft group on with a draft model file
// or with a `draft-` entry in spec-type (ModelProfileCards.tsx `specGroupOn`).
// The entry page reads only the model file's keys, so a model whose drafter is
// its own MTP head (`spec-type = draft-mtp`, no `model-draft`) found the group
// locked here. The rows of the group are the three the model profile's Draft
// group draws; device-draft and n-gpu-layers-draft follow the draft model file
// alone.

/** The rows of the Draft group, the rule of `spec-type` and `model-draft`. */
const DRAFT_ROWS = [
  'spec-draft-n-ubatch',
  'spec-draft-type-k',
  'spec-draft-type-v',
]

/** The model profile of the pair with `spec-type` set to `specType`. */
function modelWithSpec(specType: string, extra: Record<string, string> = {}) {
  return {
    modelProfile: () =>
      reply(200, modelDoc({ 'spec-type': specType, ...extra })),
  }
}

/** Whether a rule holds the row locked: its Default box when it has one (the
 *  box is disabled by the rule alone), else its control. */
function lockedByRule(key: string): boolean {
  const box = document.getElementById(`${fieldId(key)}-box`)
  if (box instanceof HTMLInputElement) return box.disabled
  const control = controlOf(key)
  expect(control, `#${fieldId(key)}-control`).not.toBeNull()
  return (control as HTMLInputElement | HTMLSelectElement).disabled
}

test('DR1.0: a model profile that cannot be read leaves the Draft group locked, and its rows still drawn', async () => {
  await loaded({
    modelProfile: () => reply(503, { key: 'session-unavailable', args: [] }),
  })
  for (const key of DRAFT_ROWS) {
    expect(controlOf(key), `${key}: the row is drawn`).not.toBeNull()
    expect(lockedByRule(key), `${key}: no read, no drafter: locked`).toBe(true)
  }
})

test('DR1.1: spec-type draft-mtp and no model-draft file: the Draft group rows are editable on the entry page', async () => {
  await loaded(modelWithSpec('draft-mtp'))
  for (const key of DRAFT_ROWS) {
    expect(
      lockedByRule(key),
      `${key}: the MTP head is the drafter, not locked`,
    ).toBe(false)
  }
})

test('DR1.2: spec-type draft-mtp and no model-draft file: device-draft and n-gpu-layers-draft stay locked, they apply only to a draft model file', async () => {
  await loaded(modelWithSpec('draft-mtp'))
  expect(lockedByRule('device-draft'), 'device-draft: locked').toBe(true)
  expect(lockedByRule('n-gpu-layers-draft'), 'n-gpu-layers-draft: locked').toBe(
    true,
  )
})

test('DR1.3: spec-type of n-gram entries only and no model-draft file: the Draft group rows stay locked', async () => {
  await loaded(modelWithSpec('ngram-mod,ngram-map-k4v'))
  for (const key of DRAFT_ROWS) {
    expect(lockedByRule(key), `${key}: no draft entry, no file: locked`).toBe(
      true,
    )
  }
})

test('DR1.4: a model-draft file: the Draft group rows, device-draft and n-gpu-layers-draft are all unlocked', async () => {
  await loaded(
    modelWithSpec('ngram-mod', { 'model-draft': '/m/Qwen3-27B-draft.gguf' }),
  )
  for (const key of [...DRAFT_ROWS, 'device-draft', 'n-gpu-layers-draft']) {
    expect(lockedByRule(key), `${key}: a draft file unlocks it`).toBe(false)
  }
})

test('DR1.5: spec-type is read and never sent: a save of an entry whose model profile lists draft-mtp sends no spec-type', async () => {
  const { bff, main } = await loaded(modelWithSpec('draft-mtp'))
  typeInto(boxOf('ctx-size'), '16384')
  await save(main, bff)
  const values = sentSave(bff).values as Record<string, unknown>
  expect(values['ctx-size'], 'the edit is sent').toBe('16384')
  expect(
    Object.keys(values),
    'spec-type is not a key the entry saves',
  ).not.toContain('spec-type')
})
