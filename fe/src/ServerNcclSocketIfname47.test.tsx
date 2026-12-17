// The Bootstrap interface field under the AllReduce select of the server form
// (fe/briefs/47-nccl-socket-ifname.md, criteria NS.1 to NS.11). NS.12, the
// 320 px reflow, has no layout in jsdom: it is the UX check's (fe/ux/check.js,
// the server-profile-nccl-error state). The fake answers the profile with
// NcclSocketIfname set explicitly, so the save bodies carry it.
// Amended by brief 72 (BL6n): the text box is a radio list of the node's
// interfaces, so NS.3 (the input's attributes and placeholder), NS.5's typed
// names, NS.7's typed names, NS.8, NS.9, NS.10 and the strings test read the
// group and its checked radio; a name outside the rule is now a SAVED value.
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
import strings from './strings/en_US.json'
import {
  en,
  fakeBff,
  isHidden,
  reply,
  serverProfileDoc,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const PUT = ['PUT', '/api/profiles/server/default'] as const

beforeEach(() => {
  startAt('#/profiles/server/default')
})

afterEach(async () => {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The page with the form loaded: AllReduce `allreduce`, the name `name`. */
async function loaded(
  allreduce: string | null,
  name: string | null = null,
  options: BffOptions = {},
) {
  const bff = fakeBff({
    serverProfile: () =>
      reply(
        200,
        serverProfileDoc({ CudaAllreduce: allreduce, NcclSocketIfname: name }),
      ),
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  return { bff, main }
}

/** The field's group, or null while it is hidden (the hidden attribute). */
function ifname(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('group', { name: 'Bootstrap interface' })
}

/** The checked radio of the field, once the group is there. */
function checked(main: HTMLElement): HTMLInputElement {
  const group = ifname(main)
  expect(group, 'the field is shown').not.toBeNull()
  return within(group!)
    .getAllByRole('radio')
    .find((r) => (r as HTMLInputElement).checked) as HTMLInputElement
}

/** Checks the radio named `name` (its row is there once the read answered). */
async function pick(main: HTMLElement, name: string) {
  const radio = await within(ifname(main)!).findByRole('radio', { name })
  fireEvent.click(radio)
}

/** A change elsewhere that makes the form dirty without touching the field. */
function dirty(main: HTMLElement) {
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '17')
}

/** The elements Tab reaches inside `root`, in DOM order (the tab-order rule of
 * ModelProfileSave16.test.tsx, kept here so this file stands alone). */
function tabbable(root: HTMLElement): HTMLElement[] {
  return [
    ...root.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el),
  )
}

function allreduce(main: HTMLElement): HTMLSelectElement {
  return within(main).getByRole('combobox', {
    name: en('server-allreduce'),
  }) as HTMLSelectElement
}

function graphs(main: HTMLElement): HTMLInputElement {
  return within(main).getByRole('checkbox', {
    name: en('server-gpu-graphs-toggle'),
  }) as HTMLInputElement
}

/** The SDK card's toggle, open or closed (the count is read only when closed). */
function sdkToggle(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', {
    name: new RegExp(`^${en('server-sdk')}( \\d+ changed)?$`),
  })
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** Clicks Save and waits for the n-th PUT of the page (1 by default). */
async function save(main: HTMLElement, bff: ReturnType<typeof fakeBff>, n = 1) {
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => expect(bff.to(...PUT)).toHaveLength(n))
}

/** The value the last save sent for the field. */
function sentName(bff: ReturnType<typeof fakeBff>): unknown {
  const last = bff.to(...PUT).at(-1)!
  return (last.body as { values: Record<string, unknown> }).values
    .NcclSocketIfname
}

/** The field's error: aria-invalid, and the error's text named by aria-describedby. */
function expectError(el: HTMLElement, text: string) {
  expect(el.getAttribute('aria-invalid')).toBe('true')
  const texts = (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent)
  expect(texts).toContain(text)
}

// ── NS.1: where the field shows ─────────────────────────────────────────

test('NS.1: at nccl and at default the field is shown right after the AllReduce select and before the CUDA graphs checkbox', async () => {
  for (const choice of ['nccl', null]) {
    const { main } = await loaded(choice)
    const group = ifname(main)
    expect(group, `CudaAllreduce ${choice}: the field is shown`).not.toBeNull()
    expect(
      allreduce(main).compareDocumentPosition(group!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `CudaAllreduce ${choice}: after the select`,
    ).toBeTruthy()
    expect(
      group!.compareDocumentPosition(graphs(main)) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `CudaAllreduce ${choice}: before the CUDA graphs checkbox`,
    ).toBeTruthy()
    cleanup()
  }
})

test('NS.1: at internal and at none the field is hidden and out of the Tab order', async () => {
  for (const choice of ['internal', 'none']) {
    const { main } = await loaded(choice, 'eno1')
    expect(
      ifname(main),
      `CudaAllreduce ${choice}: the field is hidden`,
    ).toBeNull()
    expect(
      tabbable(main).filter((el) => el.getAttribute('value') === 'eno1'),
      `CudaAllreduce ${choice}: no Tab stop on a hidden radio`,
    ).toEqual([])
    cleanup()
  }
})

// ── NS.2: the select moves the field, and no focus ──────────────────────

test('NS.2: moving the select to nccl or default shows the field and keeps the focus on the select; to internal or none hides it', async () => {
  const { main } = await loaded('internal')
  const select = allreduce(main)
  select.focus()
  fireEvent.change(select, { target: { value: 'nccl' } })
  expect(ifname(main), 'shown at nccl').not.toBeNull()
  expect(document.activeElement, 'the focus stays on the select').toBe(select)
  // Amended by 108a: "default" is the box, not an option.
  fireEvent.click(
    within(select.closest('fieldset') as HTMLElement).getByRole('checkbox', {
      name: en('field-default'),
    }),
  )
  expect(ifname(main), 'shown while the box is ticked').not.toBeNull()
  expect(document.activeElement, 'the focus stays on the select').toBe(select)
  // Amended by 108a: untick the box before choosing, a ticked select is disabled.
  fireEvent.click(
    within(select.closest('fieldset') as HTMLElement).getByRole('checkbox', {
      name: en('field-default'),
    }),
  )
  fireEvent.change(select, { target: { value: 'none' } })
  expect(ifname(main), 'hidden at none').toBeNull()
})

test('NS.2 (amended by 72 BI72.10): Tab from the select reaches the field next while it is shown: its About button, then the checked radio, before the CUDA graphs checkbox', async () => {
  const { main } = await loaded('nccl', 'eno1')
  await pick(main, 'eno1')
  const stops = tabbable(main)
  const at = stops.indexOf(allreduce(main))
  expect(at, 'the select is a Tab stop').toBeGreaterThanOrEqual(0)
  const about = within(main).getByRole('button', {
    name: `${en('field-about')} Bootstrap interface`,
  })
  expect(stops.slice(at + 1, at + 3)).toEqual([about, checked(main)])
})

// ── NS.3 (amended by 72): no text box, the checked radio is the value ────

test('NS.3 (amended by 72): the field holds radios and no text box, no placeholder', async () => {
  const { main } = await loaded('nccl', 'eno1')
  expect(
    within(main).queryByRole('textbox', { name: 'Bootstrap interface' }),
  ).toBeNull()
  expect(within(ifname(main)!).getAllByRole('radio').length).toBeGreaterThan(0)
  expect(main.querySelector('input[placeholder="unset: lo"]')).toBeNull()
})

// ── NS.4: the name and the shared hint ──────────────────────────────────

test('NS.4 (amended by 72): the group is named "Bootstrap interface" by its visible legend, and its About button opens the hint, one paragraph per line', async () => {
  const { main } = await loaded('nccl')
  const group = ifname(main)!
  expect(group.tagName).toBe('FIELDSET')
  expect(group.querySelector('legend')?.textContent).toContain(
    'Bootstrap interface',
  )
  const about = within(main).getByRole('button', {
    name: `${en('field-about')} Bootstrap interface`,
  })
  expect(about.getAttribute('aria-expanded')).toBe('false')
  const hint = document.getElementById(about.getAttribute('aria-controls')!)
  expect(hint, 'the About button controls the hint').not.toBeNull()
  fireEvent.click(about)
  expect(about.getAttribute('aria-expanded')).toBe('true')
  expect(isHidden(hint)).toBe(false)
  const lines = en('server-nccl-ifname-hint').split('\n')
  expect([...hint!.querySelectorAll('p')].map((p) => p.textContent)).toEqual(
    lines,
  )
})

// ── NS.5 (amended by 72): what a save sends for the name ─────────────────

test('NS.5 (amended by 72): checking lo over a saved name sends null (72 BI72.5)', async () => {
  const { main, bff } = await loaded('nccl', 'eno1')
  await pick(main, 'lo')
  await save(main, bff)
  expect(sentName(bff)).toBeNull()
})

test('NS.5 (amended by 72): a checked listed interface is saved as its name', async () => {
  const { main, bff } = await loaded('nccl', 'wlan0')
  await pick(main, 'eno1')
  await save(main, bff)
  expect(sentName(bff)).toBe('eno1')
})

test('NS.5 (amended by 72): lo saved in the file is saved as lo', async () => {
  const { main, bff } = await loaded('nccl', 'lo')
  dirty(main)
  await save(main, bff)
  expect(sentName(bff)).toBe('lo')
})

// ── NS.6: the picked name survives a hide, and counts while hidden ──────

test('NS.6 (amended by 72): a name picked under nccl is saved with the AllReduce moved to internal, shows again at nccl, and counts in the SDK card while hidden', async () => {
  const { main, bff } = await loaded('nccl', null)
  await pick(main, 'eno1')
  fireEvent.change(allreduce(main), { target: { value: 'internal' } })
  expect(ifname(main), 'hidden at internal').toBeNull()
  fireEvent.click(sdkToggle(main))
  expect(
    within(main).getByText(en('card-changed', '2')),
    'the SDK card counts the hidden name too',
  ).toBeTruthy()
  await save(main, bff)
  const values = (bff.to(...PUT).at(-1)!.body as { values: unknown }).values
  expect(values).toMatchObject({
    CudaAllreduce: 'internal',
    NcclSocketIfname: 'eno1',
  })
  fireEvent.click(sdkToggle(main))
  fireEvent.change(allreduce(main), { target: { value: 'nccl' } })
  expect(checked(main).value, 'the picked name is shown again').toBe('eno1')
})

// ── NS.7 (amended by 72): the rule, through SAVED values ─────────────────

const REFUSED = [
  '^lo',
  '=lo',
  'lo,eth0',
  'eth 0',
  'a/b',
  'a:b',
  'lo;x',
  '.',
  '..',
  'abcdefghijklmnop',
]

test('NS.7 (amended by 72): a saved value outside the rule is refused on Save with no request, said under the field on its checked radio', async () => {
  for (const value of REFUSED) {
    const { main, bff } = await loaded('nccl', value)
    dirty(main)
    fireEvent.click(
      within(main).getByRole('button', { name: en('save-button') }),
    )
    await waitFor(() =>
      expect(checked(main).getAttribute('aria-invalid'), value).toBe('true'),
    )
    expectError(checked(main), en('field-error-nccl-ifname'))
    expect(bff.to(...PUT), `${value}: no request`).toHaveLength(0)
    cleanup()
  }
})

test('NS.7 (amended by 72): saved lo, eth0, enp19s0, br-lan, wlan0.1, a_b and exactly 15 characters are accepted and sent as they are', async () => {
  const accepted = [
    'lo',
    'eth0',
    'enp19s0',
    'br-lan',
    'wlan0.1',
    'a_b',
    'abcdefghijklmno',
  ]
  for (const value of accepted) {
    const { main, bff } = await loaded('nccl', value)
    dirty(main)
    await save(main, bff)
    expect(sentName(bff), value).toBe(value)
    cleanup()
  }
})

// ── NS.8 (amended by 72): a refused value is marked under the list and focused ──

test('NS.8 (amended by 72): a refused value shows its error under the field, marks the checked radio aria-invalid, and focuses it', async () => {
  const { main, bff } = await loaded('nccl', 'a/b')
  dirty(main)
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() =>
    expect(checked(main).getAttribute('aria-invalid')).toBe('true'),
  )
  const radio = checked(main)
  const error = within(main).getByText(en('field-error-nccl-ifname'))
  expect(
    radio.compareDocumentPosition(error) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the error sits under the radio',
  ).toBeTruthy()
  expectError(radio, en('field-error-nccl-ifname'))
  expect(document.activeElement, 'focus on the radio').toBe(radio)
  expect(bff.to(...PUT)).toHaveLength(0)
})

// ── NS.9 (amended by 72): a refused value keeps the field shown while hidden ──

/** Select at `none`, the saved name `^lo` refused on Save; returns the radio. */
async function refusedAtNone(main: HTMLElement): Promise<HTMLInputElement> {
  fireEvent.change(allreduce(main), { target: { value: 'none' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  return waitFor(() => {
    expect(ifname(main), 'shown while the error stands').not.toBeNull()
    const el = checked(main)
    expect(el.getAttribute('aria-invalid')).toBe('true')
    return el
  })
}

test('NS.9 (amended by 72): a refused name with the AllReduce at none keeps the field shown with its error and focus', async () => {
  const { main } = await loaded('nccl', '^lo')
  const radio = await refusedAtNone(main)
  expectError(radio, en('field-error-nccl-ifname'))
  expect(document.activeElement, 'focus on the radio').toBe(radio)
})

test('NS.9 (a, amended by 72): picking another row after a refusal keeps the field in the DOM and clears aria-invalid', async () => {
  const { main } = await loaded('nccl', '^lo')
  await refusedAtNone(main)
  const group = ifname(main)
  await pick(main, 'eno1')
  expect(ifname(main), 'still shown after the pick').toBe(group)
  expect(checked(main).value).toBe('eno1')
  expect(checked(main).getAttribute('aria-invalid')).toBeNull()
})

test('NS.9 (b, amended by 72): after the pick, moving the select to internal hides the field', async () => {
  const { main } = await loaded('nccl', '^lo')
  await refusedAtNone(main)
  await pick(main, 'eno1')
  expect(ifname(main), 'shown after a pick').not.toBeNull()
  fireEvent.change(allreduce(main), { target: { value: 'internal' } })
  expect(ifname(main), 'hidden at internal').toBeNull()
})

test('NS.9 (c, amended by 72): a successful save hides the field shown by the refusal, at none', async () => {
  const { main, bff } = await loaded('nccl', '^lo')
  await refusedAtNone(main)
  await pick(main, 'eno1')
  expect(ifname(main), 'shown until the save').not.toBeNull()
  await save(main, bff)
  await waitFor(() => expect(ifname(main), 'hidden after the save').toBeNull())
})

test('NS.9 (d, amended by 72): a refused hidden name at internal reveals the field; Discard hides it again', async () => {
  const { main } = await loaded('internal', '^lo')
  expect(ifname(main), 'hidden at internal').toBeNull()
  dirty(main)
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => {
    expect(ifname(main), 'revealed by the refusal').not.toBeNull()
    expect(checked(main).getAttribute('aria-invalid')).toBe('true')
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  await waitFor(() => expect(ifname(main), 'hidden after discard').toBeNull())
})

// ── NS.10: a 422 from the server names the field ────────────────────────

test('NS.10 (amended by 72): a 422 nccl-ifname-bad shows its text, filled with the value, under the field on the checked radio, as NS.8', async () => {
  const { main, bff } = await loaded('nccl', 'eno1', {
    serverProfileSave: () =>
      reply(422, {
        key: 'nccl-ifname-bad',
        args: ['^lo'],
        field: 'NcclSocketIfname',
      }),
  })
  dirty(main)
  await save(main, bff)
  await waitFor(() =>
    expect(checked(main).getAttribute('aria-invalid')).toBe('true'),
  )
  const radio = checked(main)
  expectError(radio, en('api-nccl-ifname-bad', '^lo'))
  expect(document.activeElement, 'focus on the radio').toBe(radio)
})

// ── NS.1 guard: an absent key is no field ───────────────────────────────

test('NS.1: a document without the NcclSocketIfname key shows no field at nccl, and a save sends no such key', async () => {
  const doc = serverProfileDoc({ CudaAllreduce: 'nccl' })
  delete (doc.values as Record<string, unknown>).NcclSocketIfname
  const bff = fakeBff({ serverProfile: () => reply(200, doc) })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  expect(allreduce(main).value, 'AllReduce reads nccl').toBe('nccl')
  expect(ifname(main), 'no key: no field').toBeNull()
  // Save is disabled on a clean form: edit another field to make it dirty.
  dirty(main)
  await save(main, bff)
  const values = (bff.to(...PUT).at(-1)!.body as { values: object }).values
  expect(values, 'no key sent').not.toHaveProperty('NcclSocketIfname')
})

// ── NS.11: the AllReduce hint's amended lines ───────────────────────────

test('NS.11: the default and nccl lines of server-allreduce-hint carry the amended texts (en_US.json)', () => {
  const lines = strings['server-allreduce-hint'].split('\n')
  expect(lines).toContain(
    "default = don't set the variable: on Linux the collective library when the build links one (RCCL for ROCm), then the internal method; on Windows the internal one. Shows the Bootstrap interface field below.",
  )
  expect(lines).toContain(
    'nccl = the collective library (RCCL on ROCm; NCCL on CUDA where the build found it). Shows the Bootstrap interface field below.',
  )
})

// ── The strings of brief 47, as brief 72 rewords them (BI72.11) ─────────

test("the brief 47 strings are in en_US.json with brief 72's English, and the placeholder is gone", () => {
  const s = strings as Record<string, string>
  expect(s['server-nccl-ifname']).toBe('Bootstrap interface')
  expect(s).not.toHaveProperty('server-nccl-ifname-default')
  expect(s['field-error-nccl-ifname']).toBe(
    'This is not one interface name, so it cannot be saved. Choose an interface from the list.',
  )
  expect(s['api-nccl-ifname-bad']).toBe(
    '{0} is not one interface name. Choose an interface from the list.',
  )
  const hint = s['server-nccl-ifname-hint']!.split('\n')
  expect(hint).toHaveLength(4)
  expect(hint[2]).toBe(
    'Keep lo unless you have a reason to choose another interface.',
  )
  expect(hint.at(-1)).toBe('Variable: NCCL_SOCKET_IFNAME')
})
