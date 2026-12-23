// Brief 31, slice A (fe/briefs/31-model-tags.md, section 3): the tags of a model
// profile on its page, the Tags card, and the instance page's 504 (31 A.8). The
// whole app renders at #/profiles/model/Qwen3-27B against a fake bff; "31 A.n"
// is the brief's criterion n. The field is driven through the page, since
// TagsField.tsx does not exist until the coder moves it. The words are pinned
// in test/bff.ts's EN table, which App.test.tsx "1a strings" checks against
// strings/en_US.json.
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
import { cardHeadingId } from './ModelProfileCards.tsx'
import {
  INSTANCES,
  MODEL_PROFILE_ID,
  accName,
  before,
  en,
  fakeBff,
  held,
  instanceName,
  isHidden,
  modelProfileDoc,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const MODEL = MODEL_PROFILE_ID
/** The model profile's own write route (31 MT2). */
const TAGS = `/api/profiles/model/${MODEL}/tags`
/** The form's save route: a tags write never sends it (31 A.5). */
const SAVE = `/api/profiles/model/${MODEL}`
/** The pre-write list of most tests. */
const BOTH = ['coding', 'fast']
/** The stored card state of the model profile page (23 K.5). */
const CARDS = 'pai-cards:model-profile'

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  startAt(`#/profiles/model/${MODEL}`)
  dialogs = stubDialog()
  // jsdom has no layout: a jump scrolls its h3 into view (31 A.3).
  HTMLElement.prototype.scrollIntoView = vi.fn()
})

afterEach(async () => {
  // A hash set lands as a hashchange in a task of its own: let it finish on
  // this test's page, not on the next test's.
  await flushTasks()
  cleanup()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Page = {
  bff: ReturnType<typeof fakeBff>
  main: HTMLElement
}

/** The tags field: the group named "Model profile tags", looked up when read. */
function fieldOf(p: Page): HTMLElement {
  return within(p.main).getByRole('group', {
    name: en('model-profile-tags-own'),
  })
}

async function flushTasks(n = 2) {
  await new Promise((r) => setTimeout(r, 0))
  for (let i = 1; i < n; i++) await new Promise((r) => setTimeout(r, 0))
}

/** One model profile document: `extra` adds or drops top-level members. */
function doc(extra: Record<string, unknown> = {}) {
  return modelProfileDoc(
    {},
    // `enabled` is the pre-IP5 field; the page of IP5 does not read it.
    { revision: 'r1', enabled: undefined, ...extra },
  )
}

/** The model page, read through the fake. `extra` is the document's own
 *  members (the tags, by default `coding` and `fast`). */
async function openPage(
  extra: Record<string, unknown> = { tags: BOTH },
  options: BffOptions = {},
): Promise<Page> {
  const bff = fakeBff({
    instances: INSTANCES,
    modelProfile: () => reply(200, doc(extra)),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  return { bff, main }
}

/** The chip texts of the field, in order, without their Remove buttons' words. */
function chips(p: Page): string[] {
  return within(cardOf(fieldOf(p)))
    .queryAllByRole('listitem')
    .map((li) => {
      const b = within(li).queryByRole('button')
      const all = li.textContent ?? ''
      return (b === null ? all : all.replace(b.textContent ?? '', '')).trim()
    })
}

/** The Top-k input of the page's sampling card: a field that stays on the page
 *  (ctx-size is a placement key, so the page does not draw it). */
function topKBox(main: HTMLElement): HTMLInputElement {
  // 108e.4b: a ticked Top-k draws its default words, no input: untick first.
  const tick = document.getElementById(
    'model-profile-top-k-box',
  ) as HTMLInputElement | null
  if (tick?.checked) fireEvent.click(tick!)
  return within(main).getByRole('textbox', {
    name: 'Top-k',
  }) as HTMLInputElement
}

/** The field's `+`. */
function addButton(p: Page): HTMLElement {
  return within(cardOf(fieldOf(p))).getByRole('button', {
    name: en('instance-tag-add'),
  })
}

/** The field's `Remove tag <tag>`. */
function removeButton(p: Page, tag: string): HTMLElement {
  return within(cardOf(fieldOf(p))).getByRole('button', {
    name: en('instance-tag-remove', tag),
  })
}

/** Clicks `+` and hands back the box of the pill that opened. */
async function openPill(p: Page): Promise<HTMLInputElement> {
  fireEvent.click(addButton(p))
  return (await within(cardOf(fieldOf(p))).findByRole('combobox', {
    name: en('instance-tag-new'),
  })) as HTMLInputElement
}

function typeIn(box: HTMLInputElement, value: string) {
  fireEvent.change(box, { target: { value } })
}

function pressEnter(box: HTMLInputElement) {
  fireEvent.keyDown(box, { key: 'Enter', code: 'Enter' })
  fireEvent.keyUp(box, { key: 'Enter', code: 'Enter' })
}

/** The PUTs the page sent to the tags route, with their bodies. */
function tagWrites(p: Page) {
  return p.bff.calls.filter((c) => c.method === 'PUT' && c.path === TAGS)
}

/** The form's save PUTs. */
function saves(p: Page) {
  return p.bff.calls.filter((c) => c.method === 'PUT' && c.path === SAVE)
}

/** True when the button cannot be used: disabled, or aria-disabled. */
function inactive(el: HTMLElement): boolean {
  return (
    (el as HTMLButtonElement).disabled ||
    el.getAttribute('aria-disabled') === 'true'
  )
}

/** Asks the browser whether leaving the page would be held. */
function asksBrowser(): boolean {
  const e = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(e)
  return e.defaultPrevented
}

/** The tags card's toggle, in its h3. */
function cardToggle(main: HTMLElement): HTMLElement {
  const h3 = main.querySelector<HTMLElement>(`#${cardHeadingId('tags')}`)
  expect(h3, 'the Tags card heading').not.toBeNull()
  const b = h3!.querySelector<HTMLElement>('button[aria-expanded]')
  expect(b, 'the Tags card toggle').not.toBeNull()
  return b!
}

/** A refusal answer of the tags route: the bff's `{key, args, field?}`. */
function refused(
  status: number,
  key: string,
  args: string[] = [],
  field?: string,
) {
  return () =>
    reply(status, field === undefined ? { key, args } : { key, args, field })
}

/** The 422 the rule answers, as the bff spells it (criterion A.7). */
const BAD_ARGS = ['bad characters', 'coding,Fast', '8', '1', '32']
const BAD_TEXT = en('api-server-bad-tags', ...BAD_ARGS)

// ── 31 A.4: the card's field, first ───────────────────────────────────────

test('31 A.4: the Tags card holds a group named Model profile tags: one removable chip per tag in order, then the + button, the About text, and no From the server profile row', async () => {
  const p = await openPage()
  expect(chips(p), 'the chips, in the order of the document').toEqual(BOTH)
  expect(removeButton(p, 'coding')).toBeTruthy()
  expect(removeButton(p, 'fast')).toBeTruthy()
  expect(addButton(p)).toBeTruthy()
  expect(
    within(cardOf(fieldOf(p))).getByText(en('model-profile-tags-hint')),
    'the About text is in the group',
  ).toBeTruthy()
})

// Day-one guard: the page has no server profile to bring tags, so no row of
// them is drawn. Green now, and it stays green once the card exists.
test('31 A.4: the model profile page has no From the server profile row', async () => {
  const p = await openPage()
  expect(
    within(p.main).queryByText(en('instance-tags-from-profile')),
    'no From the server profile row',
  ).toBeNull()
})

test('31 A.4: a tags member that is missing, not a list, or a list of non-strings reads as none: the + alone', async () => {
  for (const extra of [{}, { tags: 'coding' }, { tags: [7] }]) {
    const p = await openPage(extra)
    expect(chips(p), `tags of ${JSON.stringify(extra)}`).toEqual([])
    expect(addButton(p)).toBeTruthy()
    cleanup()
    await flushTasks()
    vi.unstubAllGlobals()
    startAt(`#/profiles/model/${MODEL}`)
  }
})

// ── 31 A.2: the card, open by default, and both buttons ───────────────────

test('31 A.2: the Tags card sits after Expand all and Collapse all and before Assets, open with nothing stored', async () => {
  const p = await openPage()
  const collapse = within(p.main).getByRole('button', {
    name: en('cards-collapse-all'),
  })
  const tags = document.getElementById(cardHeadingId('tags'))
  const assets = document.getElementById(cardHeadingId('assets'))
  expect(tags?.tagName, 'the Tags card heading is an h3').toBe('H3')
  expect(before(collapse, tags!), 'after Collapse all').toBe(true)
  expect(before(tags!, assets!), 'before Assets').toBe(true)
  expect(cardToggle(p.main).getAttribute('aria-expanded')).toBe('true')
})

test('31 A.2: a stored list without the tags card leaves it open, and a list naming it closes it', async () => {
  localStorage.setItem(CARDS, JSON.stringify(['assets']))
  const open = await openPage()
  expect(cardToggle(open.main).getAttribute('aria-expanded')).toBe('true')
  cleanup()
  await flushTasks()
  vi.unstubAllGlobals()
  startAt(`#/profiles/model/${MODEL}`)
  localStorage.setItem(CARDS, JSON.stringify(['tags']))
  const shut = await openPage()
  expect(cardToggle(shut.main).getAttribute('aria-expanded')).toBe('false')
})

test('31 A.2: Collapse all closes the Tags card and Expand all opens it again', async () => {
  const p = await openPage()
  fireEvent.click(
    within(p.main).getByRole('button', { name: en('cards-collapse-all') }),
  )
  expect(cardToggle(p.main).getAttribute('aria-expanded')).toBe('false')
  fireEvent.click(
    within(p.main).getByRole('button', { name: en('cards-expand-all') }),
  )
  expect(cardToggle(p.main).getAttribute('aria-expanded')).toBe('true')
})

// ── 31 A.3: the jump list ─────────────────────────────────────────────────

test('31 A.3: the jump list starts with Tags, which opens the closed card and focuses its h3', async () => {
  localStorage.setItem(CARDS, JSON.stringify(['tags']))
  const p = await openPage()
  const list = p.main.querySelector<HTMLElement>('#model-profile-jump-list')
  expect(list, 'the jump list').not.toBeNull()
  const entries = within(list!).getAllByRole('button')
  expect(entries[0]!.textContent?.trim(), 'the first jump').toBe(
    en('model-profile-tags'),
  )
  fireEvent.click(entries[0]!)
  expect(cardToggle(p.main).getAttribute('aria-expanded'), 'opened').toBe(
    'true',
  )
  expect(document.activeElement, 'the focus on its h3').toBe(
    document.getElementById(cardHeadingId('tags')),
  )
})

// ── 31 A.5: adding and removing ───────────────────────────────────────────

test('31 A.5: Enter in a new box sends the whole list to the tags route once, the chip joins, the status says it is added, and focus returns to +', async () => {
  const p = await openPage({ tags: ['coding'] })
  const box = await openPill(p)
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() =>
    expect(chips(p), 'the chip after the 204').toEqual(['coding', 'fast']),
  )
  const writes = tagWrites(p)
  expect(writes.length, 'one PUT').toBe(1)
  expect(writes[0]!.body).toEqual({ tags: ['coding', 'fast'] })
  expect(within(cardOf(fieldOf(p))).getByRole('status').textContent).toBe(
    en('instance-tag-added', 'fast'),
  )
  await waitFor(() => expect(document.activeElement).toBe(addButton(p)))
})

test('31 A.5 (as 15 C1.5 amends it): while the write is pending the chip is listed, the status reads Saving tags, the box stays open readonly with its text and keeps focus, Add and each Remove read aria-disabled, and a second Enter, Add or Remove sends nothing', async () => {
  const h = held()
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfileTags: () => h.answer(),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() =>
    expect(within(cardOf(fieldOf(p))).getByRole('status').textContent).toBe(
      en('instance-tags-saving'),
    ),
  )
  expect(chips(p), 'the add is listed while the write is on its way').toEqual([
    'coding',
    'fast',
  ])
  const live = within(cardOf(fieldOf(p))).queryByRole('combobox', {
    name: en('instance-tag-new'),
  }) as HTMLInputElement | null
  expect(live, 'the box stays open').not.toBeNull()
  expect(live!.readOnly, 'the box is readonly').toBe(true)
  expect(live!.value, 'the pill keeps its text until the answer').toBe('fast')
  expect(document.activeElement, 'the box keeps focus').toBe(live)
  const confirm = within(cardOf(fieldOf(p))).getByRole('button', {
    name: en('instance-tag-confirm'),
  })
  expect(confirm.getAttribute('aria-disabled'), 'Add reads disabled').toBe(
    'true',
  )
  for (const tag of ['coding', 'fast']) {
    expect(
      removeButton(p, tag).getAttribute('aria-disabled'),
      `Remove tag ${tag} reads disabled`,
    ).toBe('true')
  }
  pressEnter(box)
  fireEvent.click(confirm)
  fireEvent.click(removeButton(p, 'coding'))
  expect(
    tagWrites(p).length,
    'a second Enter, Add or Remove sends nothing',
  ).toBe(1)
  h.resolve(reply(204))
  await waitFor(() =>
    expect(within(cardOf(fieldOf(p))).getByRole('status').textContent).toBe(
      en('instance-tag-added', 'fast'),
    ),
  )
  expect(tagWrites(p).length, 'one PUT in all').toBe(1)
  expect(chips(p)).toEqual(['coding', 'fast'])
})

test('31 A.5: removing a chip sends the rest at once, and the status says it is removed', async () => {
  const p = await openPage()
  fireEvent.click(removeButton(p, 'coding'))
  await waitFor(() =>
    expect(within(cardOf(fieldOf(p))).getByRole('status').textContent).toBe(
      en('instance-tag-removed', 'coding'),
    ),
  )
  expect(tagWrites(p).map((c) => c.body)).toEqual([{ tags: ['fast'] }])
  expect(chips(p)).toEqual(['fast'])
})

test('31 A.5: a 204 leaves the form alone: its edits and revision stay, and the Save changes it sends still carries r1 without tags', async () => {
  const p = await openPage()
  const topK = topKBox(p.main)
  fireEvent.change(topK, { target: { value: '40' } })
  fireEvent.click(removeButton(p, 'coding'))
  await waitFor(() => expect(tagWrites(p).length).toBe(1))
  expect(topK.value, 'the form edit is kept').toBe('40')
  fireEvent.click(
    within(p.main).getByRole('button', { name: en('save-button') }),
  )
  await waitFor(() => expect(saves(p).length).toBe(1))
  const body = saves(p)[0]!.body as Record<string, unknown>
  expect(body.revision, 'the revision is the one read').toBe('r1')
  expect(body, 'the save sends no tags').not.toHaveProperty('tags')
})

test('31 A.5 (as 15 C1.8 and C1.12 imply): with text typed in the box, removing a chip keeps the box open with its text, and the page stays dirty', async () => {
  const p = await openPage()
  const box = await openPill(p)
  typeIn(box, 'edge')
  fireEvent.click(removeButton(p, 'coding'))
  await waitFor(() =>
    expect(within(cardOf(fieldOf(p))).getByRole('status').textContent).toBe(
      en('instance-tag-removed', 'coding'),
    ),
  )
  expect(chips(p)).toEqual(['fast'])
  const still = within(cardOf(fieldOf(p))).queryByRole('combobox', {
    name: en('instance-tag-new'),
  }) as HTMLInputElement | null
  expect(still, 'the box stays open').not.toBeNull()
  expect(isHidden(still!), 'the box is shown').toBe(false)
  expect(still!.value, 'its text is kept').toBe('edge')
  expect(asksBrowser(), 'the page stays dirty').toBe(true)
})

// ── 31 A.6: a tag already there ───────────────────────────────────────────

test('31 A.6: a tag the profile already has, in any case, is the box error with no request', async () => {
  const p = await openPage()
  const box = await openPill(p)
  typeIn(box, 'CODING')
  pressEnter(box)
  await waitFor(() =>
    expect(box.getAttribute('aria-invalid'), 'the box is invalid').toBe('true'),
  )
  expect(
    within(cardOf(fieldOf(p))).getByText(
      en('model-profile-tag-shown', 'coding'),
    ),
    'the error text',
  ).toBeTruthy()
  expect(tagWrites(p), 'no request').toEqual([])
})

test('31 A.6: a tag added since the read is also refused, and one removed since the read can be added again', async () => {
  const p = await openPage({ tags: ['coding'] })
  const box = await openPill(p)
  typeIn(box, 'edge')
  pressEnter(box)
  await waitFor(() => expect(chips(p)).toEqual(['coding', 'edge']))
  const again = await openPill(p)
  typeIn(again, 'edge')
  pressEnter(again)
  await waitFor(() => expect(again.getAttribute('aria-invalid')).toBe('true'))
  expect(tagWrites(p).length, 'no second request for edge').toBe(1)
  // A tag taken off the chips, then typed into the box that stays open, is
  // no longer shown: it is added.
  fireEvent.click(removeButton(p, 'edge'))
  await waitFor(() => expect(chips(p)).toEqual(['coding']))
  const third = within(cardOf(fieldOf(p))).getByRole('combobox', {
    name: en('instance-tag-new'),
  }) as HTMLInputElement
  typeIn(third, 'edge')
  pressEnter(third)
  await waitFor(() => expect(tagWrites(p).length).toBe(3))
  expect(tagWrites(p)[2]!.body).toEqual({ tags: ['coding', 'edge'] })
})

// ── 31 A.7: the refusals ──────────────────────────────────────────────────

test('31 A.7: 422 server-bad-tags is the box error, focus in the box, the text kept, and the chips back as they were', async () => {
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfileTags: refused(422, 'server-bad-tags', BAD_ARGS, 'tags'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'Fast')
  pressEnter(box)
  await waitFor(() =>
    expect(
      within(cardOf(fieldOf(p))).getByText(BAD_TEXT),
      'the box error',
    ).toBeTruthy(),
  )
  expect(box.getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement, 'focus in the box').toBe(box)
  expect(box.value, 'the text kept').toBe('Fast')
  expect(chips(p), 'the chips as they were').toEqual(['coding'])
})

test('31 A.7: 404 no-model-profile-named is the alert model-profile-gone, and the chip that was added goes back', async () => {
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfileTags: refused(404, 'no-model-profile-named'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() =>
    expect(within(p.main).getByRole('alert').textContent).toBe(
      en('model-profile-gone'),
    ),
  )
  expect(chips(p)).toEqual(['coding'])
})

test('31 A.7: 503 client-unavailable, 502, 400 and a failed request each say their text in the field alert and put the chips back', async () => {
  const cases: [string, () => Response | Promise<Response>, string][] = [
    ['503', refused(503, 'client-unavailable'), en('api-client-unavailable')],
    ['502', refused(502, 'bad-gateway'), en('request-failed')],
    ['400', refused(400, 'bad-request'), en('request-failed')],
    [
      'network',
      () => Promise.reject(new TypeError('network')),
      en('request-failed'),
    ],
  ]
  for (const [label, answer, text] of cases) {
    const p = await openPage({ tags: ['coding'] }, { modelProfileTags: answer })
    const box = await openPill(p)
    typeIn(box, 'fast')
    pressEnter(box)
    await waitFor(() =>
      expect(within(p.main).getByRole('alert').textContent, label).toBe(text),
    )
    expect(chips(p), label).toEqual(['coding'])
    cleanup()
    await flushTasks()
    vi.unstubAllGlobals()
    startAt(`#/profiles/model/${MODEL}`)
  }
})

test('31 A.7: 422 with a key the page does not know is api-other with that key', async () => {
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfileTags: refused(422, 'frobnicated'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() =>
    expect(within(p.main).getByRole('alert').textContent).toBe(
      en('api-other', 'frobnicated'),
    ),
  )
  expect(chips(p)).toEqual(['coding'])
})

// ── 31 A.8: the 504 reads the document again ──────────────────────────────

test('31 A.8: after a 504 the document is read again and the chips show the tags it answers, which the write may have set', async () => {
  let reads = 0
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfile: () => {
        reads++
        return reply(
          200,
          doc({ tags: reads === 1 ? ['coding'] : ['coding', 'edge'] }),
        )
      },
      modelProfileTags: refused(504, 'client-timeout'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'edge')
  pressEnter(box)
  await waitFor(() =>
    expect(within(p.main).getByRole('alert').textContent).toBe(
      en('write-timeout'),
    ),
  )
  await waitFor(() => expect(chips(p)).toEqual(['coding', 'edge']))
  expect(reads, 'the document read again').toBeGreaterThanOrEqual(2)
})

test('31 A.8: when the read after a 504 fails, the chips stay as they were before the write', async () => {
  let reads = 0
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfile: () => {
        reads++
        return reads === 1
          ? reply(200, doc({ tags: ['coding'] }))
          : reply(500, { key: 'request-failed', args: [] })
      },
      modelProfileTags: refused(504, 'client-timeout'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'edge')
  pressEnter(box)
  await waitFor(() =>
    expect(within(p.main).getByRole('alert').textContent).toBe(
      en('write-timeout'),
    ),
  )
  await waitFor(() => expect(reads).toBeGreaterThanOrEqual(2))
  expect(chips(p)).toEqual(['coding'])
})

test('31 A.8: a removal that the read still shows gets the focus on its own x; one the read drops gets it on +', async () => {
  // Still there: the focus goes to Remove tag fast.
  let reads = 0
  const kept = await openPage(
    {},
    {
      modelProfile: () => {
        reads++
        return reply(200, doc({ tags: BOTH }))
      },
      modelProfileTags: refused(504, 'client-timeout'),
    },
  )
  fireEvent.click(removeButton(kept, 'fast'))
  await waitFor(() => expect(reads).toBeGreaterThanOrEqual(2))
  await waitFor(() =>
    expect(document.activeElement).toBe(removeButton(kept, 'fast')),
  )
  cleanup()
  await flushTasks()
  vi.unstubAllGlobals()
  startAt(`#/profiles/model/${MODEL}`)
  // Dropped by the read: the focus goes to +.
  let later = 0
  const dropped = await openPage(
    {},
    {
      modelProfile: () => {
        later++
        return reply(200, doc({ tags: later === 1 ? BOTH : ['coding'] }))
      },
      modelProfileTags: refused(504, 'client-timeout'),
    },
  )
  fireEvent.click(removeButton(dropped, 'fast'))
  await waitFor(() => expect(later).toBeGreaterThanOrEqual(2))
  await waitFor(() => expect(document.activeElement).toBe(addButton(dropped)))
})

test('31 A.8: a write started while the read after a 504 is in flight keeps its own chips when that older read lands', async () => {
  const h = held()
  let reads = 0
  let writes = 0
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfile: () => {
        reads++
        return reads === 2 ? h.answer() : reply(200, doc({ tags: ['coding'] }))
      },
      modelProfileTags: () => {
        writes++
        return writes === 1
          ? reply(504, { key: 'client-timeout', args: [] })
          : reply(204)
      },
    },
  )
  const box = await openPill(p)
  typeIn(box, 'edge')
  pressEnter(box)
  await waitFor(() => expect(reads, 'the read after the 504 is out').toBe(2))
  await waitFor(() =>
    expect(within(p.main).getByRole('alert').textContent).toBe(
      en('write-timeout'),
    ),
  )
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() =>
    expect(chips(p), 'the second write is listed').toEqual(['coding', 'fast']),
  )
  h.resolve(reply(200, doc({ tags: ['coding'] })))
  await flushTasks(4)
  expect(chips(p), 'the older read does not take the chips back').toEqual([
    'coding',
    'fast',
  ])
  expect(writes, 'two writes in all').toBe(2)
})

// ── 31 A.9: the session ───────────────────────────────────────────────────

test('31 A.9: 401 and 403 session-not-administrator give the field its alert and one Sign in after it; Cancel puts the focus back on Sign in', async () => {
  const cases: [number, string][] = [
    [401, 'session-required'],
    [403, 'session-not-administrator'],
  ]
  for (const [status, key] of cases) {
    const p = await openPage(undefined, {
      modelProfileTags: refused(status, key),
    })
    fireEvent.click(removeButton(p, 'fast'))
    const signIn = await within(cardOf(fieldOf(p))).findByRole('button', {
      name: en('session-sign-in'),
    })
    fireEvent.click(signIn)
    const d = await screen.findByRole('dialog', { name: en('signin-title') })
    expect(dialogs.opened, 'opened with showModal()').toContain(d)
    fireEvent.click(
      within(d).getByRole('button', { name: en('signin-cancel') }),
    )
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    await waitFor(() =>
      expect(document.activeElement, status + '').toBe(
        within(cardOf(fieldOf(p))).getByRole('button', {
          name: en('session-sign-in'),
        }),
      ),
    )
    cleanup()
    await flushTasks()
    vi.unstubAllGlobals()
    startAt(`#/profiles/model/${MODEL}`)
  }
})

// ── 31 A.10: dirty and leaving ────────────────────────────────────────────

test('31 A.10: a typed tag not added makes the page dirty (leaving asks), while the Save bar stays inactive', async () => {
  const p = await openPage()
  const box = await openPill(p)
  expect(asksBrowser(), 'an empty box does not ask').toBe(false)
  typeIn(box, 'new-tag')
  expect(asksBrowser(), 'typed text asks').toBe(true)
  const save = within(p.main).getByRole('button', { name: en('save-button') })
  const discard = within(p.main).getByRole('button', {
    name: en('save-discard'),
  })
  expect(inactive(save), 'Save changes inactive').toBe(true)
  expect(inactive(discard), 'Discard inactive').toBe(true)
  expect(box.value, 'the box is not touched').toBe('new-tag')
})

test('31 A.10: the tag box and the form are both counted: clearing one keeps the page dirty for the other, in either order', async () => {
  const p = await openPage()
  const topK = topKBox(p.main)
  const box = await openPill(p)
  typeIn(box, 'new-tag')
  fireEvent.change(topK, { target: { value: '40' } })
  typeIn(box, '')
  expect(asksBrowser(), 'the form still asks').toBe(true)
  typeIn(box, 'new-tag')
  fireEvent.change(topK, { target: { value: '' } })
  expect(asksBrowser(), 'the box still asks').toBe(true)
})

// ── 31 A.11: keyboard ─────────────────────────────────────────────────────

test('31 A.11: Enter in the box adds the tag and never saves the form', async () => {
  const p = await openPage({ tags: ['coding'] })
  const topK = topKBox(p.main)
  fireEvent.change(topK, { target: { value: '40' } })
  const box = await openPill(p)
  typeIn(box, 'fast')
  pressEnter(box)
  await waitFor(() => expect(tagWrites(p).length).toBe(1))
  expect(saves(p), 'no form save').toEqual([])
})

test('31 A.11: the tab order is the card toggle, each chip’s x, the +, then Assets', async () => {
  const p = await openPage()
  const stops = [
    ...p.main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
  const at = [
    cardToggle(p.main),
    removeButton(p, 'coding'),
    removeButton(p, 'fast'),
    addButton(p),
    p.main.querySelector<HTMLElement>('#model-profile-assets-toggle')!,
  ].map((el) => stops.indexOf(el))
  expect(
    at.every((i) => i >= 0),
    'each stop is tabbable',
  ).toBe(true)
  expect(at, 'in that order').toEqual([...at].sort((a, b) => a - b))
})

// ── 31 A.8 on the instance page: the same 504 ─────────────────────────────

test('31 A.8 (instance page): after a 504 the chips show the tags the page reads again, not the ones from before the write', async () => {
  const item = (tags: string[]) => ({
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    port: 8080,
    tags: ['edge', ...tags],
    instanceTags: tags,
  })
  let reads = 0
  const bff = fakeBff({
    instances: () => {
      reads++
      return reply(
        200,
        JSON.stringify([item(reads === 1 ? ['v2'] : ['v2', 'gpu'])]),
      )
    },
    boot: { read: () => reply(200, { enabled: true }) },
    instanceTags: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  startAt('#/instances/default')
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', {
    level: 1,
    name: instanceName(item(['v2'])),
  })
  const group = await within(main).findByRole('group', {
    name: en('instance-tags-own'),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('instance-tag-add') }),
  )
  const box = (await within(group).findByRole('combobox', {
    name: en('instance-tag-new'),
  })) as HTMLInputElement
  typeIn(box, 'gpu')
  pressEnter(box)
  await waitFor(() =>
    expect(within(main).getByRole('alert').textContent).toBe(
      en('write-timeout'),
    ),
  )
  await waitFor(() =>
    expect(
      within(group)
        .getAllByRole('button', { name: /^Remove tag / })
        .map((b) => accName(b).replace('Remove tag ', '')),
    ).toEqual(['v2', 'gpu']),
  )
  expect(reads, 'the list read again').toBeGreaterThanOrEqual(2)
  expect(bff.calls.some((c) => c.method === 'PUT')).toBe(true)
})

// ── 31 A.1, A.7, A.9: the field's status, its alert and its Escape (design review) ─

/** Escape in the box, as the keyboard sends it. */
function pressEscape(box: HTMLInputElement) {
  fireEvent.keyDown(box, { key: 'Escape', code: 'Escape' })
  fireEvent.keyUp(box, { key: 'Escape', code: 'Escape' })
}

/** The sign-in dialog of the page: user `alice`, then Sign in. */
async function signInInDialog() {
  const d = await screen.findByRole('dialog', { name: en('signin-title') })
  expect(dialogs.opened, 'opened with showModal()').toContain(d)
  fireEvent.change(
    within(d).getByRole('textbox', { name: en('signin-username') }),
    { target: { value: 'alice' } },
  )
  fireEvent.change(
    within(d).getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'hunter2' } },
  )
  fireEvent.click(within(d).getByRole('button', { name: en('signin-submit') }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
}

/** The field's card: the section of the model page's card, else the field's
 *  own wrapper on the instance page. */
function cardOf(group: HTMLElement): HTMLElement {
  return (group.closest('section') ?? group.parentElement) as HTMLElement
}

test('31 A.9: a 401 on an add with the pill open: after Sign in the box keeps its text and has focus; with the pill closed the + has it', async () => {
  const p = await openPage(undefined, {
    modelProfileTags: refused(401, 'session-required'),
  })
  const box = await openPill(p)
  typeIn(box, 'edge')
  pressEnter(box)
  fireEvent.click(
    await within(cardOf(fieldOf(p))).findByRole('button', {
      name: en('session-sign-in'),
    }),
  )
  await signInInDialog()
  expect(
    within(cardOf(fieldOf(p))).queryByRole('alert'),
    'the alert is gone',
  ).toBeNull()
  const kept = within(cardOf(fieldOf(p))).getByRole('combobox', {
    name: en('instance-tag-new'),
  }) as HTMLInputElement
  expect(kept.value, 'the text typed is kept').toBe('edge')
  expect(document.activeElement, 'the pill open: focus on the box').toBe(kept)
  expect(tagWrites(p), 'the refused write is not resent').toHaveLength(1)
})

test('31 A.9: a 401 on a removal with the pill closed: after Sign in the focus is on the +', async () => {
  const p = await openPage(undefined, {
    modelProfileTags: refused(401, 'session-required'),
  })
  fireEvent.click(removeButton(p, 'fast'))
  fireEvent.click(
    await within(cardOf(fieldOf(p))).findByRole('button', {
      name: en('session-sign-in'),
    }),
  )
  await signInInDialog()
  await waitFor(() =>
    expect(document.activeElement, 'the pill closed: focus on the +').toBe(
      addButton(p),
    ),
  )
  expect(tagWrites(p), 'the refused write is not resent').toHaveLength(1)
})

test('31 A.1: the status, the alert, the sign-in and the hint stand outside the field group, in the card (model page)', async () => {
  const p = await openPage(undefined, {
    modelProfileTags: refused(401, 'session-required'),
  })
  fireEvent.click(removeButton(p, 'fast'))
  await within(cardOf(fieldOf(p))).findByRole('button', {
    name: en('session-sign-in'),
  })
  const group = fieldOf(p)
  const card = cardOf(group)
  const hint = card.querySelector<HTMLElement>('[id$="-hint"]')
  expect(hint, 'the hint is in the card').not.toBeNull()
  for (const [what, el] of [
    ['the hint', hint!],
    ['the status', within(card).getByRole('status')],
    ['the alert', within(card).getByRole('alert')],
    [
      'Sign in',
      within(card).getByRole('button', { name: en('session-sign-in') }),
    ],
  ] as [string, HTMLElement][]) {
    expect(group.contains(el), `${what} is outside the group`).toBe(false)
    expect(card.contains(el), `${what} is in the card`).toBe(true)
  }
})

test('31 A.1 (instance page): the status, the alert, the sign-in and the hint stand outside the field group, in its wrapper', async () => {
  const item = {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    port: 8080,
    tags: ['edge', 'v2', 'gpu'],
    instanceTags: ['v2', 'gpu'],
  }
  fakeBff({
    instances: [item],
    boot: { read: () => reply(200, { enabled: true }) },
    instanceTags: refused(401, 'session-required'),
  })
  startAt('#/instances/default')
  render(<App />)
  const main = screen.getByRole('main')
  const group = await within(main).findByRole('group', {
    name: en('instance-tags-own'),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('instance-tag-add') }),
  )
  const box = (await within(group).findByRole('combobox', {
    name: en('instance-tag-new'),
  })) as HTMLInputElement
  typeIn(box, 'fast')
  pressEnter(box)
  await within(main).findByRole('alert')
  const card = cardOf(group)
  const hint = card.querySelector<HTMLElement>('[id$="-hint"]')
  expect(hint, 'the hint is in the wrapper').not.toBeNull()
  for (const [what, el] of [
    ['the hint', hint!],
    ['the status', within(card).getByRole('status')],
    ['the alert', within(card).getByRole('alert')],
    [
      'Sign in',
      within(card).getByRole('button', { name: en('session-sign-in') }),
    ],
  ] as [string, HTMLElement][]) {
    expect(group.contains(el), `${what} is outside the group`).toBe(false)
  }
})

test('31 A.7: Escape after a duplicate closes the pill and clears its error (model page)', async () => {
  const p = await openPage()
  const box = await openPill(p)
  typeIn(box, 'coding')
  pressEnter(box)
  await waitFor(() => expect(box.getAttribute('aria-invalid')).toBe('true'))
  pressEscape(box)
  await waitFor(() =>
    expect(
      within(cardOf(fieldOf(p))).queryByRole('combobox', {
        name: en('instance-tag-new'),
      }),
      'the pill is closed',
    ).toBeNull(),
  )
  expect(
    within(cardOf(fieldOf(p))).queryByText(
      en('model-profile-tag-shown', 'coding'),
    ),
    'the error is cleared',
  ).toBeNull()
})

test('31 A.7: Escape after a 422 closes the pill and clears its error (model page)', async () => {
  // `Fast` is no duplicate of `coding` alone (the client check is for `fast`).
  const p = await openPage(
    { tags: ['coding'] },
    {
      modelProfileTags: refused(422, 'server-bad-tags', BAD_ARGS, 'tags'),
    },
  )
  const box = await openPill(p)
  typeIn(box, 'Fast')
  pressEnter(box)
  await waitFor(() =>
    expect(within(cardOf(fieldOf(p))).getByText(BAD_TEXT)).toBeTruthy(),
  )
  pressEscape(box)
  await waitFor(() =>
    expect(
      within(cardOf(fieldOf(p))).queryByRole('combobox', {
        name: en('instance-tag-new'),
      }),
      'the pill is closed',
    ).toBeNull(),
  )
  expect(
    within(cardOf(fieldOf(p))).queryByText(BAD_TEXT),
    'the error is cleared',
  ).toBeNull()
})

test('31 A.7 (instance page): Escape after a duplicate and after a 422 closes the pill and clears its error', async () => {
  const item = {
    id: 'default',
    engine: 'llama.cpp',
    state: 'active',
    port: 8080,
    tags: ['edge', 'v2', 'gpu'],
    instanceTags: ['v2', 'gpu'],
  }
  for (const [answer, typed, errorText] of [
    [undefined, 'gpu', en('instance-tag-shown', 'gpu')],
    [refused(422, 'server-bad-tags', BAD_ARGS, 'tags'), 'Fast', BAD_TEXT],
  ] as const) {
    fakeBff({
      instances: [item],
      boot: { read: () => reply(200, { enabled: true }) },
      ...(answer === undefined ? {} : { instanceTags: answer }),
    })
    startAt('#/instances/default')
    render(<App />)
    const main = screen.getByRole('main')
    const group = await within(main).findByRole('group', {
      name: en('instance-tags-own'),
    })
    fireEvent.click(
      within(group).getByRole('button', { name: en('instance-tag-add') }),
    )
    const box = (await within(group).findByRole('combobox', {
      name: en('instance-tag-new'),
    })) as HTMLInputElement
    typeIn(box, typed)
    pressEnter(box)
    await within(group).findByText(errorText)
    pressEscape(box)
    await waitFor(() =>
      expect(
        within(group).queryByRole('combobox', { name: en('instance-tag-new') }),
        'the pill is closed',
      ).toBeNull(),
    )
    expect(
      within(group).queryByText(errorText),
      'the error is cleared',
    ).toBeNull()
    cleanup()
    vi.unstubAllGlobals()
  }
})
