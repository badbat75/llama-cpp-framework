// Brief 38 (fe/briefs/38-file-pickers.md), slice 38S: the Search Hugging Face
// dialog on the main model's Hugging Face choice, on both hosts (the New model
// profile form and the model profile page's Assets card). 38 S.12 is the
// designer's review; its dialog states are the Search states of fe/ux/check.js.
// The new texts are the brief's section 4 English, written as literals here (the
// strings file is the coder's): a pin that read them through the file would be
// a tautology. The search answer is the shape of 38 H.1.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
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
  HF_FILES,
  HF_REPO,
  deferred,
  en,
  fakeBff,
  hfFilesBody,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type HfFileRow,
} from './test/bff.ts'

const T = {
  open: 'Search Hugging Face for Hugging Face repo',
  title: 'Search Hugging Face',
  query: 'Search',
  sort: 'Sort by',
  button: 'Search',
  choose: 'Choose',
  cancel: 'Cancel',
  back: 'Back to results',
  empty: 'Type what to search for.',
  running: (q: string) => `Searching Hugging Face for ${q}…`,
  count: (n: number) => `${n} repos found.`,
  one: '1 repo found.',
  more: (n: number) =>
    `Showing the first ${n}: add words to narrow the search.`,
  none: (q: string) =>
    `No GGUF repo on Hugging Face matches ${q}. Try fewer or other words.`,
  picked: (v: string) => `${v} picked.`,
}

const ID = 'Qwen3-27B'
const OUTSIDE = '/elsewhere/odd-model.gguf'

type Repo = {
  repo: string
  downloads: number
  likes: number
  updated: string | null
  gated: boolean
  params: number | null
  kind: 'moe' | 'dense' | null
  quants: string[]
  mmproj: boolean
}

const QWEN: Repo = {
  repo: 'unsloth/Qwen3-8B-GGUF',
  downloads: 1_234_567,
  likes: 644_600,
  updated: '2026-11-20T10:00:00.000Z',
  gated: false,
  params: 8_200_000_000,
  kind: 'dense',
  quants: ['Q2_K', 'Q3_K_M', 'Q4_K_M', 'Q5_K_M', 'Q6_K', 'Q8_0', 'F16'],
  mmproj: false,
}
const GEMMA: Repo = {
  repo: 'google/gemma-3-12b-it-GGUF',
  downloads: 900,
  likes: 12,
  updated: null,
  gated: true,
  params: null,
  kind: null,
  quants: ['Q4_K_M'],
  mmproj: true,
}
const LLAMA: Repo = {
  ...QWEN,
  repo: 'bartowski/Llama-3.1-8B-GGUF',
  downloads: 5,
  likes: 1,
  kind: 'moe',
  params: 30_500_000_000,
  quants: ['Q4_K_M'],
}

function body(
  repos: Repo[],
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    query: 'qwen3',
    sort: 'downloads',
    spec: null,
    more: false,
    repos,
    ...extra,
  }
}

const NO_DEFAULT: HfFileRow[] = HF_FILES.map((r) => ({ ...r, default: false }))

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  Element.prototype.scrollIntoView = () => {}
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
  localStorage.clear()
})

type Bff = ReturnType<typeof fakeBff>
type Opened = { bff: Bff; root: HTMLElement; main: HTMLElement }
type Host = {
  name: string
  open: (options?: BffOptions) => Promise<Opened>
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

async function flush(n = 3) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

const create: Host = {
  name: 'create form',
  async open(options = {}) {
    startAt('#/profiles/model')
    const bff = fakeBff(options)
    render(<App />)
    const main = screen.getByRole('main')
    await within(main).findByRole('table', { name: en('model-profiles-title') })
    press(within(main).getByRole('button', { name: en('model-profiles-new') }))
    const root = await within(main).findByRole('form', {
      name: en('model-profiles-new-title'),
    })
    return { bff, root, main }
  },
}

const assets: Host = {
  name: 'Assets card',
  async open(options = {}) {
    startAt(`#/profiles/model/${ID}`)
    localStorage.setItem('pai-cards:model-profile', '[]')
    const bff = fakeBff({
      modelProfile: () =>
        reply(200, modelProfileDoc({ model: OUTSIDE }, { revision: 'r1' })),
      ...options,
    })
    render(<App />)
    const main = screen.getByRole('main')
    await within(main).findByRole('heading', { level: 1, name: ID })
    await waitFor(() =>
      expect(
        document.getElementById('model-profile-assets-body'),
      ).not.toBeNull(),
    )
    return {
      bff,
      root: document.getElementById('model-profile-assets-body')!,
      main,
    }
  },
}

const HOSTS = [create, assets]

const openButton = (root: HTMLElement) =>
  within(root).getByRole('button', { name: T.open })
const repoBox = (root: HTMLElement) =>
  within(root).getByRole('textbox', {
    name: en('model-profile-hf-repo'),
  }) as HTMLInputElement
const dlg = () => screen.getByRole('dialog', { name: T.title })
const queryBox = (d: HTMLElement) =>
  within(d).getByRole('searchbox', { name: T.query }) as HTMLInputElement
const sortBox = (d: HTMLElement) =>
  within(d).getByRole('combobox', { name: T.sort }) as HTMLSelectElement
const searchBtn = (d: HTMLElement) =>
  within(d).getByRole('button', { name: T.button })
const repoBtn = (d: HTMLElement, repo: string) =>
  within(d).getByRole('button', { name: repo })
const flat = (el: Element | null) =>
  (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
const searches = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/search?'))
const listings = (bff: Bff) =>
  bff.calls.filter((c) => c.path.startsWith('/api/hf/files?'))
const param = (path: string, key: string) =>
  new URLSearchParams(path.split('?')[1]).get(key)

/** The Hugging Face choice checked, then Search pressed. */
async function openSearch(h: Host, options?: BffOptions) {
  const o = await h.open(options)
  press(within(o.root).getByRole('radio', { name: en('model-source-hf') }))
  const opener = openButton(o.root)
  press(opener)
  await screen.findByRole('dialog', { name: T.title })
  return { ...o, opener, d: dlg() }
}

/** Type a query and press Search; resolves when the answer is on screen. */
async function search(d: HTMLElement, q: string) {
  fireEvent.change(queryBox(d), { target: { value: q } })
  press(searchBtn(d))
  await flush()
}

const RESULTS = { hfSearch: body([QWEN, GEMMA, LLAMA]) }

/** Search done, the results of RESULTS showing. */
async function withResults(h: Host, options: BffOptions = {}) {
  const o = await openSearch(h, { ...RESULTS, ...options })
  await search(o.d, 'qwen3')
  return o
}

/** A result pressed and its quants read. */
async function withQuants(h: Host, options: BffOptions = {}) {
  const o = await withResults(h, options)
  press(repoBtn(o.d, QWEN.repo))
  await within(o.d).findByRole('heading', { level: 3, name: QWEN.repo })
  await within(o.d).findAllByRole('radio')
  return o
}

for (const h of HOSTS) {
  test(`38 S.1: the ${h.name} Hugging Face choice has "${T.open}" after Show quants, opening the modal "${T.title}" in document.body with the focus on the query`, async () => {
    const o = await h.open()
    press(within(o.root).getByRole('radio', { name: en('model-source-hf') }))
    const show = within(o.root).getByRole('button', {
      name: en('hf-show-quants'),
    })
    const b = openButton(o.root)
    expect(
      show.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING,
      'after Show quants',
    ).toBeTruthy()
    expect(b.textContent).toContain('Search Hugging Face')
    expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
    press(b)
    const d = await screen.findByRole('dialog', { name: T.title })
    expect(dialogs.opened, 'opened with showModal()').toContain(d)
    expect(d.parentElement, 'portalled into body').toBe(document.body)
    expect(d.querySelector('h2')?.textContent).toBe(T.title)
    expect(within(d).getByRole('search', { name: T.title })).toBeTruthy()
    expect(document.activeElement).toBe(queryBox(d))
  })

  test(`38 S.6: the ${h.name} 401 closes the dialog and the field shows session-ended-retry with Sign in focused`, async () => {
    const { root, d } = await openSearch(h, {
      hfSearch: () => reply(401, { key: 'session-required', args: [] }),
    })
    await search(d, 'qwen3')
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    await within(root).findByText(en('session-ended-retry'))
    expect(document.activeElement).toBe(
      within(root).getByRole('button', { name: en('session-sign-in') }),
    )
  })

  test(`38 S.10: the ${h.name} Choose fills the field (source, repo text, the chosen quant checked), closes, focuses the opener, says quant-picked and reads no listing again`, async () => {
    const o = await withQuants(h)
    expect(listings(o.bff)).toHaveLength(1)
    const q8 = HF_FILES.find((r) => r.tag === 'Q8_0')!
    press(within(o.d).getByRole('radio', { name: /^Q8_0, / }))
    press(within(o.d).getByRole('button', { name: T.choose }))
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
    )
    expect(
      (
        within(o.root).getByRole('radio', {
          name: en('model-source-hf'),
        }) as HTMLInputElement
      ).checked,
    ).toBe(true)
    expect(repoBox(o.root).value).toBe(q8.value['hf-repo'])
    const group = [...o.root.querySelectorAll('fieldset')].find(
      (f) => flat(f.querySelector('legend')) === en('hf-quant-legend'),
    )!
    const checked = [
      ...group.querySelectorAll<HTMLInputElement>('input[type=radio]'),
    ].filter((r) => r.checked)
    expect(checked.map((r) => r.labels?.[0]?.textContent)).toEqual([
      expect.stringMatching(/^Q8_0, /),
    ])
    expect(document.activeElement).toBe(o.opener)
    expect(flat(o.root)).toContain(T.picked(q8.value['hf-repo']))
    await flush()
    expect(listings(o.bff), 'no second listing').toHaveLength(1)
  })

  test(`38 S.10: the ${h.name} Cancel and Escape leave the field unchanged and focus the opener`, async () => {
    const o = await withQuants(h)
    press(within(o.d).getByRole('radio', { name: /^Q8_0, / }))
    press(within(o.d).getByRole('button', { name: T.cancel }))
    expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
    expect(repoBox(o.root).value).toBe('')
    expect(document.activeElement).toBe(o.opener)

    press(o.opener)
    const d2 = await screen.findByRole('dialog', { name: T.title })
    fireEvent.keyDown(d2, { key: 'Escape', code: 'Escape' })
    expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
    expect(repoBox(o.root).value).toBe('')
    expect(document.activeElement).toBe(o.opener)
  })
}

test('38 S.2: an empty query shows field-error-search-empty under the query (aria-invalid), sends nothing and keeps the focus', async () => {
  const { bff, d } = await openSearch(create, RESULTS)
  press(searchBtn(d))
  await flush()
  expect(searches(bff)).toHaveLength(0)
  const q = queryBox(d)
  expect(flat(d)).toContain(T.empty)
  expect(q.getAttribute('aria-invalid')).toBe('true')
  expect(q.getAttribute('aria-describedby') ?? '').not.toBe('')
  expect(document.activeElement).toBe(q)
})

test('38 S.3: a query sends one GET /api/hf/search?q=&sort=downloads while the status reads hf-search-running; Search is aria-disabled and a second press (or Enter) sends nothing', async () => {
  const gate = deferred()
  const { bff, d } = await openSearch(create, { hfSearch: () => gate.promise })
  fireEvent.change(queryBox(d), { target: { value: 'qwen3 8b' } })
  press(searchBtn(d))
  await flush()
  expect(searches(bff)).toHaveLength(1)
  const path = searches(bff)[0]!.path
  expect(bff.calls.find((c) => c.path === path)!.method).toBe('GET')
  expect(param(path, 'q')).toBe('qwen3 8b')
  expect(param(path, 'sort')).toBe('downloads')
  expect(flat(d)).toContain(T.running('qwen3 8b'))
  expect(searchBtn(d).getAttribute('aria-disabled')).toBe('true')
  press(searchBtn(d))
  fireEvent.submit(within(d).getByRole('search'))
  await flush()
  expect(searches(bff), 'a second press sends nothing').toHaveLength(1)
  gate.resolve(reply(200, body([QWEN])))
  await flush()
  expect(searchBtn(d).getAttribute('aria-disabled')).not.toBe('true')
})

test('38 S.3: Enter in the query searches and submits neither the dialog nor the host form (no create sent)', async () => {
  const { bff, d } = await openSearch(create, RESULTS)
  fireEvent.change(queryBox(d), { target: { value: 'qwen3' } })
  fireEvent.submit(queryBox(d))
  await flush()
  expect(searches(bff)).toHaveLength(1)
  expect(bff.to('POST', '/api/profiles/model')).toHaveLength(0)
  expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
})

test('38 S.4: results are one button per repo named by its id, its facts line described by aria-describedby, the status counting them and saying hf-search-more', async () => {
  const { d } = await openSearch(create, {
    hfSearch: body([QWEN, GEMMA, LLAMA], { more: true }),
  })
  await search(d, 'qwen3')
  const names = within(d)
    .getAllByRole('button')
    .map((b) => b.textContent)
    .filter((t) => /\//.test(t ?? ''))
  expect(names).toHaveLength(3)
  const facts = (repo: string) =>
    flat(
      document.getElementById(
        repoBtn(d, repo).getAttribute('aria-describedby') ?? '',
      ),
    )
  const q = facts(QWEN.repo)
  expect(q).toContain('1.2M downloads, 644.6k likes, updated 2026-11-20')
  expect(q).toContain('dense 8.2B')
  expect(q).not.toContain('Gated')
  for (const tag of QWEN.quants.slice(0, 5)) expect(q).toContain(tag)
  expect(q).not.toContain('F16')
  expect(q).toContain('+2')
  const g = facts(GEMMA.repo)
  expect(g).toContain('900 downloads, 12 likes')
  expect(g).toContain('Gated')
  expect(g).not.toContain('updated 2')
  expect(facts(LLAMA.repo)).toContain('MoE 30.5B')
  expect(flat(d)).toContain(T.count(3))
  expect(flat(d)).toContain(T.more(3))
})

test('38 S.4: one result says hf-search-count-one and no result says hf-search-none naming the query', async () => {
  const one = await openSearch(create, { hfSearch: body([QWEN]) })
  await search(one.d, 'qwen3')
  expect(flat(one.d)).toContain(T.one)
  expect(flat(one.d)).not.toContain('Showing the first')
  cleanup()
  const none = await openSearch(create, { hfSearch: body([]) })
  await search(none.d, 'zzzz')
  expect(flat(none.d)).toContain(T.none('zzzz'))
  expect(
    within(none.d)
      .queryAllByRole('button')
      .filter((b) => /\//.test(b.textContent ?? '')),
  ).toHaveLength(0)
})

test('38 S.5: changing the sort with results shown sends one search 500 ms after the last change, and an older answer arriving later is dropped', async () => {
  const A = { ...QWEN, repo: 'a/a-GGUF' }
  const B = { ...QWEN, repo: 'b/b-GGUF' }
  const C = { ...QWEN, repo: 'c/c-GGUF' }
  const slow = deferred()
  let n = 0
  const { bff, d } = await openSearch(create, {
    hfSearch: () => {
      n += 1
      if (n === 1) return Promise.resolve(reply(200, body([A])))
      if (n === 2) return slow.promise
      return Promise.resolve(reply(200, body([C])))
    },
  })
  await search(d, 'qwen3')
  expect(searches(bff)).toHaveLength(1)
  // Plain fake timers from here on: real time must not move the clock.
  vi.useFakeTimers()
  const pick = (label: string) =>
    (
      within(sortBox(d)).getByRole('option', {
        name: label,
      }) as HTMLOptionElement
    ).value
  const tick = (ms: number) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms)
    })

  fireEvent.change(sortBox(d), { target: { value: pick('Most liked') } })
  await tick(499)
  expect(searches(bff), 'not before 500 ms').toHaveLength(1)
  await tick(1)
  expect(searches(bff)).toHaveLength(2)
  expect(param(searches(bff)[1]!.path, 'sort')).toBe('likes')

  // A second change while the first re-search is still in flight.
  fireEvent.change(sortBox(d), { target: { value: pick('Recently updated') } })
  await tick(300)
  fireEvent.change(sortBox(d), { target: { value: pick('Most liked') } })
  await tick(499)
  expect(searches(bff), 'the timer restarts at each change').toHaveLength(2)
  await tick(1)
  expect(searches(bff)).toHaveLength(3)
  expect(param(searches(bff)[2]!.path, 'sort')).toBe('likes')
  expect(param(searches(bff)[2]!.path, 'q')).toBe('qwen3')

  slow.resolve(reply(200, body([B])))
  await tick(0)
  expect(
    within(d).queryByRole('button', { name: B.repo }),
    'older dropped',
  ).toBeNull()
  expect(within(d).getByRole('button', { name: C.repo })).toBeTruthy()
})

const REFUSALS: [string, () => Response, string][] = [
  [
    'hf-search-invalid',
    () => reply(400, { key: 'hf-search-invalid', args: [] }),
    'The search must be 1 to 200 characters, with no control characters.',
  ],
  [
    'hf-rate-limited',
    () => reply(429, { key: 'hf-rate-limited', args: [] }),
    'Too many searches have reached Hugging Face from this machine. Try again in a few minutes.',
  ],
  [
    'hf-busy',
    () => reply(429, { key: 'hf-busy', args: [] }),
    en('api-hf-busy'),
  ],
  [
    'hf-unreachable',
    () => reply(504, { key: 'hf-unreachable', args: [] }),
    en('api-hf-unreachable'),
  ],
  [
    'hf-bad-answer',
    () => reply(502, { key: 'hf-bad-answer', args: [] }),
    en('api-hf-bad-answer'),
  ],
  [
    'hf-tool-missing',
    () => reply(503, { key: 'hf-tool-missing', args: [] }),
    en('api-hf-tool-missing'),
  ],
  [
    'an unknown key',
    () => reply(500, { key: 'something-new', args: [] }),
    en('request-failed'),
  ],
]

for (const [what, answer, text] of REFUSALS) {
  test(`38 S.6: ${what} shows its text in the alert, the dialog stays open and the focus is on the query`, async () => {
    const { d } = await openSearch(create, { hfSearch: answer })
    await search(d, 'qwen3')
    const alert = await within(d).findByRole('alert')
    expect(flat(alert)).toBe(text)
    expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
    expect(document.activeElement).toBe(queryBox(d))
  })
}

test('38 S.6: a network failure shows request-failed in the alert with the focus on the query', async () => {
  const { d } = await openSearch(create, {
    hfSearch: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  await search(d, 'qwen3')
  expect(flat(await within(d).findByRole('alert'))).toBe(en('request-failed'))
  expect(document.activeElement).toBe(queryBox(d))
})

test('38 S.7: a result opens step 2: the focus on the repo h3, one GET /api/hf/files?repo= while hf-quants-loading shows, then the quants as radios with the default checked', async () => {
  const gate = deferred()
  const { bff, d } = await withResults(create, { hfFiles: () => gate.promise })
  press(repoBtn(d, QWEN.repo))
  const h3 = await within(d).findByRole('heading', {
    level: 3,
    name: QWEN.repo,
  })
  expect(document.activeElement).toBe(h3)
  expect(h3.getAttribute('tabindex')).toBe('-1')
  expect(listings(bff)).toHaveLength(1)
  expect(param(listings(bff)[0]!.path, 'repo')).toBe(QWEN.repo)
  expect(flat(d)).toContain(en('hf-quants-loading', QWEN.repo))
  expect(
    within(d).getByRole('link', { name: en('hf-repo-open', QWEN.repo) }),
  ).toBeTruthy()
  expect(within(d).getByRole('button', { name: T.back })).toBeTruthy()
  gate.resolve(reply(200, hfFilesBody()))
  const radios = (await within(d).findAllByRole('radio')) as HTMLInputElement[]
  expect(radios).toHaveLength(HF_FILES.length)
  expect(
    radios.filter((r) => r.checked).map((r) => r.labels?.[0]?.textContent),
  ).toEqual([expect.stringMatching(/^Q4_K_M, .*llama\.cpp's default$/)])
  expect(
    within(d)
      .getByRole('button', { name: T.choose })
      .getAttribute('aria-disabled'),
  ).not.toBe('true')
})

test('38 S.7: with no default quant nothing is checked and Choose is aria-disabled, pressing it does nothing', async () => {
  const { d } = await withQuants(create, { hfFiles: NO_DEFAULT })
  const radios = within(d).getAllByRole('radio') as HTMLInputElement[]
  expect(radios.filter((r) => r.checked)).toHaveLength(0)
  const choose = within(d).getByRole('button', { name: T.choose })
  expect(choose.getAttribute('aria-disabled')).toBe('true')
  press(choose)
  await flush()
  expect(screen.queryByRole('dialog', { name: T.title })).not.toBeNull()
})

test("38 S.7: a refused listing shows 22P's text in the alert with 33 E3.2's two links", async () => {
  const { d } = await withResults(create, {
    hfFiles: () =>
      reply(404, { key: 'hf-repo-unavailable', args: [QWEN.repo] }),
  })
  press(repoBtn(d, QWEN.repo))
  const alert = await within(d).findByRole('alert')
  expect(flat(alert)).toBe(en('api-hf-repo-unavailable', QWEN.repo))
  expect(
    within(d).getByRole('link', { name: en('hf-repo-open', QWEN.repo) }),
  ).toBeTruthy()
  const account = within(d).getByRole('link', { name: en('hf-repo-account') })
  expect(account.getAttribute('href')).toBe('#/node')
})

test('38 S.8: an answer with spec set opens step 2 on that repo with its one listing and no result list', async () => {
  const { bff, d } = await openSearch(create, {
    hfSearch: body([], { spec: HF_REPO, query: HF_REPO }),
  })
  await search(d, `https://huggingface.co/${HF_REPO}`)
  const h3 = await within(d).findByRole('heading', { level: 3, name: HF_REPO })
  expect(document.activeElement).toBe(h3)
  expect(listings(bff)).toHaveLength(1)
  expect(param(listings(bff)[0]!.path, 'repo')).toBe(HF_REPO)
  expect(searches(bff)).toHaveLength(1)
  expect(
    within(d)
      .queryAllByRole('button')
      .filter(
        (b) =>
          /\//.test(b.textContent ?? '') &&
          b.tagName === 'BUTTON' &&
          b.getAttribute('aria-describedby'),
      ),
  ).toHaveLength(0)
  expect(within(d).queryByRole('list')).toBeNull()
  await within(d).findAllByRole('radio')
})

test("38 S.9: Back shows the results unchanged with no request and the focus on that repo's button", async () => {
  const o = await withQuants(create)
  const before = o.bff.calls.length
  press(within(o.d).getByRole('button', { name: T.back }))
  await flush()
  expect(o.bff.calls.length, 'no request').toBe(before)
  expect(within(o.d).queryByRole('heading', { level: 3 })).toBeNull()
  for (const r of [QWEN, GEMMA, LLAMA])
    expect(repoBtn(o.d, r.repo)).toBeTruthy()
  expect(queryBox(o.d).value).toBe('qwen3')
  expect(flat(o.d)).toContain(T.count(3))
  expect(document.activeElement).toBe(repoBtn(o.d, QWEN.repo))
})

test('38 S.11: reopening shows the last query, sort and results, and the listing when it was left on step 2', async () => {
  const o = await withResults(create)
  fireEvent.change(sortBox(o.d), {
    target: {
      value: (
        within(sortBox(o.d)).getByRole('option', {
          name: 'Most liked',
        }) as HTMLOptionElement
      ).value,
    },
  })
  press(within(o.d).getByRole('button', { name: T.cancel }))
  expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
  const before = o.bff.calls.length
  press(o.opener)
  const d2 = await screen.findByRole('dialog', { name: T.title })
  expect(queryBox(d2).value).toBe('qwen3')
  expect(sortBox(d2).selectedOptions[0]!.textContent).toBe('Most liked')
  expect(repoBtn(d2, QWEN.repo)).toBeTruthy()
  expect(o.bff.calls.length, 'reopening asks nothing').toBe(before)

  press(repoBtn(d2, QWEN.repo))
  await within(d2).findByRole('heading', { level: 3, name: QWEN.repo })
  await within(d2).findAllByRole('radio')
  press(within(d2).getByRole('button', { name: T.cancel }))
  press(o.opener)
  const d3 = await screen.findByRole('dialog', { name: T.title })
  const h3 = within(d3).getByRole('heading', { level: 3, name: QWEN.repo })
  expect(document.activeElement, 'focus on the step 2 heading').toBe(h3)
  expect(within(d3).getAllByRole('radio').length).toBeGreaterThan(0)
})

test('38 S.11: after a session ended on a search the reopened dialog still holds the query and the results', async () => {
  let n = 0
  const o = await openSearch(create, {
    hfSearch: () => {
      n += 1
      return n === 1
        ? reply(200, body([QWEN]))
        : reply(401, { key: 'session-required', args: [] })
    },
  })
  await search(o.d, 'qwen3')
  press(within(o.d).getByRole('button', { name: T.button }))
  await waitFor(() =>
    expect(screen.queryByRole('dialog', { name: T.title })).toBeNull(),
  )
  await within(o.root).findByText(en('session-ended-retry'))
  press(openButton(o.root))
  const d2 = await screen.findByRole('dialog', { name: T.title })
  expect(queryBox(d2).value).toBe('qwen3')
  expect(repoBtn(d2, QWEN.repo)).toBeTruthy()
})

const signInOf = (root: HTMLElement) =>
  root.querySelector<HTMLButtonElement>('button[id$="-sign-in"]')

for (const h of HOSTS) {
  test(`38 S.6b: the ${h.name} 401 puts the focus on the host's Sign in button, found by its id`, async () => {
    const { root, d } = await openSearch(h, {
      hfSearch: () => reply(401, { key: 'session-required', args: [] }),
    })
    await search(d, 'qwen3')
    await within(root).findByText(en('session-ended-retry'))
    const btn = signInOf(root)
    expect(btn, 'a button with an id ending -sign-in').not.toBeNull()
    expect(btn!.textContent?.trim()).toBe(en('session-sign-in'))
    expect(document.activeElement).toBe(document.getElementById(btn!.id))
  })
}

test('38 S.6a: a search that answers 401 after the dialog was closed leaves no trace: reopen, Cancel, the focus is on the opener', async () => {
  const gate = deferred()
  const { d, opener, root } = await openSearch(create, {
    hfSearch: () => gate.promise,
  })
  fireEvent.change(queryBox(d), { target: { value: 'qwen3' } })
  press(searchBtn(d))
  await flush()
  press(within(d).getByRole('button', { name: T.cancel }))
  expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
  gate.resolve(reply(401, { key: 'session-required', args: [] }))
  await flush()
  press(opener)
  const d2 = await screen.findByRole('dialog', { name: T.title })
  press(within(d2).getByRole('button', { name: T.cancel }))
  expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
  expect(document.activeElement).toBe(opener)
  expect(document.activeElement).not.toBe(signInOf(root))
})

test('38 S.6a: a listing that answers 401 after the dialog was closed leaves no trace: reopen, Cancel, the focus is on the opener', async () => {
  const gate = deferred()
  const { d, opener, root } = await withResults(create, {
    hfFiles: () => gate.promise,
  })
  press(repoBtn(d, QWEN.repo))
  await within(d).findByRole('heading', { level: 3, name: QWEN.repo })
  press(within(d).getByRole('button', { name: T.cancel }))
  expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
  gate.resolve(reply(401, { key: 'session-required', args: [] }))
  await flush()
  press(opener)
  const d2 = await screen.findByRole('dialog', { name: T.title })
  press(within(d2).getByRole('button', { name: T.cancel }))
  expect(screen.queryByRole('dialog', { name: T.title })).toBeNull()
  expect(document.activeElement).toBe(opener)
  expect(document.activeElement).not.toBe(signInOf(root))
})

test('38 S.4a: the kind markers are the texts of the keys hf-result-dense, hf-result-dense-params, hf-result-moe and hf-result-moe-params, and the facts line uses them (B and +N stay in code)', async () => {
  const strings = JSON.parse(
    readFileSync(join(__dirname, 'strings', 'en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(strings['hf-result-dense']).toBe('dense')
  expect(strings['hf-result-dense-params']).toBe('dense {0}')
  expect(strings['hf-result-moe']).toBe('MoE')
  expect(strings['hf-result-moe-params']).toBe('MoE {0}')
  expect(strings['hf-result-facts-undated']).toBe('{0} downloads, {1} likes')
  const plainDense = { ...QWEN, repo: 'a/dense-none', params: null }
  const plainMoe = {
    ...QWEN,
    repo: 'a/moe-none',
    params: null,
    kind: 'moe' as const,
  }
  const { d } = await openSearch(create, {
    hfSearch: body([QWEN, plainDense, plainMoe]),
  })
  await search(d, 'qwen3')
  const facts = (repo: string) =>
    flat(
      document.getElementById(
        repoBtn(d, repo).getAttribute('aria-describedby') ?? '',
      ),
    )
  expect(facts(QWEN.repo)).toContain('dense 8.2B')
  expect(facts('a/dense-none')).toMatch(/, dense, /)
  expect(facts('a/moe-none')).toMatch(/, MoE, /)
})

test('38 S.4b: counts and parameters are formatted as pai does: 999 950 is 1.0M, 600e6 is 600M, 235e9 is 235B, 30.5e9 is 30.5B', async () => {
  const a = { ...QWEN, repo: 'a/a', downloads: 999_950, params: 600e6 }
  const b = {
    ...QWEN,
    repo: 'a/b',
    downloads: 999_949,
    kind: 'moe' as const,
    params: 235e9,
  }
  const c = {
    ...QWEN,
    repo: 'a/c',
    downloads: 1000,
    kind: 'moe' as const,
    params: 30.5e9,
  }
  const { d } = await openSearch(create, { hfSearch: body([a, b, c]) })
  await search(d, 'x')
  const facts = (repo: string) =>
    flat(
      document.getElementById(
        repoBtn(d, repo).getAttribute('aria-describedby') ?? '',
      ),
    )
  expect(facts('a/a')).toContain('1.0M downloads')
  expect(facts('a/a')).toContain('dense 600M')
  expect(facts('a/b')).toContain('999.9k downloads')
  expect(facts('a/b')).toContain('MoE 235B')
  expect(facts('a/c')).toContain('1.0k downloads')
  expect(facts('a/c')).toContain('MoE 30.5B')
})

const SHARED: HfFileRow[] = [
  ...HF_FILES,
  {
    ...HF_FILES[2]!,
    file: 'gemma-3-1b-it-Q4_K_M-other.gguf',
    default: false,
    sidecars: { mmproj: null },
    value: {
      'hf-repo': `${HF_REPO}:Q4_K_M`,
      'hf-file': 'gemma-3-1b-it-Q4_K_M-other.gguf',
    },
  },
]

function dupKeyWarnings(spy: { mock: { calls: unknown[][] } }) {
  return spy.mock.calls.filter((c) => /same key/.test(c.map(String).join(' ')))
}

test('38 S.7b: two files sharing a tag render two radios in the Search dialog with no duplicate-key warning', async () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
  try {
    const { d } = await withQuants(create, { hfFiles: SHARED })
    expect(
      (within(d).getAllByRole('radio') as HTMLInputElement[]).filter((r) =>
        /^Q4_K_M, /.test(r.labels?.[0]?.textContent ?? ''),
      ),
    ).toHaveLength(2)
    expect(dupKeyWarnings(spy)).toEqual([])
  } finally {
    spy.mockRestore()
  }
})

test("38 S.7b: two files sharing a tag render two radios in the field's quant group with no duplicate-key warning", async () => {
  const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
  try {
    const o = await create.open({ hfFiles: SHARED })
    press(within(o.root).getByRole('radio', { name: en('model-source-hf') }))
    fireEvent.change(repoBox(o.root), { target: { value: HF_REPO } })
    press(within(o.root).getByRole('button', { name: en('hf-show-quants') }))
    await waitFor(() =>
      expect(
        [...o.root.querySelectorAll<HTMLInputElement>('input[type=radio]')]
          .map((r) => r.labels?.[0]?.textContent ?? '')
          .filter((t) => /^Q4_K_M, /.test(t)),
      ).toHaveLength(2),
    )
    expect(dupKeyWarnings(spy)).toEqual([])
  } finally {
    spy.mockRestore()
  }
})

test('38 S.8a: after a spec answer opened step 2, Back shows the idle line hf-search-idle, not hf-search-none', async () => {
  const { d } = await openSearch(create, {
    hfSearch: body([], { spec: HF_REPO, query: HF_REPO }),
  })
  await search(d, HF_REPO)
  await within(d).findByRole('heading', { level: 3, name: HF_REPO })
  await within(d).findAllByRole('radio')
  press(within(d).getByRole('button', { name: T.back }))
  await flush()
  expect(flat(d)).toContain("Type words of a model's name, then Search.")
  expect(flat(d)).not.toContain('No GGUF repo on Hugging Face matches')
})
