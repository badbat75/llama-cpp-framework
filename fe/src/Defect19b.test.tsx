// Defect 19b (PLAN.md step 19): on the instance page's "New tag" box (brief 15,
// slices C1 and C2, the component fe/src/TagsField.tsx), a label typed so that
// it matches an existing suggestion partially opens the suggestions listbox;
// confirming the new label with the Add button or with Enter adds the tag but
// leaves the listbox open. Expected: confirming closes the list, and the box
// returns to its rest state (the `+` button, no combobox).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  instanceName,
  isHidden,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

/** The instance the page shows: its own tags v2 and gpu, the profile's edge. */
const TAG_ITEM = {
  id: 'default',
  engine: 'llama.cpp',
  state: 'active',
  port: 8080,
  tags: ['edge', 'v2', 'gpu'],
  instanceTags: ['v2', 'gpu'],
}

/** Another instance whose own tag `fast` is a suggestion of the first. */
const ITEM_B = {
  id: 'b',
  engine: 'llama.cpp',
  state: 'inactive',
  port: 8081,
  tags: ['fast', 'gpu'],
  instanceTags: ['fast'],
}

const TAGS = '/api/instances/default/tags'

beforeEach(() => {
  startAt('#/instances/default')
})

afterEach(async () => {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  cleanup()
  startAt('')
})

/** The page's parts this test reads. */
type Page = {
  bff: ReturnType<typeof fakeBff>
  field: HTMLElement
}

/** The app at the instance page, loaded, with its tags field in hand. */
async function openPage(): Promise<Page> {
  const options: BffOptions = {
    boot: { read: () => reply(200, { enabled: true }) },
    instances: [TAG_ITEM, ITEM_B],
    serverProfiles: [
      {
        id: 'default',
        engine: 'llama.cpp',
        port: 8080,
        tags: ['edge'],
        instance: 'default',
      },
      {
        id: 'big',
        engine: 'llama.cpp',
        port: 8090,
        tags: ['arm'],
        instance: null,
      },
    ],
  }
  const bff = fakeBff(options)
  render(<App />)
  const main = screen.getByRole('main')
  await screen.findByRole('heading', {
    level: 1,
    name: instanceName(TAG_ITEM),
  })
  const field = within(main).getByRole('group', {
    name: en('instance-tags-own'),
  })
  return { bff, field }
}

/** The field's `+` button. */
function addButton(p: Page): HTMLElement {
  return within(p.field).getByRole('button', { name: en('instance-tag-add') })
}

/** The pill's box: the combobox named "New tag". */
function newBox(p: Page): HTMLInputElement {
  return within(p.field).getByRole('combobox', {
    name: en('instance-tag-new'),
  }) as HTMLInputElement
}

/** The pill's Add button (the OK). */
function confirmButton(p: Page): HTMLElement {
  return within(p.field).getByRole('button', {
    name: en('instance-tag-confirm'),
  })
}

/** Clicks `+` and lets the page settle, then hands back the box. */
async function openPill(p: Page): Promise<HTMLInputElement> {
  fireEvent.click(addButton(p))
  await waitFor(() => expect(newBox(p)).toBeTruthy())
  return newBox(p)
}

/** Types in the box, as the keyboard does it. */
function typeIn(box: HTMLInputElement, value: string) {
  fireEvent.change(box, { target: { value } })
}

/** The listbox the box points at with aria-controls. */
function listboxOf(box: HTMLElement): HTMLElement {
  const id = box.getAttribute('aria-controls') ?? ''
  const list = document.getElementById(id)
  expect(list, 'the box names its listbox with aria-controls').not.toBeNull()
  return list!
}

/** The tags of every PUT to the instance's tags route, in order. */
function writtenTags(p: Page): string[][] {
  return p.bff.calls
    .filter((c) => c.method === 'PUT' && c.path === TAGS)
    .map((c) => (c.body as { tags?: string[] }).tags ?? [])
}

/** Types `fa` (a new label that partially matches the suggestion `fast`) and
 *  asserts the suggestions list is open before the confirm. */
async function typeOpenList(p: Page): Promise<HTMLInputElement> {
  const box = await openPill(p)
  typeIn(box, 'fa')
  await waitFor(() =>
    expect(
      box.getAttribute('aria-expanded'),
      'the list is open before the confirm',
    ).toBe('true'),
  )
  expect(
    isHidden(listboxOf(box)),
    'the suggestions listbox is shown before the confirm',
  ).toBe(false)
  expect(
    within(listboxOf(box)).getByRole('option', { name: 'fast' }),
    'fast is offered',
  ).toBeTruthy()
  return box
}

/** The state after a confirm that is a success: the tag is in the chips, the
 *  pill is closed, and the suggestions listbox is gone. */
async function expectSettled(p: Page, list: HTMLElement) {
  await waitFor(() =>
    expect(writtenTags(p), 'one write, with the new label').toEqual([
      ['v2', 'gpu', 'fa'],
    ]),
  )
  await waitFor(() =>
    expect(
      within(p.field)
        .getAllByRole('listitem')
        .map((li) => li.textContent?.replace(/\s*$/, '') ?? '')
        .some((t) => t.startsWith('fa')),
      'the new tag is a chip',
    ).toBe(true),
  )
  expect(
    within(p.field).queryByRole('combobox'),
    'the box is back at rest: no combobox',
  ).toBeNull()
  expect(
    within(p.field).getByRole('button', { name: en('instance-tag-add') }),
    'the + button is back',
  ).toBeTruthy()
  expect(
    isHidden(list),
    'the suggestions listbox is closed after the confirm',
  ).toBe(true)
  expect(
    within(p.field).queryByRole('listbox'),
    'no visible listbox remains in the field',
  ).toBeNull()
}

test('19b: confirming a partly matching new label with the OK button closes the suggestions list', async () => {
  const p = await openPage()
  const box = await typeOpenList(p)
  const list = listboxOf(box)

  fireEvent.click(confirmButton(p))

  await expectSettled(p, list)
})

test('19b: confirming a partly matching new label with Enter closes the suggestions list', async () => {
  const p = await openPage()
  const box = await typeOpenList(p)
  const list = listboxOf(box)

  fireEvent.keyDown(box, { key: 'Enter', code: 'Enter' })
  fireEvent.keyUp(box, { key: 'Enter', code: 'Enter' })

  await expectSettled(p, list)
})
