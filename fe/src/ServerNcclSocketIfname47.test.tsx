// The Bootstrap interface field under the AllReduce select of the server form
// (fe/briefs/47-nccl-socket-ifname.md, criteria NS.1 to NS.11). NS.12, the
// 320 px reflow, has no layout in jsdom: it is the UX check's (fe/ux/check.js,
// the server-profile-nccl-error state). The fake answers the profile with
// NcclSocketIfname set explicitly, so the save bodies carry it.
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

/** The field's input, or null while it is hidden (the hidden attribute). */
function ifname(main: HTMLElement): HTMLInputElement | null {
  return within(main).queryByRole('textbox', {
    name: 'Bootstrap interface',
  }) as HTMLInputElement | null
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
    const input = ifname(main)
    expect(input, `CudaAllreduce ${choice}: the field is shown`).not.toBeNull()
    expect(
      allreduce(main).compareDocumentPosition(input!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `CudaAllreduce ${choice}: after the select`,
    ).toBeTruthy()
    expect(
      input!.compareDocumentPosition(graphs(main)) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `CudaAllreduce ${choice}: before the CUDA graphs checkbox`,
    ).toBeTruthy()
    cleanup()
  }
})

test('NS.1: at internal and at none the field is hidden and out of the Tab order', async () => {
  for (const choice of ['internal', 'none']) {
    const { main } = await loaded(choice)
    const input = within(main).queryByLabelText('Bootstrap interface', {
      selector: 'input',
    })
    expect(
      input === null || isHidden(input),
      `CudaAllreduce ${choice}: the field is hidden`,
    ).toBe(true)
    expect(
      tabbable(main).filter((el) => el === input),
      `CudaAllreduce ${choice}: no Tab stop on the hidden field`,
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
  fireEvent.change(select, { target: { value: 'default' } })
  expect(ifname(main), 'shown at default').not.toBeNull()
  expect(document.activeElement, 'the focus stays on the select').toBe(select)
  fireEvent.change(select, { target: { value: 'none' } })
  expect(ifname(main), 'hidden at none').toBeNull()
})

test('NS.2: Tab from the select reaches the field next while it is shown: its About button, then its input, before the CUDA graphs checkbox', async () => {
  const { main } = await loaded('nccl', 'enp19s0')
  const stops = tabbable(main)
  const at = stops.indexOf(allreduce(main))
  expect(at, 'the select is a Tab stop').toBeGreaterThanOrEqual(0)
  // Field.tsx puts the About button before the control in every field, so the
  // field's own About button is the stop between the select and its input.
  const about = within(main).getByRole('button', {
    name: `${en('field-about')} Bootstrap interface`,
  })
  expect(stops.slice(at + 1, at + 3)).toEqual([about, ifname(main)])
})

// ── NS.3: the input's attributes and its value ──────────────────────────

test('NS.3: the input is a text box with autocomplete off, spellcheck off, the placeholder "unset: lo" and the document value', async () => {
  const { main } = await loaded('nccl', 'enp19s0')
  const input = ifname(main)!
  expect(input.type).toBe('text')
  expect(input.getAttribute('autocomplete')).toBe('off')
  expect(input.getAttribute('spellcheck')).toBe('false')
  expect(input.placeholder).toBe(en('server-nccl-ifname-default', 'lo'))
  expect(input.value).toBe('enp19s0')
})

test('NS.3: a null name shows an empty input', async () => {
  const { main } = await loaded('nccl', null)
  expect(ifname(main)!.value).toBe('')
})

// ── NS.4: the name and the shared hint ──────────────────────────────────

test('NS.4: the input is named "Bootstrap interface" by its visible label, and its About button opens the hint, one paragraph per line', async () => {
  const { main } = await loaded('nccl')
  const input = ifname(main)!
  expect(input.labels?.[0]?.textContent).toBe('Bootstrap interface')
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

// ── NS.5: what a save sends for the name ────────────────────────────────

test('NS.5: a blank or all-space name is saved as null', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  type(ifname(main)!, '   ')
  await save(main, bff)
  expect(sentName(bff)).toBeNull()
})

test('NS.5: a typed name is saved trimmed', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  type(ifname(main)!, ' eth0 ')
  await save(main, bff)
  expect(sentName(bff)).toBe('eth0')
})

test('NS.5: lo is saved as lo', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  type(ifname(main)!, 'lo')
  await save(main, bff)
  expect(sentName(bff)).toBe('lo')
})

// ── NS.6: the typed name survives a hide, and counts while hidden ───────

test('NS.6: a name typed under nccl is saved with the AllReduce moved to internal, shows again at nccl, and counts in the SDK card while hidden', async () => {
  const { main, bff } = await loaded('nccl', null)
  type(ifname(main)!, 'eth0')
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
    NcclSocketIfname: 'eth0',
  })
  fireEvent.click(sdkToggle(main))
  fireEvent.change(allreduce(main), { target: { value: 'nccl' } })
  expect(ifname(main)!.value, 'the typed name is shown again').toBe('eth0')
})

// ── NS.7: the client check refuses the rule's failures, with no request ──

test('NS.7: the client check refuses each value outside the rule, sends nothing, and says so', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  const refused = [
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
  for (const value of refused) {
    type(ifname(main)!, value)
    fireEvent.click(
      within(main).getByRole('button', { name: en('save-button') }),
    )
    await waitFor(() =>
      expect(ifname(main)!.getAttribute('aria-invalid'), value).toBe('true'),
    )
    expectError(ifname(main)!, en('field-error-nccl-ifname'))
  }
  expect(bff.to(...PUT), 'no request for a refused value').toHaveLength(0)
})

test('NS.7: the client check accepts lo, eth0, enp19s0, br-lan, wlan0.1, a_b and exactly 15 characters', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  const accepted = [
    'lo',
    'eth0',
    'enp19s0',
    'br-lan',
    'wlan0.1',
    'a_b',
    'abcdefghijklmno',
  ]
  for (const [i, value] of accepted.entries()) {
    type(ifname(main)!, value)
    await save(main, bff, i + 1)
    expect(sentName(bff), value).toBe(value)
  }
})

// ── NS.8: a refused value is marked under the input and focused ─────────

test('NS.8: a refused value shows its error under the input, marks it aria-invalid, and focuses it', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  type(ifname(main)!, 'a/b')
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  const input = ifname(main)!
  await waitFor(() => expect(input.getAttribute('aria-invalid')).toBe('true'))
  const error = within(main).getByText(en('field-error-nccl-ifname'))
  expect(
    input.compareDocumentPosition(error) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the error sits under the input',
  ).toBeTruthy()
  expectError(input, en('field-error-nccl-ifname'))
  expect(document.activeElement, 'focus on the input').toBe(input)
  expect(bff.to(...PUT)).toHaveLength(0)
})

// ── NS.9: a refused value keeps the field shown while hidden ────────────

test('NS.9: a refused name with the AllReduce at none keeps the field shown with its error and focus; a fix keeps it shown until a save or a select change', async () => {
  const { main } = await loaded('nccl', 'enp19s0')
  type(ifname(main)!, '^lo')
  fireEvent.change(allreduce(main), { target: { value: 'none' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  const input = await waitFor(() => {
    const el = ifname(main)
    expect(el, 'shown while the error stands').not.toBeNull()
    expect(el!.getAttribute('aria-invalid')).toBe('true')
    return el!
  })
  expectError(input, en('field-error-nccl-ifname'))
  expect(document.activeElement, 'focus on the input').toBe(input)
  type(input, 'eth0')
  expect(
    ifname(main),
    'fixed, but still shown until a save or a select change',
  ).not.toBeNull()
})

// ── NS.9 (a)-(c): the shown rule of a refusal (designer review of NS.9) ─
//
// A field shown by a refusal stays shown until the select changes or a save
// succeeds, never on a keystroke: the edit that clears the error must not
// unmount the input under the typing user. `keystroke` is one key as a user
// types it (the value the key leaves, then its change), since user-event is
// not in fe/package.json; the field is looked up again after each key.

function keystroke(input: HTMLInputElement, key: string) {
  const value =
    key === 'Backspace' ? input.value.slice(0, -1) : input.value + key
  fireEvent.keyDown(input, { key })
  fireEvent.change(input, { target: { value } })
}

/** Select at `none`, the name `^lo` refused on Save; returns the input. */
async function refusedAtNone(main: HTMLElement): Promise<HTMLInputElement> {
  type(ifname(main)!, '^lo')
  fireEvent.change(allreduce(main), { target: { value: 'none' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  return waitFor(() => {
    const el = ifname(main)
    expect(el, 'shown while the error stands').not.toBeNull()
    expect(el!.getAttribute('aria-invalid')).toBe('true')
    return el!
  })
}

test('NS.9 (a): one key at a time after a refusal keeps the input in the DOM and focused, and clears aria-invalid, at every key (designer review of NS.9)', async () => {
  const { main } = await loaded('nccl', 'enp19s0')
  const input = await refusedAtNone(main)
  for (const key of ['x', 'Backspace']) {
    keystroke(ifname(main)!, key)
    expect(ifname(main), `shown after ${key}`).toBe(input)
    expect(document.activeElement, `focus after ${key}`).toBe(input)
    expect(
      input.getAttribute('aria-invalid'),
      `aria-invalid after ${key}`,
    ).toBeNull()
  }
})

test('NS.9 (b): after the typing, moving the select to internal hides the field (designer review of NS.9)', async () => {
  const { main } = await loaded('nccl', 'enp19s0')
  const input = await refusedAtNone(main)
  keystroke(input, 'x')
  expect(ifname(main), 'shown after a key').toBe(input)
  fireEvent.change(allreduce(main), { target: { value: 'internal' } })
  expect(ifname(main), 'hidden at internal').toBeNull()
})

test('NS.9 (c): a successful save hides the field shown by the refusal, at none (designer review of NS.9)', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0')
  const input = await refusedAtNone(main)
  type(input, 'eth0')
  expect(ifname(main), 'shown until the save').not.toBeNull()
  await save(main, bff)
  await waitFor(() => expect(ifname(main), 'hidden after the save').toBeNull())
})

test('NS.9 (d): a refused hidden name at internal reveals the field; Discard hides it again (designer review of NS.9)', async () => {
  // The loaded profile holds internal, so Discard returns the select to it.
  const { main } = await loaded('internal', 'enp19s0')
  fireEvent.change(allreduce(main), { target: { value: 'nccl' } })
  type(ifname(main)!, '^lo')
  fireEvent.change(allreduce(main), { target: { value: 'internal' } })
  expect(ifname(main), 'hidden at internal').toBeNull()
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await waitFor(() => {
    const el = ifname(main)
    expect(el, 'revealed by the refusal').not.toBeNull()
    expect(el!.getAttribute('aria-invalid')).toBe('true')
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('save-discard') }),
  )
  expect(allreduce(main).value, 'select back at internal').toBe('internal')
  await waitFor(() => expect(ifname(main), 'hidden after discard').toBeNull())
})

// ── NS.10: a 422 from the server names the field ────────────────────────

test('NS.10: a 422 nccl-ifname-bad shows its text, filled with the value, under the input, as NS.8', async () => {
  const { main, bff } = await loaded('nccl', 'enp19s0', {
    serverProfileSave: () =>
      reply(422, {
        key: 'nccl-ifname-bad',
        args: ['^lo'],
        field: 'NcclSocketIfname',
      }),
  })
  type(ifname(main)!, 'eth0')
  await save(main, bff)
  const input = ifname(main)!
  await waitFor(() => expect(input.getAttribute('aria-invalid')).toBe('true'))
  expectError(input, en('api-nccl-ifname-bad', '^lo'))
  expect(document.activeElement, 'focus on the input').toBe(input)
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
  type(within(main).getByRole('textbox', { name: 'Batch threads' }), '17')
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

// ── The strings of brief 47 in the real file (the EN mirror above is test code) ──

test("the brief 47 strings are in en_US.json with the brief's English", () => {
  expect(strings['server-nccl-ifname']).toBe('Bootstrap interface')
  expect(strings['server-nccl-ifname-default']).toBe('unset: {0}')
  expect(strings['field-error-nccl-ifname']).toBe(
    'Enter one interface name, such as lo or eth0: at most 15 letters, digits, dots, hyphens or underscores.',
  )
  expect(strings['api-nccl-ifname-bad']).toBe(
    '{0} is not one interface name: use at most 15 letters, digits, dots, hyphens or underscores, such as lo.',
  )
  const hint = strings['server-nccl-ifname-hint'].split('\n')
  expect(hint).toHaveLength(4)
  expect(hint.at(-1)).toBe('Variable: NCCL_SOCKET_IFNAME')
})
