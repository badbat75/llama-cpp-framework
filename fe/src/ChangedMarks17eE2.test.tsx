// Brief 17, slice U17e E2 (fe/briefs/17-ux-pass.md, section "U17e. Mark the
// changed fields", criteria 17 U17e.12 to .16): the model profile page
// (ModelProfilePage.tsx) and the instance profile's model entry page
// (InstanceProfileModelEntry.tsx) mark their changed fields as the server
// profile page does (E1, ChangedMarks17e.test.tsx). The E1 parts these reds
// depend on are the `changed` class on `.field`, the visually hidden changed
// text in aria-describedby, and the card toggle's count (`Card.tsx`): all
// three are E1's, so E2 cannot pass before E1. Test names cite `17 U17e.n`.
//
// U17e.12 runs on the model profile page; U17e.13 is the Assets card (the
// Model file field's box, brief 49.1, has no fieldset); U17e.14 and .15
// run on the entry page; U17e.16 is the UX check's state, pinned as text.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  MODELS_DIR,
  MODEL_PROFILE_ID,
  en,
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

// ── The model profile page (17 U17e.12, .13) ─────────────────────────────

const MODEL = 'Qwen3-27B'
const MODEL_HASH = `#/profiles/model/${MODEL}`
const MODEL_PUT = ['PUT', `/api/profiles/model/${MODEL}`] as const
const TEMP = en('model-sampling-temperature')
const ASSETS = en('model-profile-assets')

// ── The entry page (17 U17e.14, .15) ─────────────────────────────────────

const PROFILE = 'office'
const SERVER = 'office-server'
const ENTRY_MODEL = MODEL_PROFILE_ID
const ENTRY_HASH = instanceProfileModelHref(PROFILE, ENTRY_MODEL)
// 86.21: the GPUs fieldset of the entry page is in the Common card.
const COMMON_CARD = en('instance-profile-entry-common-card')
const TENSOR_CARD = en('model-profile-tensor-placement')
const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [ENTRY_MODEL], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: ENTRY_MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  // Every card open: the card memory is kept per page in localStorage.
  localStorage.clear()
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  localStorage.clear()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** An English key's words, read from the strings file (`[key]` if absent). */
function words(key: string, ...args: string[]): string {
  const english = (strings as Record<string, string>)[key] ?? `[${key}]`
  let out = english
  args.forEach((a, i) => {
    out = out.replace(`{${i}}`, a)
  })
  return out
}

/** The model profile page, loaded with `values`. */
async function modelPage(
  values: Record<string, string> = {},
  options: BffOptions = {},
) {
  startAt(MODEL_HASH)
  // After startAt, which forgets the card memory: every card open.
  localStorage.setItem('pai-cards:model-profile', '[]')
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc(
          {
            temp: '0.6',
            model: `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`,
            ...values,
          },
          { revision: 'r1' },
        ),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await within(main).findByRole('heading', { level: 3, name: ASSETS })
  return { bff, main }
}

/** The entry page, loaded with `values`. */
async function entryPage(values: Record<string, string | null> = {}) {
  startAt(ENTRY_HASH)
  localStorage.setItem('pai-cards:instance-profile-entry', '[]')
  const loaded = {
    ...instanceProfileModelEntryDoc(values, {
      profile: PROFILE,
      server: SERVER,
    }).values,
  }
  const bff = fakeBff({
    devices: DEVICES,
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: ENTRY_MODEL, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { ...loaded },
          { profile: PROFILE, server: SERVER },
        ),
      ),
    instanceProfileModelSave: (body) => {
      const sent = (body as { values?: Record<string, unknown> })?.values ?? {}
      for (const [key, value] of Object.entries(sent)) {
        if (value === null || value === undefined) delete loaded[key]
        else loaded[key] = String(value)
      }
      return reply(200, { revision: 'r2', running: false })
    },
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({ 'spec-type': 'draft-mtp' }, { usedBy: [PROFILE] }),
      ),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ENTRY_MODEL })
  await quiet(bff)
  return { bff, main }
}

/** The `.field` a control sits in (a fieldset or a div). */
function fieldOf(el: Element | null): Element | null {
  return el ? el.closest('.field') : null
}

/** The changed text ends the control's description (E1's contract). */
function lastDescribedText(el: Element): string | null {
  const ids = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
  const last = ids[ids.length - 1]
  return last === undefined
    ? null
    : (document.getElementById(last)?.textContent ?? null)
}

function marks(main: HTMLElement): Element[] {
  return [...main.querySelectorAll('.field.changed')]
}

/** The text input of a default-box field, by its group's name. */
function textOf(main: HTMLElement, label: string): HTMLInputElement {
  return within(within(main).getByRole('group', { name: label })).getByRole(
    'textbox',
    { name: label },
  ) as HTMLInputElement
}

function fieldNamed(main: HTMLElement, label: string): Element | null {
  return fieldOf(within(main).getByRole('group', { name: label }))
}

function type(el: HTMLElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

/** The toggle of the card whose h3 is named `name` (the jump list has the titles too). */
function toggleNamed(main: HTMLElement, name: string): HTMLElement {
  const h3 = within(main).getByRole('heading', { level: 3, name })
  return within(h3).getByRole('button', { name })
}

function card(main: HTMLElement, title: string): HTMLElement {
  return within(main)
    .getByRole('heading', { level: 3, name: title })
    .closest('section') as HTMLElement
}

function saveBarButton(main: HTMLElement, name: string): HTMLElement {
  return within(main).getByRole('button', { name })
}

function gpuFieldset(main: HTMLElement): HTMLElement {
  return within(card(main, COMMON_CARD)).getByRole('group', {
    name: words('model-profile-gpus'),
  })
}

// ── 17 U17e.12: the model profile page ───────────────────────────────────

test('17 U17e.12: Temperature edited is marked (its field, the description ends with the changed text)', async () => {
  const { main } = await modelPage()
  type(textOf(main, TEMP), '0.7')
  expect(
    fieldNamed(main, TEMP)?.classList.contains('changed'),
    'Temperature is marked',
  ).toBe(true)
  expect(
    lastDescribedText(textOf(main, TEMP)),
    'the input ends with the changed text',
  ).toBe(en('field-changed'))
})

test('17 U17e.12: Temperature set back clears its mark', async () => {
  const { main } = await modelPage()
  type(textOf(main, TEMP), '0.7')
  expect(marks(main), 'marked by the edit').toHaveLength(1)
  type(textOf(main, TEMP), '0.6')
  expect(marks(main), 'set back: no mark').toHaveLength(0)
})

test('17 U17e.12: Discard clears the Temperature mark', async () => {
  const { main } = await modelPage()
  type(textOf(main, TEMP), '0.7')
  expect(marks(main), 'marked before Discard').toHaveLength(1)
  fireEvent.click(saveBarButton(main, en('save-discard')))
  expect(marks(main), 'Discard clears it').toHaveLength(0)
})

test('17 U17e.12: a saved page clears the Temperature mark', async () => {
  const { bff, main } = await modelPage()
  type(textOf(main, TEMP), '0.7')
  expect(marks(main), 'marked before the save').toHaveLength(1)
  fireEvent.click(saveBarButton(main, en('save-button')))
  await waitFor(() => expect(bff.to(...MODEL_PUT)).toHaveLength(1))
  await waitFor(() => expect(marks(main)).toHaveLength(0))
})

// ── 17 U17e.13: the Assets card's source ─────────────────────────────────

test('17 U17e.13 (39 DL1.2, 49.1): picking another model file marks the source picker\'s div.source-picker, and the closed Assets card reads "Assets 1 changed"', async () => {
  const { main } = await modelPage()
  // Brief 49.1: the Model file field is no fieldset; its combobox carries the
  // changed text in its own description, and the box is the picker's mark.
  const box = within(main).getByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  const picker = box
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  fireEvent.click(
    await within(main).findByRole('option', {
      name: /gemma-3-12b/,
    }),
  )
  const wrap = picker.closest('div.source-picker')
  expect(wrap, '39 DL1.2: the picker is in a div.source-picker').not.toBeNull()
  expect(wrap!.classList.contains('changed'), 'the picker box is marked').toBe(
    true,
  )
  const described = (picker.getAttribute('aria-describedby') ?? '').split(' ')
  expect(
    document.getElementById(described.at(-1)!)?.textContent,
    'the combobox describes itself with the changed text, last',
  ).toBe(en('field-changed'))
  expect(
    main.querySelectorAll('.field.changed, .source-picker.changed'),
    'the only mark',
  ).toHaveLength(1)
  fireEvent.click(toggleNamed(main, ASSETS))
  expect(
    toggleNamed(main, `${ASSETS} ${words('card-changed', '1')}`),
    'the closed card counts 1',
  ).toBeTruthy()
})

// ── 17 U17e.14: the entry page's number, select and checkbox ─────────────

test('17 U17e.14: Context size edited is marked on its field', async () => {
  const { main } = await entryPage({ 'ctx-size': null })
  // Context size is at default: its box unticked, then a number typed.
  fireEvent.click(document.getElementById('model-profile-ctx-size-box')!)
  type(document.getElementById('model-profile-ctx-size-control')!, '4096')
  expect(
    fieldOf(
      document.getElementById('model-profile-ctx-size-control')!,
    )?.classList.contains('changed'),
    'Context size is marked',
  ).toBe(true)
  expect(marks(main), 'one mark').toHaveLength(1)
})

test('17 U17e.14 (amended by 108b): a K-cache type (select) change is marked on its field', async () => {
  await entryPage()
  const select = document.getElementById(
    'model-profile-cache-type-k-control',
  ) as HTMLSelectElement
  expect(select, 'the K-cache type select').toBeTruthy()
  // 108b: an unset key ticks the Default box and disables the select.
  const box = document.getElementById(
    'model-profile-cache-type-k-box',
  ) as HTMLInputElement
  if (box.checked) fireEvent.click(box)
  const other = [...select.options].find((o) => o.value !== select.value)!
  fireEvent.change(select, { target: { value: other.value } })
  expect(
    fieldOf(select)?.classList.contains('changed'),
    'K-cache type is marked',
  ).toBe(true)
})

test('17 U17e.14: a checkbox (Fit) is marked on its field', async () => {
  await entryPage()
  const box = document.getElementById(
    'model-profile-fit-control',
  ) as HTMLInputElement
  expect(box, 'the Fit checkbox').toBeTruthy()
  fireEvent.click(box)
  expect(fieldOf(box)?.classList.contains('changed'), 'Fit is marked').toBe(
    true,
  )
})

test('17 U17e.14: a field left blank after its box was unticked stays marked: the box is the change (108e)', async () => {
  const { main } = await entryPage({ 'ctx-size': null })
  fireEvent.click(document.getElementById('model-profile-ctx-size-box')!)
  const input = document.getElementById(
    'model-profile-ctx-size-control',
  ) as HTMLInputElement
  type(input, '4096')
  expect(marks(main), 'marked by a number first').toHaveLength(1)
  type(input, '')
  // 108e (DB108e.3): the box was ticked on read and is unticked now, so the
  // field stays changed whatever the text.
  expect(marks(main), 'the unticked box is itself the change').toHaveLength(1)
})

test('17 U17e.14: blank over a saved Context size (8192) is a real change and is marked', async () => {
  const { main } = await entryPage({ 'ctx-size': '8192' })
  const input = document.getElementById(
    'model-profile-ctx-size-control',
  ) as HTMLInputElement
  type(input, '')
  expect(marks(main), 'blank over a saved value: marked').toHaveLength(1)
})

// ── 17 U17e.15: the GPUs and the Rules of the entry page ──────────────────

test('17 U17e.15: unchecking a GPU marks the GPUs fieldset once; its card closed counts 1', async () => {
  const { main } = await entryPage()
  fireEvent.click(document.getElementById('model-profile-gpu-box-CUDA0')!)
  expect(
    gpuFieldset(main).classList.contains('changed'),
    'the GPUs fieldset is marked',
  ).toBe(true)
  expect(
    within(card(main, COMMON_CARD))
      .getAllByRole('group')
      .filter((g) => g.classList.contains('changed')),
    'once',
  ).toHaveLength(1)
  fireEvent.click(toggleNamed(main, COMMON_CARD))
  expect(
    toggleNamed(main, `${COMMON_CARD} ${words('card-changed', '1')}`),
    'the closed card counts 1',
  ).toBeTruthy()
})

test('17 U17e.17 as 32 L1.1 amends it: the GPUs legend of the entry page holds its words in one span.field-label and carries no class of its own', async () => {
  const { main } = await entryPage()
  const legend = gpuFieldset(main).querySelector(':scope > legend')
  expect(legend, 'the GPUs fieldset has its legend').not.toBeNull()
  expect(legend!.getAttribute('class'), 'the legend has no class').toBeNull()
  expect(
    legend!.querySelector(':scope > span.field-label')?.textContent?.trim(),
    'the span.field-label inside the legend holds the words',
  ).toContain(words('model-profile-gpus'))
})

test('17 U17e.15: typing a GPU weight marks the GPUs fieldset', async () => {
  const { main } = await entryPage()
  type(
    document.getElementById('model-profile-gpu-weight-CUDA0') as HTMLElement,
    '2',
  )
  expect(
    gpuFieldset(main).classList.contains('changed'),
    'the GPUs fieldset is marked',
  ).toBe(true)
})

test('17 U17e.15: adding a rule marks the Rules fieldset, and removing it clears the mark', async () => {
  const { main } = await entryPage()
  const rules = within(card(main, TENSOR_CARD)).getByRole('group', {
    name: words('model-profile-ot-rules'),
  })
  fireEvent.click(
    within(card(main, TENSOR_CARD)).getByRole('button', {
      name: words('model-profile-ot-add'),
    }),
  )
  expect(
    rules.classList.contains('changed'),
    'the Rules fieldset is marked',
  ).toBe(true)
  fireEvent.click(
    within(card(main, TENSOR_CARD)).getByRole('button', {
      name: /^Remove/,
    }),
  )
  expect(rules.classList.contains('changed'), 'removed: no mark').toBe(false)
})

// ── 17 U17e.16: the UX check's state ────────────────────────────────────

test('17 U17e.16: ux/check.js has instance-profile-entry-changed: a GPU unchecked, Context size edited, the GPU card collapsed', () => {
  const checkJs = readFileSync(
    join(import.meta.dirname, '..', 'ux', 'check.js'),
    'utf8',
  )
  const at = checkJs.indexOf("name: 'instance-profile-entry-changed'")
  expect(at, 'the state is in the check').toBeGreaterThan(-1)
  const next = checkJs.indexOf("name: '", at + 1)
  const block = checkJs.slice(at, next === -1 ? undefined : next)
  expect(block, 'it unchecks a GPU').toMatch(/gpu-box-/)
  expect(block, 'it edits Context size').toMatch(/ctx-size-control/)
  expect(block, 'it expects a marked field').toContain('.field.changed')
  expect(block, 'it clicks the Common card (86.21)').toContain(
    'click: `main h3 button:has-text("${S[\'instance-profile-entry-common-card\']}")`',
  )
  expect(
    block,
    'it expects the Common card to read "Common 2 changed"',
  ).toContain(
    "then: `main h3 button:has-text(\"${S['instance-profile-entry-common-card']} ${S['card-changed'].replace('{0}', '2')}\")`",
  )
})

// ── 17 U17e.12: a field a rule locks keeps its mark ──────────────────────

test('17 U17e.12: Fit min context edited, then Fit unticked (its rule locks Fit min context): the locked field keeps its mark and names no changed text', async () => {
  // Fit min context is enabled only while Fit is checked (enabledWhen
  // `checked`); the entry page has Fit checked by default (its key absent).
  await entryPage()
  const ctx = document.getElementById(
    'model-profile-fit-ctx-control',
  ) as HTMLInputElement
  expect(ctx, 'the Fit min context field').toBeTruthy()
  type(ctx, '2048')
  expect(
    fieldOf(ctx)?.classList.contains('changed'),
    'marked by the edit',
  ).toBe(true)
  fireEvent.click(document.getElementById('model-profile-fit-control')!)
  expect(ctx.disabled, 'unticking Fit locks it').toBe(true)
  expect(
    fieldOf(ctx)?.classList.contains('changed'),
    'still marked while locked',
  ).toBe(true)
  expect(
    lastDescribedText(ctx),
    'the disabled input names no changed text',
  ).not.toBe(en('field-changed'))
})

// ── 17 U17e (renaming marks nothing) ─────────────────────────────────────

test('17 U17e.12: a saved rename marks no field and no description (the rename form is no field)', async () => {
  // A day-one guard: an absence rule, green until a mark is wrongly set.
  const { bff, main } = await modelPage(
    {},
    {
      profileNames: () =>
        reply(200, { server: {}, instance: {}, model: { [MODEL]: MODEL } }),
      profileRename: () => reply(200, { running: [], notConverged: [] }),
    },
  )
  fireEvent.click(
    within(main).getByRole('button', { name: en('profile-name-edit') }),
  )
  const box = await within(main).findByRole('textbox', {
    name: en('profile-name-label'),
  })
  type(box, 'Renamed model')
  fireEvent.keyDown(box, { key: 'Enter' })
  await waitFor(() =>
    expect(bff.to('PUT', `/api/profiles/model/${MODEL}/name`)).toHaveLength(1),
  )
  expect(marks(main), 'no field marked').toHaveLength(0)
  expect(main.textContent ?? '', 'no changed text on the page').not.toContain(
    en('field-changed'),
  )
})

// ── 32 L1.1 and L1.3: a legend holds its label in a span, the group names by it ──

test('32 L1.1: the Rules legend of the entry page holds one span.field-label with its words and carries no class', async () => {
  const { main } = await entryPage()
  const legend = within(main)
    .getByRole('group', { name: words('model-profile-ot-rules') })
    .querySelector(':scope > legend')
  expect(legend, 'the Rules fieldset has its legend').not.toBeNull()
  expect(legend!.getAttribute('class'), 'the legend has no class').toBeNull()
  expect(
    legend!.querySelector(':scope > span.field-label')?.textContent?.trim(),
    'the span.field-label inside the legend holds the words',
  ).toContain(words('model-profile-ot-rules'))
})

test('32 L1.3: the GPUs fieldset is named by aria-labelledby, which points at its label span and holds the words', async () => {
  const { main } = await entryPage()
  const id = gpuFieldset(main).getAttribute('aria-labelledby')
  expect(id, 'the fieldset names itself by aria-labelledby').not.toBeNull()
  const label = document.getElementById(id!)
  expect(label?.closest('legend'), 'the words sit in the legend').not.toBeNull()
  expect(label?.textContent?.trim(), 'the words, never another name').toBe(
    words('model-profile-gpus'),
  )
})
