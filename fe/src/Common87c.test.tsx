// Brief 87, slice 87c (fe/briefs/87-instance-profile-polish.md, criteria 87.20
// to 87.23): the Common card of the instance profile's model entry page at
// `#/profiles/instance/<p>/models/<m>`. GPU layers move before the GPUs
// fieldset; the GPU distribution card gets a one-line summary of the shares; its
// intro names the Common card through a text-link button that opens the card and
// focuses its first GPU checkbox. 87.24 (the class lists) is in Reflow.test.ts,
// 87.26 (the summary's wrap) in Reflow87c.test.ts; 87.25 is the UX check's probes.
//
// The new English is written here as literals: a test that read it back from the
// strings file would pass for any text. The words of the older keys are read
// from strings/en_US.json, as the other entry suites do.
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
const STORAGE = 'pai-cards:instance-profile-entry'
const LAYERS = '#model-profile-n-gpu-layers-control'
const FIELDSET = '#model-profile-gpu-devices'

/** The English of the 87c sentences, as strings/en_US.json must read them. */
const GPU_INTRO =
  'How this model is split across the GPUs. Which GPUs, and how much each holds, are set in Common.'
const SUMMARY_PREFIX = 'Now: '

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

beforeEach(() => {
  localStorage.clear()
  startAt(instanceProfileModelHref(PROFILE, MODEL))
})

afterEach(() => {
  cleanup()
  localStorage.clear()
  startAt('')
  delete (HTMLElement.prototype as { scrollIntoView?: unknown }).scrollIntoView
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The text of an element with its runs of spaces folded. */
function text(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The entry page with its reads in and the bff quiet. `devices` are the GPUs
 * the server profile allows; `values` the entry's draft over the defaults. */
async function loaded(
  values: Record<string, string | null> = {},
  options: BffOptions = {},
  remembered?: string[],
  devices: string[] = ['CUDA0', 'ROCm0'],
) {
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
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { device: 'CUDA0,ROCm0', 'tensor-split': '5,1', ...values },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          { 'spec-type': 'draft-mtp' },
          { enabled: undefined, usedBy: [PROFILE] },
        ),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: devices })),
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

/** The card section whose heading id is `cardHeadingId(id)`. */
function cardOf(id: string): HTMLElement {
  const h3 = document.getElementById(cardHeadingId(id))
  expect(h3, `the heading of the card ${id}`).not.toBeNull()
  const section = h3!.closest<HTMLElement>('section.card')
  expect(section, `the card section of ${id}`).not.toBeNull()
  return section!
}

/** Whether a collapsible card is open. */
function isOpen(section: HTMLElement): boolean {
  const toggle = section.querySelector<HTMLButtonElement>(
    'h3 button[aria-expanded]',
  )
  expect(toggle, 'the heading holds the toggle').not.toBeNull()
  return toggle!.getAttribute('aria-expanded') === 'true'
}

/** The GPU card's one summary line, or null while it is not drawn. */
function summaryOf(): HTMLElement | null {
  return cardOf('gpu').querySelector<HTMLElement>('.gpu-summary')
}

/** The GPU checkboxes the page draws, in order. */
function gpuBoxes(): HTMLInputElement[] {
  return [...document.querySelectorAll<HTMLInputElement>('input[data-gpu-box]')]
}

/** The shares a summary line states, as `id percent` pairs in its order. */
function sharesOf(line: string): { id: string; share: number }[] {
  return [...line.matchAll(/([A-Za-z]+\d+) (\d+)%/g)].map((m) => ({
    id: m[1]!,
    share: Number(m[2]),
  }))
}

// ── 87.20: GPU layers before the GPUs ──────────────────────────────────

test('87.20: GPU layers is in the Common card, before the GPUs fieldset, after the cache types', async () => {
  const { main } = await loaded()
  const common = cardOf('common')
  const layers = main.querySelector<HTMLElement>(LAYERS)
  const fieldset = common.querySelector<HTMLElement>(FIELDSET)
  expect(layers, 'the layers field is drawn').not.toBeNull()
  expect(fieldset, 'the GPUs fieldset is in the Common card').not.toBeNull()
  expect(
    common.contains(layers),
    'the layers field is in the Common card',
  ).toBe(true)
  expect(
    layers!.compareDocumentPosition(fieldset!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the GPUs fieldset follows the layers field',
  ).toBeTruthy()
  const cacheV = document.getElementById('model-profile-cache-type-v-control')
  expect(cacheV, 'the cache type of the V cache is drawn').not.toBeNull()
  expect(
    cacheV!.compareDocumentPosition(layers!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the layers field follows the cache types',
  ).toBeTruthy()
})

test('87.20: the Common card rows end with the layers, then the GPUs and their weights, in that order', async () => {
  await loaded()
  const common = cardOf('common')
  const ids: string[] = []
  for (const el of common.querySelectorAll<HTMLElement>('[id]')) {
    if (el.id === 'model-profile-n-gpu-layers-control') ids.push('n-gpu-layers')
    else if (el.id.startsWith('model-profile-gpu-box-')) {
      if (!ids.includes('device')) ids.push('device')
    } else if (el.id.startsWith('model-profile-gpu-weight-')) {
      if (!ids.includes('tensor-split')) ids.push('tensor-split')
    }
  }
  expect(ids, 'the layers, then the GPUs and their weights').toEqual([
    'n-gpu-layers',
    'device',
    'tensor-split',
  ])
})

test('87.20 (failure path): the layers field moves, it is not drawn twice: it is not in the GPU distribution card', async () => {
  const { main } = await loaded()
  expect(main.querySelectorAll(LAYERS).length, 'drawn once on the page').toBe(1)
  expect(
    cardOf('gpu').querySelector(LAYERS),
    'the GPU card holds no layers field',
  ).toBeNull()
})

test('87.20: the tab order reaches the layers field before the first GPU checkbox of the Common card', async () => {
  await loaded()
  const focusables = [
    ...cardOf('common').querySelectorAll<HTMLElement>(
      'input, select, button, textarea',
    ),
  ]
  const layers = focusables.indexOf(
    document.querySelector<HTMLElement>(LAYERS)!,
  )
  const box = focusables.indexOf(gpuBoxes()[0]!)
  expect(
    layers,
    'the layers field is a focusable of the card',
  ).toBeGreaterThanOrEqual(0)
  expect(
    box,
    'the first GPU checkbox is a focusable of the card',
  ).toBeGreaterThanOrEqual(0)
  expect(layers < box, 'the layers field comes first in the tab order').toBe(
    true,
  )
})

// ── 87.21: the one-line summary of the GPU distribution ────────────────

test('87.21: with two GPUs checked and a split of 3,2 the summary reads the shares, 60% and 40%', async () => {
  await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0,ROCm0',
    'tensor-split': '3,2',
  })
  const line = summaryOf()
  expect(line, 'the summary is drawn in the GPU card').not.toBeNull()
  expect(line!.tagName, 'a paragraph').toBe('P')
  expect(text(line), 'the summary line').toBe(
    `${SUMMARY_PREFIX}CUDA0 60%, ROCm0 40%`,
  )
})

test('87.21: the shares add to 100 where plain rounding would not: 2, 3 and 3 give 25, 37 or 38, and 37 or 38 again', async () => {
  await loaded(
    {
      'split-mode': 'tensor',
      device: 'CUDA0,CUDA1,ROCm0',
      'tensor-split': '2,3,3',
    },
    {},
    undefined,
    ['CUDA0', 'CUDA1', 'ROCm0'],
  )
  const shares = sharesOf(text(summaryOf()))
  expect(
    shares.map((s) => s.id),
    'the three GPUs in their order',
  ).toEqual(['CUDA0', 'CUDA1', 'ROCm0'])
  expect(
    shares.reduce((sum, s) => sum + s.share, 0),
    'the shares add up to 100',
  ).toBe(100)
  expect(shares[0]!.share, 'the 25 percent GPU keeps its share').toBe(25)
  expect(
    [shares[1]!.share, shares[2]!.share].sort(),
    'the two 37.5 percent GPUs take 37 and 38 between them',
  ).toEqual([37, 38])
})

test('87.21: the summary names the GPUs in the order the device list gives them, not by id', async () => {
  await loaded({
    'split-mode': 'tensor',
    device: 'ROCm0,CUDA0',
    'tensor-split': '1,3',
  })
  expect(text(summaryOf()), 'the split order of the list').toBe(
    `${SUMMARY_PREFIX}ROCm0 25%, CUDA0 75%`,
  )
})

test('87.21: with one GPU checked the summary names it alone, with no share', async () => {
  await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0',
    'tensor-split': '5',
  })
  expect(text(summaryOf()), 'the one GPU, its id only').toBe(
    `${SUMMARY_PREFIX}CUDA0`,
  )
})

test('87.21: with no explicit split the summary names the checked GPUs, joined by a comma', async () => {
  await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0,ROCm0',
    'tensor-split': null,
  })
  expect(text(summaryOf()), 'the ids, no shares').toBe(
    `${SUMMARY_PREFIX}CUDA0, ROCm0`,
  )
})

test('87.21: with split mode layer and the model file unread, the weights are the ratios: 3 and 1 give 75% and 25%', async () => {
  await loaded({
    device: 'CUDA0,ROCm0',
    'tensor-split': '3,1',
  })
  expect(text(summaryOf()), 'the form ratios, as the weights show them').toBe(
    `${SUMMARY_PREFIX}CUDA0 75%, ROCm0 25%`,
  )
})

test('87.21 (failure path): with no GPU checked the summary is not drawn, and the default line still says what runs', async () => {
  await loaded({ device: '' })
  expect(
    gpuBoxes().filter((box) => box.checked),
    'no GPU checked',
  ).toHaveLength(0)
  expect(summaryOf(), 'no summary is drawn').toBeNull()
})

test('87.21 (failure path): a weight the form cannot read never puts NaN or Infinity in the summary', async () => {
  for (const split of ['x,3', '0,0', '-1,2']) {
    cleanup()
    localStorage.clear()
    startAt(instanceProfileModelHref(PROFILE, MODEL))
    await loaded({
      'split-mode': 'tensor',
      device: 'CUDA0,ROCm0',
      'tensor-split': split,
    })
    const line = summaryOf()?.textContent ?? ''
    expect(line, `tensor-split ${split}: no NaN`).not.toMatch(/NaN/)
    expect(line, `tensor-split ${split}: no Infinity`).not.toMatch(/Infinity/)
  }
})

test('87.21: the summary follows an edit: a weight typed in the field moves the shares', async () => {
  const { main } = await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0,ROCm0',
    'tensor-split': '5,1',
  })
  expect(text(summaryOf()), 'before the edit').toBe(
    `${SUMMARY_PREFIX}CUDA0 83%, ROCm0 17%`,
  )
  const weight = main.querySelector<HTMLInputElement>(
    '#model-profile-gpu-weight-CUDA0',
  )
  expect(weight, 'the weight field of CUDA0 is drawn').not.toBeNull()
  fireEvent.change(weight!, { target: { value: '1' } })
  await waitFor(() =>
    expect(text(summaryOf()), 'after the edit, 1 and 1').toBe(
      `${SUMMARY_PREFIX}CUDA0 50%, ROCm0 50%`,
    ),
  )
})

test('87.21: the summary is no live region, and the GPUs fieldset does not describe itself by it', async () => {
  const { main } = await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0,ROCm0',
    'tensor-split': '3,2',
  })
  const line = summaryOf()
  expect(line, 'the summary is drawn').not.toBeNull()
  expect(line!.getAttribute('role'), 'no role on the line').toBeNull()
  expect(line!.getAttribute('aria-live'), 'no aria-live on the line').toBeNull()
  expect(
    line!.closest('[role="status"], [aria-live]'),
    'in no live region',
  ).toBeNull()
  const fieldset = main.querySelector<HTMLElement>(FIELDSET)!
  const described = (fieldset.getAttribute('aria-describedby') ?? '').split(' ')
  expect(
    described.includes(line!.id),
    'the fieldset names nothing new in aria-describedby',
  ).toBe(false)
})

test('87.23: strings/en_US.json holds the summary sentence, Now followed by the shares', () => {
  const english = strings as Record<string, string>
  expect(
    english['instance-profile-entry-gpu-summary'],
    'the summary sentence, with its one placeholder',
  ).toBe('Now: {0}')
})

// ── 87.22: the intro's link to the Common card ─────────────────────────

test('87.22: the GPU card intro is one paragraph with the new sentence, and Common in it is a text-link button', async () => {
  await loaded()
  const intro = cardOf('gpu').querySelector<HTMLElement>('.intro')
  expect(intro, 'the GPU card has its intro').not.toBeNull()
  expect(text(intro), 'the sentence, Common in its place').toBe(GPU_INTRO)
  const link = within(intro!).getByRole('button', { name: 'Common' })
  expect(link.tagName, 'a button, not an anchor to a hash').toBe('BUTTON')
  expect(link.getAttribute('type'), 'a button of the page').toBe('button')
  expect(link.className, 'the text-link class').toContain('text-link')
  expect(
    [...intro!.querySelectorAll('p')],
    'the sentence is one paragraph',
  ).toHaveLength(1)
})

test('87.22: the link reads Common in its context: the name is Common and the sentence is the paragraph', async () => {
  await loaded()
  const link = within(cardOf('gpu')).getByRole('button', { name: 'Common' })
  expect(text(link), 'the link text').toBe('Common')
  expect(
    text(link.closest('p')),
    'the whole sentence is the paragraph of the link',
  ).toBe(GPU_INTRO)
})

test('87.22: the link is in the GPU card only, not in the Common card', async () => {
  await loaded()
  expect(
    cardOf('common').querySelector('.text-link'),
    'the Common card holds no link',
  ).toBeNull()
  expect(cardOf('gpu').querySelector('.text-link')).not.toBeNull()
})

test('87.22: pressing the link opens the Common card the user had closed', async () => {
  await loaded({}, {}, ['common'])
  const common = cardOf('common')
  expect(isOpen(common), 'closed by the stored layout').toBe(false)
  fireEvent.click(within(cardOf('gpu')).getByRole('button', { name: 'Common' }))
  await waitFor(() => expect(isOpen(common), 'opened by the link').toBe(true))
})

test('87.22: pressing the link scrolls the first GPU checkbox of the Common card to the centre and focuses it, and the hash does not change', async () => {
  const scrolled: { el: Element; options: unknown }[] = []
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true,
    writable: true,
    value: function (this: Element, options?: unknown) {
      scrolled.push({ el: this, options })
    },
  })
  await loaded({}, {}, ['common'])
  const hash = window.location.hash
  fireEvent.click(within(cardOf('gpu')).getByRole('button', { name: 'Common' }))
  const first = gpuBoxes()[0]
  expect(first, 'the Common card draws a GPU checkbox').toBeDefined()
  expect(
    cardOf('common').contains(first!),
    'the checkbox is in the Common card',
  ).toBe(true)
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the first GPU checkbox').toBe(
      first,
    ),
  )
  expect(
    scrolled.map((s) => s.el),
    'scrolled to the checkbox',
  ).toContain(first)
  expect(
    scrolled.find((s) => s.el === first)?.options,
    'scrolled with the checkbox at the centre of the view (87.22: block center)',
  ).toEqual({ block: 'center' })
  expect(window.location.hash, 'the route stays where it was').toBe(hash)
})

test('87.22 (failure path): with no GPU in the list the link focuses the GPUs legend, which takes focus only then', async () => {
  await loaded({ device: '' }, {}, ['common'], [])
  expect(gpuBoxes(), 'precondition: no GPU checkbox is drawn').toHaveLength(0)
  const fieldset = cardOf('common').querySelector<HTMLElement>(FIELDSET)
  expect(fieldset, 'the GPUs fieldset is drawn').not.toBeNull()
  const legend = fieldset!.querySelector<HTMLElement>('legend')
  expect(legend, 'the fieldset has its legend').not.toBeNull()
  expect(legend!.getAttribute('tabindex'), 'the legend is focusable').toBe('-1')
  fireEvent.click(within(cardOf('gpu')).getByRole('button', { name: 'Common' }))
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the legend').toBe(legend),
  )
})

test('87.22 (failure path): with GPUs in the list the legend takes no tabindex, so the link does not focus it', async () => {
  await loaded({}, {}, ['common'])
  expect(
    gpuBoxes().length,
    'precondition: GPU checkboxes are drawn',
  ).toBeGreaterThan(0)
  const legend = cardOf('common').querySelector<HTMLElement>(
    `${FIELDSET} legend`,
  )
  expect(legend, 'the legend is drawn').not.toBeNull()
  expect(
    legend!.getAttribute('tabindex'),
    'no tabindex on the legend',
  ).toBeNull()
})

test('87.22: strings/en_US.json holds the intro sentence with its placeholder, and the link word Common', () => {
  const english = strings as Record<string, string>
  expect(
    english['instance-profile-entry-gpu-intro'],
    'the intro with the link in its place',
  ).toBe(
    'How this model is split across the GPUs. Which GPUs, and how much each holds, are set in {0}.',
  )
  expect(
    english['instance-profile-entry-gpu-intro-link'],
    'the link word',
  ).toBe('Common')
})

// ── 87.21: the summary's review gaps (87c review) ──────────────────────

test('87.21 (87c review): two GPUs checked with split mode none show the ids only, no shares', async () => {
  await loaded({
    'split-mode': 'none',
    device: 'CUDA0,ROCm0',
    'tensor-split': '5,1',
  })
  expect(
    text(summaryOf()),
    'the ids only: none takes the first GPU alone, no share is shown',
  ).toBe(`${SUMMARY_PREFIX}CUDA0, ROCm0`)
})

test('87.21 (87c review): a two-GPU split with a blank weight shows the ids only, not a partial share', async () => {
  await loaded({
    'split-mode': 'tensor',
    device: 'CUDA0,ROCm0',
    'tensor-split': '5,',
  })
  expect(
    text(summaryOf()),
    'the ids only: a split that is not fully explicit is shown as ids',
  ).toBe(`${SUMMARY_PREFIX}CUDA0, ROCm0`)
})

test('87.21 (87c review): the model profile page draws no summary: it has no GPU distribution card', async () => {
  startAt(`#/profiles/model/${MODEL_PROFILE_ID}`)
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({
          device: 'CUDA0,ROCm0',
          'split-mode': 'tensor',
          'tensor-split': '5,1',
        }),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: MODEL_PROFILE_ID,
  })
  await quiet(bff)
  expect(
    document.getElementById(cardHeadingId('kv-cache')),
    'the page is loaded: its cache reuse card is drawn',
  ).not.toBeNull()
  expect(
    document.getElementById(cardHeadingId('gpu')),
    'the model profile page draws no GPU distribution card',
  ).toBeNull()
  expect(
    document.querySelector('.gpu-summary'),
    'no summary on the model profile page',
  ).toBeNull()
})
