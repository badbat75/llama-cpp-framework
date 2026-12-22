// Brief 116 (fe/briefs/116-architecture-and-catalog.md) part 1, CL116.1 to
// CL116.4: the model page says when the installed llama.cpp does not know the
// architecture of the saved file. The English of the two new texts is the
// brief's, written as literals. Names: `116 CL116.n:`. Green guards are marked.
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
import {
  MODELS_DIR,
  fakeBff,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  en,
  type BffOptions,
  type ModelInfo,
} from './test/bff.ts'

const ID = 'Qwen3-27B'
const LISTED = `${MODELS_DIR}/qwen/Qwen3-27B-Q8_0.gguf`
const ARCH = 'a-very-long-architecture-name-with-no-break-0123456789abcdefghij'
const UNKNOWN_TEXT = `The installed llama.cpp does not know this model's architecture, ${ARCH}, so it cannot load this model.`
const NEXT_TEXT =
  'Update llama.cpp to a release that supports it, or choose another model file in the Assets card.'

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

/** A model-info answer of a good file, over `facts`. */
function info(facts: Record<string, unknown>): ModelInfo {
  return {
    model: LISTED,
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

async function page(options: BffOptions = {}, engine = 'llama.cpp') {
  startAt(`#/profiles/model/${ID}`)
  const bff = fakeBff({
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({ model: LISTED }, { id: ID, engine, revision: 'r1' }),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await new Promise((r) => setTimeout(r, 30))
  return { bff, main }
}

const noticeIn = (main: HTMLElement) =>
  Array.from(main.querySelectorAll('div.notice')).find((n) =>
    (n.textContent ?? '').includes("does not know this model's architecture"),
  ) as HTMLElement | undefined

/** The Assets card: the page's first llama.cpp card. */
function assetsCard(main: HTMLElement): HTMLElement {
  return main
    .querySelector<HTMLElement>('#model-profile-card-assets')!
    .closest('section')!
}

test('116 CL116.2/3: architectureKnown false with a name shows the notice above the first llama.cpp card, two p, the name in span.mono', async () => {
  const { main } = await page({
    modelInfo: info({ architecture: ARCH, architectureKnown: false }),
  })
  await waitFor(() => expect(noticeIn(main)).toBeDefined())
  const notice = noticeIn(main)!
  const ps = Array.from(notice.querySelectorAll('p'))
  expect(ps.map((p) => p.textContent)).toEqual([UNKNOWN_TEXT, NEXT_TEXT])
  expect(ps[0]!.querySelector('span.mono')?.textContent).toBe(ARCH)
  expect(
    notice.children,
    'one inner div, the notice is a flex row',
  ).toHaveLength(1)
  expect(notice.firstElementChild!.tagName).toBe('DIV')
  const wrapper = notice.closest('[role="status"]')
  expect(wrapper, 'inside an always-mounted status').not.toBeNull()
  // Brief 121 (MP121.8): with one engine the notice stays above the page's
  // first llama.cpp card.
  expect(wrapper!.nextElementSibling, 'above the first llama.cpp card').toBe(
    assetsCard(main),
  )
})

test('116 CL116.4: the status wrapper is mounted empty while there is no warning, and the notice is no alert', async () => {
  const { main } = await page({
    modelInfo: info({ architecture: 'qwen3', architectureKnown: true }),
  })
  const wrapper = assetsCard(main).previousElementSibling as HTMLElement
  expect(
    wrapper.getAttribute('role'),
    'a status right above the first llama.cpp card',
  ).toBe('status')
  expect(wrapper.children, 'empty: no box').toHaveLength(0)
  expect(wrapper.textContent).toBe('')
  expect(main.querySelector('div.notice [role="alert"]')).toBeNull()
})

for (const [label, facts] of [
  ['true', { architecture: 'qwen3', architectureKnown: true }],
  ['null', { architecture: 'qwen3', architectureKnown: null }],
  ['a missing key', { architecture: 'qwen3' }],
  ['false with no architecture', { architectureKnown: false }],
  [
    'false with an empty architecture',
    { architecture: '', architectureKnown: false },
  ],
  [
    'false with a non-string architecture',
    { architecture: 7, architectureKnown: false },
  ],
  ['a non-boolean known', { architecture: 'qwen3', architectureKnown: 'no' }],
] as const) {
  test(`116 CL116.1/2 (guard): ${label} shows no warning and no empty box`, async () => {
    const { main } = await page({ modelInfo: info(facts) })
    expect(noticeIn(main)).toBeUndefined()
    const wrapper = assetsCard(main).previousElementSibling
    expect(wrapper?.getAttribute('role'), 'the notice wrapper').toBe('status')
    expect(wrapper?.childElementCount, 'no empty box').toBe(0)
  })
}

test('116 CL116.2 (guard): a read with a reason, and a failed read, show no warning', async () => {
  const a = await page({
    modelInfo: {
      model: LISTED,
      info: null,
      reason: { key: 'model-info-missing', args: [LISTED] },
    },
  })
  expect(noticeIn(a.main)).toBeUndefined()
  cleanup()
  const b = await page({ modelInfo: () => reply(500, {}) })
  expect(noticeIn(b.main)).toBeUndefined()
})

test('116 CL116.2: a Strata profile shows no warning even when the read says false', async () => {
  const { main } = await page(
    { modelInfo: info({ architecture: ARCH, architectureKnown: false }) },
    'strata',
  )
  expect(noticeIn(main)).toBeUndefined()
})

test('116 CL116.4: a Reload whose read turns the warning on shows it', async () => {
  let profile = 0
  let infoReads = 0
  startAt(`#/profiles/model/${ID}`)
  const bff = fakeBff({
    modelProfile: () => {
      profile += 1
      if (profile === 2)
        return reply(503, { key: 'client-unavailable', args: [] })
      return reply(
        200,
        modelProfileDoc({ model: LISTED }, { id: ID, revision: 'r1' }),
      )
    },
    modelProfileSave: () =>
      reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
    modelInfo: () =>
      reply(
        200,
        infoReads++ === 0
          ? info({ architecture: ARCH, architectureKnown: true })
          : info({ architecture: ARCH, architectureKnown: false }),
      ),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await new Promise((r) => setTimeout(r, 30))
  expect(noticeIn(main), 'none at the first read').toBeUndefined()
  const ctx = main.querySelector<HTMLInputElement>('input[type="text"]')
  void ctx
  // A save the file changed under (409) whose read again fails offers Reload.
  const first = within(main)
    .getAllByRole('textbox')
    .find(
      (t) => (t as HTMLInputElement).value !== undefined,
    ) as HTMLInputElement
  fireEvent.change(first, { target: { value: first.value + '1' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(en('save-rebase-failed'))
  fireEvent.click(within(main).getByRole('button', { name: en('save-reload') }))
  fireEvent.click(
    within(
      await screen.findByRole('dialog', { name: en('discard-title') }),
    ).getByRole('button', { name: en('discard-confirm') }),
  )
  await waitFor(() => expect(noticeIn(main)).toBeDefined())
  expect(bff.calls.filter((c) => c.path.endsWith('/model-info'))).toHaveLength(
    2,
  )
})

/** The page with a warning on at the first read; each later model-info read answers `later`. */
async function warnedThen(later: () => Response, conflict: boolean) {
  let profile = 0
  let infoReads = 0
  startAt(`#/profiles/model/${ID}`)
  const bff = fakeBff({
    modelProfile: () => {
      profile += 1
      if (conflict && profile === 2)
        return reply(503, { key: 'client-unavailable', args: [] })
      return reply(
        200,
        modelProfileDoc({ model: LISTED }, { id: ID, revision: 'r1' }),
      )
    },
    ...(conflict
      ? {
          modelProfileSave: () =>
            reply(409, { key: 'model-profile-changed-elsewhere', args: [] }),
        }
      : {}),
    modelInfo: () =>
      infoReads++ === 0
        ? reply(200, info({ architecture: ARCH, architectureKnown: false }))
        : later(),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: ID })
  await waitFor(() => expect(noticeIn(main)).toBeDefined())
  return { bff, main }
}

async function editAndSave(main: HTMLElement) {
  const first = within(main)
    .getAllByRole('textbox')
    .find(
      (t) => (t as HTMLInputElement).value !== undefined,
    ) as HTMLInputElement
  fireEvent.change(first, { target: { value: first.value + '1' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
}

for (const [label, later] of [
  [
    'answers model-info-missing',
    () =>
      reply(200, {
        model: LISTED,
        info: null,
        reason: { key: 'model-info-missing', args: [LISTED] },
      }),
  ],
  ['fails', () => reply(500, {})],
] as const) {
  test(`116 CL116.2 (review D1): a Reload whose read ${label} takes the warning away: it never outlives its file`, async () => {
    const { bff, main } = await warnedThen(later, true)
    await editAndSave(main)
    await within(main).findByText(en('save-rebase-failed'))
    fireEvent.click(
      within(main).getByRole('button', { name: en('save-reload') }),
    )
    fireEvent.click(
      within(
        await screen.findByRole('dialog', { name: en('discard-title') }),
      ).getByRole('button', { name: en('discard-confirm') }),
    )
    // The page is settled again (cards back, both reads answered) before the absence is judged.
    await waitFor(() =>
      expect(
        document.getElementById('model-profile-card-assets'),
      ).not.toBeNull(),
    )
    await new Promise((r) => setTimeout(r, 50))
    expect(
      bff.calls.filter((c) => c.path.endsWith('/model-info')),
      'the Reload read the facts again',
    ).toHaveLength(2)
    expect(noticeIn(main), 'the old warning is gone').toBeUndefined()
  })

  test(`116 CL116.2 (review D1): a save whose read again ${label} takes the warning away`, async () => {
    const { bff, main } = await warnedThen(later, false)
    await editAndSave(main)
    await waitFor(() =>
      expect(bff.to('PUT', `/api/profiles/model/${ID}`)).toHaveLength(1),
    )
    await waitFor(() =>
      expect(
        bff.calls.filter((c) => c.path.endsWith('/model-info')).length,
        'the save read the facts again',
      ).toBeGreaterThanOrEqual(2),
    )
    await waitFor(() => expect(noticeIn(main)).toBeUndefined())
  })
}
