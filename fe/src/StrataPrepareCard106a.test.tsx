// Brief 106a (fe/briefs/106-strata-web-follow-ups.md) criteria 106.1 to 106.9: the
// prepare card's look and the move of a scan refusal. jsdom draws no boxes and
// applies no sheet, so the look is pinned as sheet text (as HearthTokens.test.ts
// reads it) and by the markup; the measured geometry is the UX probe
// `prepare-card-geometry` (106.9). Names: `106 106.n:`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import strings from './strings/en_US.json'
import { EN, deferred, en, reply, stubDialog } from './test/bff.ts'
import { fileSize } from './ModelSource.tsx'
import {
  LLAMA_NAME,
  READY,
  addCard,
  instanceDoc,
  build,
  modelPage,
  scanBody,
} from './test/prepare99.tsx'

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  dialogs = stubDialog()
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
})

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
type Rule = { sel: string; body: string }
const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sel: m[1]!.replace(/\s+/g, ' ').trim(),
  body: m[2]!.replace(/\s+/g, ' ').trim(),
}))
const decl = (body: string, name: string): string => {
  let v = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) v = d.slice(i + 1).trim()
  }
  return v
}
/** The rules whose selector list has a part mentioning `.strata-prepare`. */
const OWN = RULES.filter((r) => r.sel.includes('.strata-prepare'))

const card = (main: HTMLElement) =>
  main.querySelector('.strata-prepare') as HTMLElement
const SCANNED = en('prepare-scanned', 'Qwen 3 27B')

const FILES = [
  {
    role: 'model',
    name: 'qwen.gguf',
    path: '/m/qwen.gguf',
    bytes: 1000,
  },
  {
    role: 'vision',
    name: 'mmproj-with-a-long-name.gguf',
    path: '/m/mmproj.gguf',
    bytes: null,
  },
]

// ── 106.1: the surface ──────────────────────────────────────────────────

test('106 106.1: the card is the Download panel box: a --line border, the radius, one padding step, background the page, no shadow', () => {
  const box = OWN.find((r) => r.sel === '.strata-prepare')
  expect(box, 'a rule for .strata-prepare').toBeDefined()
  const b = box!.body
  expect(decl(b, 'border')).toBe('1px solid var(--line)')
  expect(decl(b, 'border-radius')).toBe('var(--radius)')
  expect(decl(b, 'padding')).toBe('var(--space-4)')
  expect(decl(b, 'background')).toBe('var(--bg)')
  expect(['', 'none']).toContain(decl(b, 'box-shadow'))
})

test('106 106.1: the card sits space-3 under the select (Add form) and space-4 under the summary (model page)', () => {
  const margins = OWN.map((r) => decl(r.body, 'margin-top'))
  expect(margins, 'one margin-top of space-3').toContain('var(--space-3)')
  expect(margins, 'one margin-top of space-4').toContain('var(--space-4)')
})

test('106 106.1: the direct children are spaced space-3 (a flex column gap or one sibling margin rule)', () => {
  const gap = OWN.some(
    (r) =>
      r.sel.split(',').some((s) => s.trim() === '.strata-prepare') &&
      decl(r.body, 'display') === 'flex' &&
      decl(r.body, 'flex-direction') === 'column' &&
      decl(r.body, 'gap') === 'var(--space-3)',
  )
  const sibling = OWN.some(
    (r) =>
      /\.strata-prepare > \* \+ \*/.test(r.sel) &&
      decl(r.body, 'margin-top') === 'var(--space-3)',
  )
  expect(gap || sibling).toBe(true)
})

// ── 106.2: no title line for a single build ─────────────────────────────

test('106 106.2: with one build no element of the card holds exactly the build title', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  await within(main).findByText(SCANNED)
  const own = [...card(main).querySelectorAll('*')].filter(
    (el) => el.textContent?.trim() === 'Qwen 3 27B',
  )
  expect(own).toHaveLength(0)
})

// ── 106.3: Found is a caption ───────────────────────────────────────────

test('106 106.3: Found is a muted caption before the list and names it through aria-labelledby', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  const caption = (await within(main).findByText(
    en('prepare-found'),
  )) as HTMLElement
  expect(caption.tagName).toBe('P')
  expect(caption.classList.contains('muted')).toBe(true)
  expect(caption.id, 'the caption has an id').not.toBe('')
  const list = caption.nextElementSibling as HTMLElement
  expect(list.tagName).toBe('UL')
  expect(list.getAttribute('aria-labelledby')).toBe(caption.id)
})

test('106 106.3: a class of the caption has a rule at --fs-xs', async () => {
  const { main } = await addCard({ strataScan: () => scanBody([build()]) })
  const caption = await within(main).findByText(en('prepare-found'))
  const classes = [...caption.classList]
  const sized = RULES.some(
    (r) =>
      decl(r.body, 'font-size') === 'var(--fs-xs)' &&
      classes.some((c) =>
        r.sel.split(',').some((s) => new RegExp(`\\.${c}$`).test(s.trim())),
      ),
  )
  expect(sized, `a rule at --fs-xs for one of: ${classes.join(' ')}`).toBe(true)
})

// ── 106.4: one name line per file ───────────────────────────────────────

test('106 106.4: each file is its name, then a muted role and size line; a null size leaves the role alone', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ files: FILES })]),
  })
  await within(main).findByText(SCANNED)
  const items = [...card(main).querySelectorAll('li')].filter((li) =>
    li.textContent?.includes('.gguf'),
  )
  expect(items).toHaveLength(2)
  const [model, vision] = items as HTMLElement[]
  expect(model!.children[0]!.textContent).toBe('qwen.gguf')
  expect(model!.children[0]!.classList.contains('mono')).toBe(true)
  expect(model!.children[1]!.textContent).toBe(
    en('prepare-file-meta', en('prepare-role-model'), fileSize(1000)),
  )
  expect(model!.children[1]!.classList.contains('muted')).toBe(true)
  expect(vision!.children[0]!.textContent).toBe('mmproj-with-a-long-name.gguf')
  expect(vision!.children[1]!.textContent).toBe(en('prepare-role-vision'))
})

test('106 106.4: the sheet drops the bullets, spaces items one step and blocks the two lines', () => {
  const list = OWN.filter((r) => /\bli\b/.test(r.sel) && !/span/.test(r.sel))
  expect(
    list.some((r) => decl(r.body, 'list-style') === 'none'),
    'list-style none',
  ).toBe(true)
  expect(
    OWN.some(
      (r) =>
        /li/.test(r.sel) &&
        /var\(--space-2\)/.test(
          decl(r.body, 'margin-top') + decl(r.body, 'gap'),
        ),
    ),
    'space-2 between items',
  ).toBe(true)
  expect(
    OWN.some((r) => /span/.test(r.sel) && decl(r.body, 'display') === 'block'),
    'spans are display: block',
  ).toBe(true)
  expect(
    OWN.some((r) => decl(r.body, 'overflow-wrap') === 'anywhere'),
    'names wrap anywhere',
  ).toBe(true)
})

// ── 106.5: what will be written is one muted sentence ──────────────────

const PREPARED = [
  { what: 'Pack', name: 'qwen-pack', bytes: 5000 },
  { what: 'Trunk view', name: 'qwen.native', bytes: 7000 },
]

test('106 106.5: the items list is gone; one muted paragraph holds the size sentence then the whats, without file names', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ prepared: PREPARED })]),
  })
  await within(main).findByText(SCANNED)
  expect(card(main).textContent).not.toContain('qwen-pack')
  expect(card(main).textContent).not.toContain('qwen.native')
  const p = [...card(main).querySelectorAll('p')].find((x) =>
    x.textContent?.includes(en('prepare-writes-what', 'Pack and Trunk view')),
  )
  expect(p, 'the paragraph with the whats').toBeDefined()
  expect(p!.textContent).toBe(
    `${en('prepare-writes', fileSize(12000))} ${en('prepare-writes-what', 'Pack and Trunk view')}`,
  )
  expect(p!.classList.contains('muted')).toBe(true)
  expect(p!.getAttribute('role')).toBeNull()
  expect(p!.getAttribute('aria-live')).toBeNull()
})

test('106 106.5: with no size known the paragraph holds the whats alone', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({
          prepared: [
            { what: 'Pack', name: 'a', bytes: null },
            { what: 'Trunk view', name: 'b', bytes: null },
          ],
        }),
      ]),
  })
  await within(main).findByText(SCANNED)
  const p = [...card(main).querySelectorAll('p')].find((x) =>
    x.textContent?.includes(en('prepare-writes-what', 'Pack and Trunk view')),
  )
  expect(p, 'the paragraph with the whats').toBeDefined()
  expect(p!.textContent).toBe(en('prepare-writes-what', 'Pack and Trunk view'))
})

test('106 106.5: nothing prepared and no size draws no writes paragraph', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ prepared: [] })]),
  })
  await within(main).findByText(SCANNED)
  // Control: the card is fully drawn (the draft switch is there).
  expect(
    within(main).getByRole('switch', { name: en('prepare-mtp') }),
  ).toBeDefined()
  expect(card(main).textContent).not.toContain('Strata makes')
  expect(card(main).textContent).not.toContain(
    en('prepare-writes', 'X').split('X')[0]!,
  )
})

// ── 106.6: the missing Notice's spacing ─────────────────────────────────

test('106 106.6: the Notice is a direct child of the card and its button sits space-2 under the line above', async () => {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({
          canStart: false,
          missing: [{ name: 'shard2.gguf', role: 'shard2', bytes: null }],
        }),
      ]),
  })
  await within(main).findByText(en('prepare-missing', '1'))
  const notice = card(main).querySelector('.notice') as HTMLElement
  expect(notice.parentElement).toBe(card(main))
  const margin = OWN.some(
    (r) =>
      /\.notice/.test(r.sel) &&
      /button/.test(r.sel) &&
      decl(r.body, 'margin-top') === 'var(--space-2)',
  )
  expect(margin, 'a .strata-prepare .notice button margin-top rule').toBe(true)
})

// ── 106.7: a scan refusal is drawn where the builds would be ───────────

const BEFORE = Node.DOCUMENT_POSITION_FOLLOWING
const SCAN_ORDER: Array<[string, number, string, unknown[], boolean]> = [
  [
    '422 scan failed',
    422,
    'strata-scan-failed',
    ['strata-scan-why-exit', '3'],
    true,
  ],
  [
    '422 scan found nothing',
    422,
    'strata-scan-nothing',
    ['strata-scan-why-answer'],
    true,
  ],
  ['503 manager unavailable', 503, 'client-unavailable', [], true],
  [
    '422 profile names no model',
    422,
    'strata-profile-no-model',
    [LLAMA_NAME],
    false,
  ],
]

test.each(SCAN_ORDER)(
  '106 106.7: a scan refusal (%s) comes after the status line, then its button, before the Cancel row',
  async (_label, status, key, args, retry) => {
    const { main } = await addCard({
      strataScan: () => reply(status, { key, args }),
    })
    const alert = await within(main).findByRole('alert')
    const c = card(main)
    const statusLine = c.querySelector('[role="status"]') as HTMLElement
    const actions = c.querySelector('.save-actions') as HTMLElement
    expect(statusLine.compareDocumentPosition(alert) & BEFORE).toBeTruthy()
    expect(alert.compareDocumentPosition(actions) & BEFORE).toBeTruthy()
    const again = within(c).queryByRole('button', {
      name: en('prepare-scan-again'),
    })
    expect(!!again).toBe(retry)
    if (again) {
      expect(alert.compareDocumentPosition(again) & BEFORE).toBeTruthy()
      expect(again.compareDocumentPosition(actions) & BEFORE).toBeTruthy()
    }
  },
)

test('106 106.7: the sign-in button of a 401 comes before the Cancel row too', async () => {
  const { main } = await addCard({
    strataScan: () => reply(401, { key: 'session-required', args: [] }),
  })
  const alert = await within(main).findByRole('alert')
  const signIn = within(card(main)).getByRole('button', {
    name: en('session-sign-in'),
  })
  const actions = card(main).querySelector('.save-actions') as HTMLElement
  expect(alert.compareDocumentPosition(signIn) & BEFORE).toBeTruthy()
  expect(signIn.compareDocumentPosition(actions) & BEFORE).toBeTruthy()
})

test('106 106.7: a start refusal keeps its place after the buttons', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
    strataPrepare: () => reply(409, { key: 'download-busy', args: [] }),
  })
  await within(main).findByText(SCANNED)
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-start') }),
  )
  const alert = await within(main).findByText(en('api-download-busy'))
  const actions = card(main).querySelector('.save-actions') as HTMLElement
  await waitFor(() =>
    expect(actions.compareDocumentPosition(alert) & BEFORE).toBeTruthy(),
  )
})

test('106 106.7: the same order on the model page', async () => {
  const { main } = await modelPage({
    strataScan: () =>
      reply(422, {
        key: 'strata-scan-failed',
        args: ['strata-scan-why-exit', '3'],
      }),
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('prepare-open-add') }),
  )
  const alert = await within(main).findByRole('alert')
  const actions = card(main).querySelector('.save-actions') as HTMLElement
  expect(alert.compareDocumentPosition(actions) & BEFORE).toBeTruthy()
})

// ── 106.8: strings ──────────────────────────────────────────────────────

test('106 106.8: the two new keys are in the strings file with the brief words', () => {
  const file = strings as Record<string, string>
  expect(file['prepare-file-meta']).toBe('{0} \u00b7 {1}')
  expect(file['prepare-writes-what']).toBe(
    'Strata makes these files from it: {0}.',
  )
  expect(EN['prepare-file-meta']).toBe('{0} \u00b7 {1}')
})

// ── the stale 202 of a prepare (reviewer, coordinator 2026-12-17) ───────

test.each([
  ['the row minus', 'button[id$="-minus"]'],
  ['the row copy', 'button.ot-another'],
])(
  '106 106.7 (chosenNow guard): a 202 landing after %s closed the card and the user opened a fresh Add form leaves that form open with what was typed',
  async (_label, control) => {
    const held = deferred()
    const { bff, main } = await addCard({
      instanceProfile: () => reply(200, instanceDoc([{ id: READY, keys: 0 }])),
      strataScan: () => scanBody([build()]),
      strataPrepare: () => held.promise,
    })
    await within(main).findByText(SCANNED)
    fireEvent.click(
      within(main).getByRole('button', { name: en('prepare-start') }),
    )
    await within(main).findByText(en('prepare-starting'))
    // The row's controls stay enabled while the prepare starts: either one closes the card.
    fireEvent.click(main.querySelector(control) as HTMLElement)
    await waitFor(() => expect(card(main)).toBeNull())
    fireEvent.click(
      within(main).getByRole('button', {
        name: en('instance-profile-models-add'),
      }),
    )
    const form = await within(main).findByRole('form', {
      name: en('instance-profile-models-add-title'),
    })
    // The select is locked while the first start is open, so the user's input in the
    // fresh form is the Start from choice.
    const copy = await within(form).findByRole('radio', {
      name: en('instance-profile-models-source-copy'),
    })
    fireEvent.click(copy)
    expect((copy as HTMLInputElement).checked).toBe(true)
    const reads = bff.to('GET', '/api/downloads').length
    held.resolve(reply(202, { job: 'job-1' }))
    await waitFor(() =>
      expect(bff.to('GET', '/api/downloads').length).toBeGreaterThan(reads),
    )
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0))
    })
    expect(
      within(main).queryByRole('form', {
        name: en('instance-profile-models-add-title'),
      }),
      'the fresh Add form is still open',
    ).not.toBeNull()
    expect(
      (
        within(main).getByRole('radio', {
          name: en('instance-profile-models-source-copy'),
        }) as HTMLInputElement
      ).checked,
      'with what the user chose',
    ).toBe(true)
  },
)
