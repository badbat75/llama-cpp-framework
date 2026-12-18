// Brief 108d (fe/briefs/108-default-box.md, section 108d and its section 4):
// every default named in its hint (DB108d.1, .2, .5) and what a ticked Strata
// control shows (DB108d.4, .6). The hint texts are pinned in full against
// `en_US.json` (src/test/hints108d.ts holds the brief's strings); the
// `strata-entry-gpu-hint` waits on the brief's question 5.3 and is not pinned.
// How the muted words are drawn (the disabled input's value or its placeholder)
// is the coder's: a test reads either. Colour and 320 px are the UX check's.
// A test never drives a control whose box is ticked: it unticks first.
// Names `DB108d.n:`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import { HINTS_108D, WORDS_108D } from './test/hints108d.ts'

const FILE: Record<string, string> = JSON.parse(
  readFileSync(join(__dirname, 'strings', 'en_US.json'), 'utf8'),
)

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

// ── DB108d.5: the hints, in full ────────────────────────────────────────

test.each(Object.entries(HINTS_108D))(
  'DB108d.5: the hint %s is the brief text',
  (key, text) => {
    expect(FILE[key]).toBe(text)
  },
)

test.each(Object.entries(WORDS_108D))(
  'DB108d.4: the default words %s is the brief text',
  (key, text) => {
    expect(FILE[key]).toBe(text)
  },
)

test('DB108d.5: the load-mode hint names the ROCm rule in its second line', () => {
  const second = (FILE['model-profile-load-mode-hint'] ?? '').split('\n')[1]
  expect(second).toBe(
    "Default: none on an instance that runs on ROCm GPUs (Linux), the framework's; auto everywhere else (llama.cpp's own). A value in the models file's [*] section wins over both.",
  )
})

test('DB108d.5: no Strata hint says "not documented" or "strata serve\'s own"', () => {
  const bad = Object.entries(FILE)
    .filter(
      ([key]) =>
        /^strata-.*-hint$/.test(key) && key !== 'strata-entry-gpu-hint',
    )
    .filter(([, text]) => /not documented|strata serve's own/i.test(text))
    .map(([key]) => key)
  expect(bad).toEqual([])
})

test('DB108d.2: every boxed Strata field hint holds a default line', () => {
  const keys = Object.keys(HINTS_108D).filter(
    (k) => /^strata-.*-hint$/.test(k) && !/arch|tokenizer/.test(k),
  )
  const bad = keys.filter((k) => !/(^|\n)default = /.test(FILE[k] ?? ''))
  expect(bad).toEqual([])
})

// ── DB108d.6: what a ticked Strata control shows ────────────────────────

/** One Default box row: its page, label key, what ticked shows (a value: the
 * plain number; words: the key of the default words), and a file value the
 * row may hold, for the never-sent test. */
type Row = {
  label: string
  value?: string
  words?: string
  loaded: string
  key: string
}

const SERVER_PUT = '/api/profiles/server/default'
const MODEL_PUT = '/api/profiles/model/strata-a'
const PROFILE = 'strata-ip'
const ENTRY = 'a1b2c3d4'
const ENTRY_PUT = `/api/profiles/instance/${PROFILE}/models/${ENTRY}`

const SERVER_ROWS: Row[] = [
  { label: 'strata-server-parallel', key: 'Parallel', value: '1', loaded: '4' },
  {
    label: 'strata-server-shutdown',
    key: 'ShutdownTimeout',
    value: '30',
    loaded: '45',
  },
  {
    label: 'strata-server-hosts',
    key: 'AllowedHosts',
    words: 'field-default-words-hosts',
    loaded: 'gw.lan',
  },
]

const ENTRY_ROWS: Row[] = [
  {
    label: 'strata-entry-replicas',
    key: 'replicas',
    words: 'field-default-words-off',
    loaded: '2',
  },
  {
    label: 'strata-entry-context',
    key: 'max-context',
    value: '4096',
    loaded: '8192',
  },
  {
    label: 'strata-entry-prefill',
    key: 'prefill',
    words: 'field-default-words-engine',
    loaded: '1024',
  },
  {
    label: 'strata-entry-reserve',
    key: 'vram-reserve-mib',
    value: '700',
    loaded: '900',
  },
  {
    label: 'strata-entry-conv-mib',
    key: 'conversation-cache-mib',
    words: 'field-default-words-conv-mib',
    loaded: '2048',
  },
  {
    label: 'strata-entry-conv-slots',
    key: 'conversation-cache-slots',
    value: '4',
    loaded: '6',
  },
  {
    label: 'strata-entry-adapt-every',
    key: 'adapt-every',
    words: 'field-default-words-engine',
    loaded: '2',
  },
  {
    label: 'strata-entry-adapt-swaps',
    key: 'adapt-swaps',
    words: 'field-default-words-engine',
    loaded: '100',
  },
]

const MODEL_ROWS: Row[] = [
  {
    label: 'strata-model-spec',
    key: 'spec',
    words: 'field-default-words-engine',
    loaded: '4',
  },
  {
    label: 'strata-model-spec-min-p',
    key: 'spec-min-p',
    words: 'field-default-words-engine',
    loaded: '0.5',
  },
  ...(
    [
      ['strata-model-temperature', 'temperature', '0.7'],
      ['strata-model-top-p', 'top-p', '0.9'],
      ['strata-model-top-k', 'top-k', '20'],
      ['strata-model-min-p', 'min-p', '0.1'],
      ['strata-model-presence', 'presence-penalty', '0.5'],
      ['strata-model-repetition', 'repetition-penalty', '1.1'],
    ] as const
  ).map(([label, key, loaded]) => ({
    label,
    key,
    words: 'field-default-words-card',
    loaded,
  })),
]

type Open = {
  bff: ReturnType<typeof fakeBff>
  main: HTMLElement
  put: string
}

function openCards(main: HTMLElement, cards: string[]) {
  for (const card of cards) {
    const toggle = within(main).getByRole('button', { name: en(card) })
    if (toggle.getAttribute('aria-expanded') === 'false')
      fireEvent.click(toggle)
  }
}

async function serverPage(values: Record<string, string>): Promise<Open> {
  startAt('#/profiles/server/default')
  const bff = fakeBff({
    profileNames: {
      server: { default: 'default' },
      instance: { default: 'Main profile' },
      model: {},
    },
    serverProfile: () =>
      reply(200, {
        id: 'default',
        name: 'default',
        engine: 'strata',
        engineAvailable: true,
        values,
        defaults: {
          ShutdownTimeout: '30',
          AnswerRoom: 'on',
          ReasoningCloseRetry: 'off',
        },
        backends: ['hip'],
        tags: [],
        revision: 'r-strata-1',
        usedBy: ['default'],
        instance: 'default',
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'group',
    { name: en('strata-server-parallel') },
    { timeout: 1500 },
  )
  return { bff, main, put: SERVER_PUT }
}

async function entryPage(values: Record<string, string>): Promise<Open> {
  startAt(instanceProfileModelHref(PROFILE, ENTRY))
  const none = Object.fromEntries(
    Object.keys(instanceProfileModelEntryDoc().values).map((k) => [k, null]),
  )
  const options: BffOptions = {
    instanceProfiles: [
      {
        id: PROFILE,
        engine: 'strata',
        engineAvailable: true,
        server: 'strata-edge',
        models: ['strata-a'],
        usedBy: [],
      },
    ],
    serverProfiles: [
      { id: 'strata-edge', engine: 'strata', engineAvailable: true, tags: [] },
    ],
    modelProfiles: [
      {
        id: 'strata-a',
        engine: 'strata',
        engineAvailable: true,
        usedBy: [PROFILE],
        model: '',
      },
    ],
    profileNames: {
      server: { 'strata-edge': 'Edge' },
      instance: { [PROFILE]: 'Strata' },
      model: { 'strata-a': 'strata-a' },
    },
    instanceProfile: () =>
      reply(200, {
        id: PROFILE,
        server: 'strata-edge',
        models: [
          {
            id: ENTRY,
            name: 'Qwen-fast',
            keys: 3,
            enabled: true,
            shadowOf: null,
          },
        ],
        usedBy: [],
        revision: 'r1',
      }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          { ...none, ...values },
          {
            profile: PROFILE,
            server: 'strata-edge',
            model: ENTRY,
            name: 'Qwen-fast',
            shadowOf: { id: 'strata-a', name: 'strata-a' },
            engine: 'strata',
            engineAvailable: true,
            enabled: true,
            revision: 'r-108d-1',
          },
        ),
      ),
    serverProfile: () =>
      reply(200, {
        id: 'strata-edge',
        name: 'strata-edge',
        engine: 'strata',
        engineAvailable: true,
        values: { Backend: 'hip' },
        backends: ['hip'],
        revision: 'r-s1',
        usedBy: [],
        tags: [],
      }),
    modelProfile: () =>
      reply(200, {
        id: 'strata-a',
        name: 'strata-a',
        engine: 'strata',
        engineAvailable: true,
        values: {
          pack: '/var/lib/private-ai/strata/packs/qwen',
          native: '/var/lib/private-ai/strata/models/qwen.gguf',
        },
        projectUrl: null,
        revision: 'r-strata-m1',
        usedBy: [],
        tags: [],
        shadows: [],
      }),
  }
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  openCards(main, [
    'strata-entry-placement',
    'strata-entry-memory',
    'strata-entry-adaptive',
  ])
  return { bff, main, put: ENTRY_PUT }
}

async function modelPage(values: Record<string, string>): Promise<Open> {
  startAt('#/profiles/model/strata-a')
  const bff = fakeBff({
    profileNames: {
      server: {},
      instance: {},
      model: { 'strata-a': 'strata-a' },
    },
    modelProfile: () =>
      reply(200, {
        id: 'strata-a',
        name: 'strata-a',
        engine: 'strata',
        engineAvailable: true,
        values: {
          pack: '/var/lib/private-ai/strata/packs/qwen',
          native: '/var/lib/private-ai/strata/models/qwen.gguf',
          ...values,
        },
        projectUrl: null,
        revision: 'r-strata-m1',
        usedBy: [],
        tags: [],
        shadows: [],
      }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole(
    'heading',
    { name: en('strata-model-files') },
    { timeout: 1500 },
  )
  openCards(main, ['strata-model-speculation', 'strata-model-sampling'])
  return { bff, main, put: MODEL_PUT }
}

const PAGES: {
  name: string
  open: (v: Record<string, string>) => Promise<Open>
  rows: Row[]
}[] = [
  { name: 'the Strata server profile', open: serverPage, rows: SERVER_ROWS },
  { name: 'the Strata configuration', open: entryPage, rows: ENTRY_ROWS },
  { name: 'the Strata model profile', open: modelPage, rows: MODEL_ROWS },
]

const group = (main: HTMLElement, label: string) =>
  within(main).getByRole('group', { name: en(label) })
const boxOf = (main: HTMLElement, label: string) =>
  within(group(main, label)).getByRole('checkbox', {
    name: en('field-default'),
  }) as HTMLInputElement
const inputOf = (main: HTMLElement, label: string) =>
  within(group(main, label)).getByRole('textbox', {
    name: en(label),
  }) as HTMLInputElement

/** What a disabled input shows: its value, else its placeholder. */
function shownIn(input: HTMLInputElement): string {
  return input.value !== '' ? input.value : input.placeholder
}

function save(main: HTMLElement) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
}

function changedMark(main: HTMLElement, label: string) {
  return within(group(main, label)).queryByText(en('field-changed'))
}

for (const page of PAGES) {
  const valued = page.rows.filter((r) => r.value !== undefined)
  const worded = page.rows.filter((r) => r.words !== undefined)

  test.each(valued.map((r) => [r.label, r] as const))(
    `DB108d.6: on ${page.name} the ticked %s shows its plain default number, disabled`,
    async (_label, r) => {
      const { main } = await page.open({})
      expect(boxOf(main, r.label).checked).toBe(true)
      const input = inputOf(main, r.label)
      expect(input.disabled).toBe(true)
      expect(input.value).toBe(r.value)
    },
  )

  test.each(valued.map((r) => [r.label, r] as const))(
    `DB108d.6: on ${page.name} unticking %s starts at the default number, marks it changed and Save sends it`,
    async (_label, r) => {
      const { bff, main, put } = await page.open({})
      fireEvent.click(boxOf(main, r.label))
      const input = inputOf(main, r.label)
      expect(input.disabled).toBe(false)
      expect(input.value).toBe(r.value)
      expect(changedMark(main, r.label)).not.toBeNull()
      save(main)
      await within(main).findByText(en('save-saved'))
      const body = bff.to('PUT', put)[0]!.body as {
        values: Record<string, unknown>
      }
      expect(body.values).toEqual({ [r.key]: r.value })
    },
  )

  test.each(worded.map((r) => [r.label, r] as const))(
    `DB108d.6: on ${page.name} the ticked %s shows its default words, disabled`,
    async (_label, r) => {
      const { main } = await page.open({})
      expect(boxOf(main, r.label).checked).toBe(true)
      const input = inputOf(main, r.label)
      expect(input.disabled).toBe(true)
      expect(shownIn(input)).toBe(en(r.words!))
    },
  )

  test.each(worded.map((r) => [r.label, r] as const))(
    `DB108d.6: on ${page.name} unticking %s starts the input empty`,
    async (_label, r) => {
      const { main } = await page.open({})
      fireEvent.click(boxOf(main, r.label))
      const input = inputOf(main, r.label)
      expect(input.disabled).toBe(false)
      expect(input.value).toBe('')
    },
  )

  test.each(page.rows.map((r) => [r.label, r] as const))(
    `DB108d.4: on ${page.name} ticking %s over a file value sends null, never the words or the number`,
    async (_label, r) => {
      const { bff, main, put } = await page.open({ [r.key]: r.loaded })
      expect(boxOf(main, r.label).checked).toBe(false)
      fireEvent.click(boxOf(main, r.label))
      save(main)
      await within(main).findByText(en('save-saved'))
      const body = bff.to('PUT', put)[0]!.body as {
        values: Record<string, unknown>
      }
      expect(body.values).toEqual({ [r.key]: null })
    },
  )
}
