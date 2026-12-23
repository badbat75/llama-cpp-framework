// Brief 122 (fe/briefs/122-unknown-architecture-where-started.md) slice 122a,
// AR122.1 to AR122.4: the configuration page says in one muted line that the
// installed llama.cpp does not know the model's architecture. Names:
// `122 AR122.n:`. Green guards are marked.
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { instanceProfileModelHref } from './route.ts'
import {
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type ModelInfo,
} from './test/bff.ts'

const PROFILE = 'coder'
const SOURCE = '1ffa699d'
const SHADOW = '5e6f7a8b'
const ARCH = 'a-very-long-architecture-name-with-no-break-0123456789abcdefghij'
const UNKNOWN_TEXT = `The installed llama.cpp does not know this model's architecture, ${ARCH}, so it cannot load this model.`

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** A model-info answer of a good file, over `facts`. */
function info(facts: Record<string, unknown>): ModelInfo {
  return {
    model: '/m/qwen.gguf',
    info: {
      blockCount: 48,
      moe: false,
      expertCount: 0,
      expertUsed: 0,
      tensors: null,
      tensorsTruncated: false,
      mtpHeads: 0,
      ...facts,
    } as ModelInfo['info'],
    reason: null,
  }
}

const UNKNOWN = info({ architecture: ARCH, architectureKnown: false })

/** The configuration page of `entry`, quiet, with its summary line. */
async function page(
  modelInfo: BffOptions['modelInfo'],
  extra: Record<string, unknown> = {},
  entry = SOURCE,
) {
  startAt(instanceProfileModelHref(PROFILE, entry))
  const bff = fakeBff({
    modelInfo,
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE, model: entry, name: 'Qwen-fast', ...extra },
        ),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  await quiet(bff)
  const summary = main.querySelector('#instance-profile-entry-summary')!
  const name = within(main).getByRole('textbox', {
    name: en('instance-profile-shadow-name'),
  })
  return { bff, main, summary, field: name.closest('.field')! }
}

/** No line anywhere, and nothing, not even an empty element, before the name field. */
function expectNoLine(p: Awaited<ReturnType<typeof page>>) {
  expect(p.main.textContent).not.toContain(
    "does not know this model's architecture",
  )
  expect(p.summary.nextElementSibling).toBe(p.field)
}

test('122 AR122.1/2: architectureKnown false shows one muted p between the summary and the name field, the architecture in span.mono, no live region', async () => {
  const { summary, field } = await page(UNKNOWN)
  const line = summary.nextElementSibling!
  expect(line.matches('p.muted'), 'a muted p after the summary').toBe(true)
  expect(line.textContent).toBe(UNKNOWN_TEXT)
  expect(line.querySelector('span.mono')?.textContent).toBe(ARCH)
  expect(line.nextElementSibling, 'then the name field').toBe(field)
  expect(
    line.closest('[role="status"], [role="alert"], [aria-live]'),
  ).toBeNull()
  expect(line.querySelector('a, button, svg'), 'text only').toBeNull()
})

test('122 AR122.1: a switched-off Shadow shows the line from its original model facts', async () => {
  const { bff, summary } = await page(
    UNKNOWN,
    { shadowOf: { id: SOURCE, name: 'Qwen3-27B' }, enabled: false },
    SHADOW,
  )
  expect(
    bff.calls
      .filter((c) => c.path.includes('/model-info'))
      .map((c) => c.path.split('?')[0]),
    'the facts read are the original ones',
  ).toEqual([`/api/profiles/model/${SOURCE}/model-info`])
  // Brief 128: a Shadow draws the Model profile field between the two.
  const model = summary.nextElementSibling!
  expect(model.matches('.field'), 'then the model field').toBe(true)
  expect(model.querySelector('select')).not.toBeNull()
  expect(model.nextElementSibling?.textContent).toBe(UNKNOWN_TEXT)
})

test('122 AR122.3 (guard): a Strata configuration never shows the line, even when the read says false', async () => {
  const p = await page(UNKNOWN, { engine: 'strata' })
  expect(
    p.bff.calls.some((c) => c.path.includes('/model-info')),
    'the facts were read',
  ).toBe(true)
  expectNoLine(p)
})

for (const [label, modelInfo] of [
  ['true', info({ architecture: ARCH, architectureKnown: true })],
  ['null', info({ architecture: ARCH, architectureKnown: null })],
  ['a missing key', info({ architecture: ARCH })],
  ['false with no architecture', info({ architectureKnown: false })],
  [
    'false with a non-string architecture',
    info({ architecture: 7, architectureKnown: false }),
  ],
  [
    'a read with a reason',
    {
      model: '/m/qwen.gguf',
      info: null,
      reason: { key: 'model-info-missing', args: ['/m/qwen.gguf'] },
    },
  ],
  ['a failed read', () => reply(500, {})],
] as const) {
  test(`122 AR122.4 (guard): ${label} shows no line and no empty element`, async () => {
    expectNoLine(await page(modelInfo))
  })
}
