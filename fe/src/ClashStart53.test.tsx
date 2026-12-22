// Brief 53 (fe/briefs/53-clash-line-and-start-from.md): the clash line's size
// and place, the create form's choices stacked, the models folder refusal's
// words. This file pins the DOM half of 53.1, 53.3, 53.5, 53.7 and 53.8. The
// geometry (53.2, 53.4, 53.6 and the size of 53.1) is the UX check's
// `clash-geometry` and `start-from-stack` probes (fe/ux/check.js): jsdom draws
// no boxes. The stylesheet text is ClashStart53Css.test.ts.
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
import { fieldId } from './ModelProfileCards.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  DEVICES,
  MODELS_DIR,
  MODEL_PROFILE_ID,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  navigate,
  reply,
  serverDoc,
  settingsWith,
  startAt,
} from './test/bff.ts'

// ── Shared fixtures (the clash flows of Rebase41, copied: its helpers are private) ──

const ID = MODEL_PROFILE_ID
const HASH = `#/profiles/model/${ID}`
const BASE = { temp: '0.7', 'top-k': '40' }
const doc = (values: Record<string, string>, revision: string) =>
  reply(200, modelProfileDoc(values, { revision }))
const CONFLICT = () =>
  reply(409, { key: 'model-profile-changed-elsewhere', args: [] })

/** GET answers in order, the last one repeated. */
function reads(...answers: Array<() => Response | Promise<Response>>) {
  let n = 0
  return () => {
    const answer = answers[Math.min(n, answers.length - 1)]!
    n += 1
    return answer()
  }
}

const PROFILE = 'default'
const SERVER = 'default'
const ENTRY_BASE = { device: 'CUDA0', 'n-cpu-moe': '10' }
const entry = (
  values: Record<string, string | null | undefined>,
  revision: string,
) =>
  reply(
    200,
    instanceProfileModelEntryDoc(values as Record<string, string | null>, {
      profile: PROFILE,
      server: SERVER,
      revision,
    }),
  )

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: SERVER, models: [ID], usedBy: ['default'] },
]
const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]
const MODEL_POOL: ModelProfile[] = [
  {
    id: ID,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
]

beforeEach(() => {
  startAt(HASH)
})

afterEach(() => {
  cleanup()
  startAt('')
})

async function openModel(options: BffOptions) {
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await within(main).findByRole('heading', {
    level: 3,
    name: en('model-profile-assets'),
  })
  return { bff, main }
}

async function openEntry(options: BffOptions) {
  startAt(instanceProfileModelHref(PROFILE, ID))
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: SERVER,
        models: [{ id: ID, keys: 10 }],
        usedBy: ['default'],
        revision: 'r1',
      }),
    modelProfile: () => reply(200, modelProfileDoc({}, { enabled: undefined })),
    serverProfile: () => reply(200, serverDoc({ Devices: ['CUDA0', 'ROCm0'] })),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    devices: DEVICES,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  return { bff, main }
}

/** The control of a field of the model page, by its key. */
/** A fixture key's row id: the two llama.cpp spellings the shared card
 * renames (brief 121, MP121.7). */
function idOf(key: string): string {
  if (key === 'temp') return fieldId('temperature')
  if (key === 'repeat-penalty') return fieldId('repetition-penalty')
  return fieldId(key)
}

function controlOf(key: string): HTMLInputElement {
  const el = document.getElementById(`${idOf(key)}-control`)
  expect(el, `#${idOf(key)}-control`).not.toBeNull()
  return el as HTMLInputElement
}

function typeIn(el: HTMLInputElement, value: string) {
  fireEvent.change(el, { target: { value } })
}

function saveButton(main: HTMLElement): HTMLElement {
  const bar = main.querySelector('.save-bar')
  expect(bar, 'the sticky Save bar').toBeTruthy()
  return within(bar as HTMLElement).getByRole('button', {
    name: en('save-button'),
  })
}

const entrySave = (main: HTMLElement): HTMLElement => {
  const bar = main.querySelector('.save-bar')
  expect(bar, 'the sticky Save bar').toBeTruthy()
  return within(bar as HTMLElement).getByRole('button', {
    name: en('save-button'),
  })
}

/** Opens every collapsed card, as a visitor does to reach its fields. */
function openCards(main: HTMLElement) {
  const closed = [
    ...main.querySelectorAll<HTMLElement>(
      '.card h3 button[aria-expanded="false"]',
    ),
  ]
  for (const b of closed) fireEvent.click(b)
}

const gpuBox = (id: string): HTMLInputElement => {
  const el = document.getElementById(`model-profile-gpu-box-${id}`)
  expect(el, `the GPU box ${id}`).not.toBeNull()
  return el as HTMLInputElement
}

/** The clash lines whose whole text is `sentence` (the value sits in a span.mono). */
function clashLines(main: HTMLElement, sentence: string): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('p.field-elsewhere')].filter(
    (p) => (p.textContent ?? '') === sentence,
  )
}

async function clashLine(
  main: HTMLElement,
  sentence: string,
): Promise<HTMLElement> {
  return waitFor(() => {
    const [line] = clashLines(main, sentence)
    expect(line, `the clash line: ${sentence}`).toBeDefined()
    return line as HTMLElement
  })
}

/** The ids a control says it is described by, as their texts, in order. */
function describedTexts(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? `(no #${id})`)
}

const MINE = `${MODELS_DIR}/mine.gguf`
const MINE_ROW = { path: MINE, size: 1000, shards: 1, category: null }

async function pickMine(main: HTMLElement) {
  const box = await within(main).findByRole('combobox', {
    name: en('model-profile-model-file'),
  })
  fireEvent.change(box, { target: { value: '' } })
  box.focus()
  fireEvent.keyDown(box, { key: 'ArrowDown' })
  fireEvent.click(
    await within(main).findByRole('option', { name: /mine\.gguf/ }),
  )
}

// ── 53.1: the clash line is body size: no field-hint on it ─────────────

test('53.1: the clash line of a generic field drops field-hint and keeps field-elsewhere', async () => {
  const { main } = await openModel({
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () => doc({ ...BASE, temp: '0.6' }, 'r2'),
    ),
    modelProfileSave: CONFLICT,
  })
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const line = await clashLine(main, en('field-changed-elsewhere', '0.6'))
  expect(line.classList, 'the class list').toContain('field-elsewhere')
  expect(line.classList, 'the class list').not.toContain('field-hint')
})

test('53.1: the clash line of a file picker drops field-hint and keeps field-elsewhere', async () => {
  const FRESH_MODEL = '/models/theirs.gguf'
  const { main } = await openModel({
    modelFiles: [MINE_ROW],
    modelProfile: reads(
      () => doc(BASE, 'r1'),
      () =>
        reply(
          200,
          modelProfileDoc(
            { ...BASE },
            { revision: 'r2', values: { ...BASE, model: FRESH_MODEL } },
          ),
        ),
    ),
    modelProfileSave: reads(
      () => CONFLICT(),
      () => reply(200, { revision: 'r3', running: [] }),
    ),
  })
  openCards(main)
  await pickMine(main)
  typeIn(controlOf('temp'), '0.5')
  fireEvent.click(saveButton(main))
  const line = await clashLine(main, en('field-changed-elsewhere', FRESH_MODEL))
  expect(line.classList, 'the class list').toContain('field-elsewhere')
  expect(line.classList, 'the class list').not.toContain('field-hint')
})

test('53.1: the clash line of the GPUs drops field-hint and keeps field-elsewhere', async () => {
  const { main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, device: 'ROCm0' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(main)
  openCards(main)
  await waitFor(() => expect(gpuBox('ROCm0')).toBeDefined())
  fireEvent.click(gpuBox('ROCm0'))
  fireEvent.click(entrySave(main))
  const line = await clashLine(main, en('field-changed-elsewhere', 'ROCm0'))
  expect(line.classList, 'the class list').toContain('field-elsewhere')
  expect(line.classList, 'the class list').not.toContain('field-hint')
})

test('53.1: the clash line of the Rules as text drops field-hint and keeps field-elsewhere', async () => {
  const BASE_OT = 'blk\\.0\\.=CUDA0'
  const { main } = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry({ ...ENTRY_BASE, 'override-tensor': BASE_OT }, 'r1'),
      () =>
        entry({ ...ENTRY_BASE, 'override-tensor': 'blk\\.2\\.=CUDA0' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(main)
  await waitFor(() =>
    expect(
      document.getElementById('model-profile-ot-text-control'),
    ).not.toBeNull(),
  )
  const rules = document.getElementById('model-profile-ot-text-control')
  fireEvent.change(rules as HTMLInputElement, {
    target: { value: 'blk\\.1\\.=CUDA0' },
  })
  fireEvent.blur(rules as HTMLInputElement)
  fireEvent.click(entrySave(main))
  const line = await clashLine(
    main,
    en('field-changed-elsewhere', 'blk\\.2\\.=CUDA0'),
  )
  expect(line.classList, 'the class list').toContain('field-elsewhere')
  expect(line.classList, 'the class list').not.toContain('field-hint')
})

// ── 53.3: the GPUs clash line sits above the rows ───────────────────────

/** The GPUs clash on the entry page, the line and its button in the page. */
async function gpuClash() {
  const opened = await openEntry({
    instanceProfileModelEntry: reads(
      () => entry(ENTRY_BASE, 'r1'),
      () => entry({ ...ENTRY_BASE, device: 'ROCm0' }, 'r2'),
    ),
    instanceProfileModelSave: () =>
      reply(409, { key: 'stale-revision', args: [] }),
  })
  openCards(opened.main)
  openCards(opened.main)
  await waitFor(() => expect(gpuBox('ROCm0')).toBeDefined())
  fireEvent.click(gpuBox('ROCm0'))
  fireEvent.click(entrySave(opened.main))
  const line = await clashLine(
    opened.main,
    en('field-changed-elsewhere', 'ROCm0'),
  )
  const use = within(opened.main).getByRole('button', {
    name: /^Use this value/,
  })
  const list = document.querySelector('ul.gpu-rows') as HTMLElement
  expect(list, 'the GPU rows').not.toBeNull()
  return { ...opened, line, use, list }
}

test('53.3: the GPUs clash line and its Use this value are the siblings right before ul.gpu-rows', async () => {
  const { line, use, list } = await gpuClash()
  expect(line.parentElement, "the line shares the list's parent").toBe(
    list.parentElement,
  )
  expect(use.parentElement, "the button shares the list's parent").toBe(
    list.parentElement,
  )
  expect(
    list.previousElementSibling,
    'the button comes right before the list',
  ).toBe(use)
  expect(
    use.previousElementSibling,
    'the line comes right before the button',
  ).toBe(line)
})

test('53.3: Tab reaches Use this value before the first row checkbox', async () => {
  const { use, list } = await gpuClash()
  const first = list.querySelector('input[type="checkbox"]') as HTMLElement
  expect(first, 'a row checkbox').not.toBeNull()
  expect(
    use.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the first row checkbox follows Use this value',
  ).not.toBe(0)
})

test('53.3: Use this value sets the fresh device, removes the line and focuses the first row checkbox', async () => {
  const { main, use, line, list } = await gpuClash()
  fireEvent.click(use)
  expect(gpuBox('ROCm0').checked, 'ROCm0 is the fresh device').toBe(true)
  expect(line.isConnected, 'the line is gone').toBe(false)
  const first = list.querySelector('input[type="checkbox"]')
  expect(document.activeElement, 'focus').toBe(first)
  expect(main.contains(first), 'the checkbox is on the page').toBe(true)
})

test('53.3: the fieldset is described by Changed, not saved. and then the clash line', async () => {
  const { line } = await gpuClash()
  const fieldset = gpuBox('ROCm0').closest('fieldset') as HTMLElement
  const texts = describedTexts(fieldset)
  const changed = texts.indexOf(en('field-changed'))
  const clash = texts.indexOf(line.textContent ?? '')
  expect(
    changed,
    'Changed, not saved. describes the fieldset',
  ).toBeGreaterThanOrEqual(0)
  expect(clash, 'the clash line describes it too').toBeGreaterThan(changed)
})

// ── 53.5: the New model profile form's choices stack ────────────────────

/** The pool read answered: its table, or the empty text of the pool. */
async function poolRead(main: HTMLElement, empty: string) {
  await waitFor(() => {
    const answered =
      main.querySelector('table') !== null ||
      within(main).queryByText(empty) !== null
    expect(answered, 'the pool read has not answered').toBe(true)
  })
}

/** The New model profile form, opened over `modelProfiles`. */
async function openNewModel(modelProfiles: ModelProfile[]) {
  startAt('#/profiles/model')
  fakeBff({ modelProfiles })
  render(<App />)
  const main = screen.getByRole('main')
  await poolRead(main, en('model-profiles-empty'))
  const opener = within(main).getByRole('button', {
    name: en('model-profiles-new'),
  })
  opener.focus()
  fireEvent.click(opener)
  return within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
}

const startFromControl = (form: HTMLElement): HTMLElement => {
  const group = within(form).getByRole('group', {
    name: en('model-profile-start-from'),
  })
  const control = group.querySelector('.field-control')
  expect(control, 'the Start from choices').not.toBeNull()
  return control as HTMLElement
}

test('53.5: with a profile to copy the Start from choices are the three, in a radio-list', async () => {
  const LIST: ModelProfile[] = [
    {
      id: 'Qwen3-27B',
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: true,
      model: '/m/q.gguf',
    },
    {
      id: 'Old-Coder',
      engine: 'llama.cpp',
      engineAvailable: true,
      enabled: false,
      model: '',
    },
  ]
  const form = await openNewModel(LIST)
  const control = startFromControl(form)
  expect(control.classList, 'the class list').toContain('radio-list')
  expect(
    control.querySelectorAll(':scope > label'),
    'three choices',
  ).toHaveLength(3)
})

test('53.5: with an empty pool the Start from choices are the two, in a radio-list', async () => {
  const form = await openNewModel([])
  const control = startFromControl(form)
  expect(control.classList, 'the class list').toContain('radio-list')
  expect(
    control.querySelectorAll(':scope > label'),
    'two choices',
  ).toHaveLength(2)
})

test('53.7: the server profile create form keeps its Start from row, with no radio-list', async () => {
  startAt('#/profiles/server')
  fakeBff({ serverProfiles: [] })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profiles-title'),
  })
  await poolRead(main, en('server-profiles-empty'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('server-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('server-profiles-new-title'),
  })
  const group = within(form).getByRole('group', {
    name: en('model-profile-start-from'),
  })
  const control = group.querySelector('.field-control') as HTMLElement
  expect(control, 'the Start from choices').not.toBeNull()
  expect(control.classList, 'the class list').not.toContain('radio-list')
})

test('53.7: the instance profile create form keeps its Start from row, with no radio-list', async () => {
  startAt('#/profiles/instance')
  fakeBff({ instanceProfiles: [] })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profiles-title'),
  })
  await poolRead(main, en('instance-profiles-empty'))
  fireEvent.click(
    within(main).getByRole('button', { name: en('instance-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('instance-profiles-new-title'),
  })
  const group = within(form).getByRole('group', {
    name: en('model-profile-start-from'),
  })
  const control = group.querySelector('.field-control') as HTMLElement
  expect(control, 'the Start from choices').not.toBeNull()
  expect(control.classList, 'the class list').not.toContain('radio-list')
})

// ── 53.8: the web's refusal of a models folder ──────────────────────────

test('53.8: the System page Notice of a refused folder reads the new text, with no ; and no # outside its parentheses', async () => {
  startAt('#/')
  fakeBff({
    settings: () =>
      reply(
        200,
        settingsWith({
          'node.models-dir': {
            value: 'models',
            effective: '/var/lib/private-ai/models',
            reason: { key: 'node-models-dir-refused', args: ['models'] },
          },
        }),
      ),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/system')
  const main = screen.getByRole('main')
  const notice = await waitFor(() => {
    const n = main.querySelector('.notice')
    expect(n).not.toBeNull()
    return n!
  })
  const text = notice.textContent?.replace(/\s+/g, ' ').trim() ?? ''
  expect(text).toBe(
    'ModelsDir in the [Node] section of manager.ini reads "models", which is not an absolute path or contains a semicolon or a number sign (#), so the default models folder applies. Write an absolute path without either.',
  )
  expect(text.replace('(#)', ''), 'the only # is the one named').not.toContain(
    '#',
  )
  expect(text, 'no bare ;').not.toContain(';')
})
