// Brief 27, slice R5: the GPUs of a server profile (#/profiles/server/<id>).
// The Devices field of the Resources card reads a fieldset with three radios,
// a check list of the node's probe, and the saved ids the probe does not list.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  DEVICES,
  before,
  en,
  fakeBff,
  held,
  reply,
  serverProfileDoc,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/profiles/server/default'

beforeEach(() => {
  startAt(HASH)
})

afterEach(async () => {
  // A link click queues its hashchange as a task: let it land on this test's
  // page, not on the next test's.
  await flushTasks()
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** Lets jsdom's queued tasks (a hashchange, a dialog closing) run. */
async function flushTasks(n = 2) {
  await act(async () => {
    for (let i = 0; i < n; i++) await new Promise((r) => setTimeout(r, 0))
  })
}

/** The page, with its Server form loaded. */
async function loaded(options: BffOptions = {}) {
  // The default document is used by the instance profile `default`: its name is
  // in the store, so the page's references are named (28 V2b.3).
  const bff = fakeBff({
    profileNames: {
      server: {},
      instance: { default: 'Main profile' },
      model: {},
    },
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

/** The Resources card's body, the fieldset's own box. */
function resourcesBody(main: HTMLElement): HTMLElement {
  const heading = within(main).getByRole('heading', {
    level: 3,
    name: en('server-resources'),
  })
  const body = heading.nextElementSibling
  if (!(body instanceof HTMLElement)) {
    throw new Error('the Resources card has no body')
  }
  return body
}

/** The GPUs fieldset of the Resources card. */
function devicesFieldset(main: HTMLElement): HTMLElement {
  return within(main).getByRole('group', {
    name: en('server-devices'),
  }) as HTMLElement
}

/** The row label of a probe's GPU. */
function row(id: string, name: string, totalMib: number): string {
  return en('server-devices-row', id, name, `${totalMib}`)
}

/** The row label of a saved id the probe does not list. */
function missing(id: string): string {
  return en('server-devices-row-missing', id)
}

const CUDA = row('CUDA0', 'NVIDIA GeForce RTX 5080', 16304)
const ROCM = row('ROCm0', 'AMD Radeon AI PRO R9700', 32624)
const VULKAN = row('Vulkan0', 'Intel Arc Graphics', 8129)

// ── 27 R5.1: where ──────────────────────────────────────────────────────

test('27 R5.1: the Resources card starts with a GPUs fieldset, its hint and three radios in order', async () => {
  const { main } = await loaded({ devices: DEVICES })
  const fieldset = devicesFieldset(main)
  expect(fieldset.tagName, 'a fieldset').toBe('FIELDSET')
  expect(resourcesBody(main).firstElementChild, 'the card starts with it').toBe(
    fieldset,
  )

  const described = fieldset.getAttribute('aria-describedby')
  expect(described, 'the fieldset describes its hint').not.toBeNull()
  const hint = described!
    .split(/\s+/)
    .map((id) => document.getElementById(id))
    .find((el) => el?.textContent === en('server-devices-hint'))
  expect(hint, 'the hint by its id').toBeDefined()

  const radios = within(fieldset).getAllByRole('radio') as HTMLInputElement[]
  expect(radios, 'three radios').toHaveLength(3)
  const order = [
    en('server-devices-all'),
    en('server-devices-some'),
    en('server-devices-none'),
  ]
  order.forEach((name, i) => {
    expect(radios[i], `${name} in order`).toBe(
      within(fieldset).getByRole('radio', { name }),
    )
  })
})

// ── 27 R5.2: from the read ──────────────────────────────────────────────

test('27 R5.2a: Devices null checks Every GPU of this node', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({})),
    devices: DEVICES,
  })
  const all = within(devicesFieldset(main)).getByRole('radio', {
    name: en('server-devices-all'),
  }) as HTMLInputElement
  expect(all.checked, 'the all radio is checked').toBe(true)
})

test("27 R5.2b: Devices 'NONE' checks No GPU (CPU only)", async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'NONE' })),
    devices: DEVICES,
  })
  const none = within(devicesFieldset(main)).getByRole('radio', {
    name: en('server-devices-none'),
  }) as HTMLInputElement
  expect(none.checked, 'the none radio is checked').toBe(true)
})

// ── 27 R5.3: the list ───────────────────────────────────────────────────

test('27 R5.3: a saved list checks Only these GPUs and lists the probe rows in probe order', async () => {
  const { main } = await loaded({
    serverProfile: () =>
      reply(200, serverProfileDoc({ Devices: 'ROCm0,CUDA0' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  expect(some.checked, 'the some radio is checked').toBe(true)

  const boxes = within(fieldset).getAllByRole('checkbox') as HTMLInputElement[]
  expect(boxes, 'one box per probe row').toHaveLength(3)
  expect(boxes[0], 'CUDA0 first').toBe(
    within(fieldset).getByRole('checkbox', { name: CUDA }),
  )
  expect(boxes[1], 'ROCm0 second').toBe(
    within(fieldset).getByRole('checkbox', { name: ROCM }),
  )
  expect(boxes[2], 'Vulkan0 third').toBe(
    within(fieldset).getByRole('checkbox', { name: VULKAN }),
  )
  expect(boxes[0].checked, 'CUDA0 is saved').toBe(true)
  expect(boxes[1].checked, 'ROCm0 is saved').toBe(true)
  expect(boxes[2].checked, 'Vulkan0 is not saved').toBe(false)

  const shown = new Date('2026-11-20T09:14:03Z').toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
  const line = within(fieldset).getByText(/^As of /)
  expect(line.textContent, 'the probe moment in local time').toBe(
    en('node-gpus-probed', shown),
  )
  expect(before(line, boxes[0]!), 'above the list').toBe(true)
})

test('27 R5.3b: a saved id the probe does not list is a checked missing row after the probe rows', async () => {
  const { main } = await loaded({
    serverProfile: () =>
      reply(200, serverProfileDoc({ Devices: 'CUDA0,Gone1' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  const boxes = within(fieldset).getAllByRole('checkbox') as HTMLInputElement[]
  expect(boxes, 'the three probe rows and the missing one').toHaveLength(4)
  expect(boxes[0], 'CUDA0 first').toBe(
    within(fieldset).getByRole('checkbox', { name: CUDA }),
  )
  expect(boxes[1], 'ROCm0 second').toBe(
    within(fieldset).getByRole('checkbox', { name: ROCM }),
  )
  expect(boxes[2], 'Vulkan0 third').toBe(
    within(fieldset).getByRole('checkbox', { name: VULKAN }),
  )
  const gone = within(fieldset).getByRole('checkbox', {
    name: missing('Gone1'),
  }) as HTMLInputElement
  expect(boxes[3], 'the missing row last').toBe(gone)
  expect(gone.checked, 'the missing row is checked').toBe(true)
})

// ── 27 R5.4: loading ────────────────────────────────────────────────────

test('27 R5.4: while the GPU read is held the form loads, the loading status shows, and the saved ids are labelled by their id alone until released', async () => {
  const devices = held()
  const { main } = await loaded({
    serverProfile: () =>
      reply(200, serverProfileDoc({ Devices: 'ROCm0,CUDA0' })),
    devices: devices.answer,
  })
  expect(
    within(main).getByRole('heading', {
      level: 3,
      name: en('server-network'),
    }),
    'the form is loaded',
  ).toBeTruthy()
  const fieldset = devicesFieldset(main)
  const loading = within(main)
    .queryAllByRole('status')
    .find((s) => s.textContent === en('server-devices-loading'))
  expect(loading, 'the loading status').toBeDefined()

  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  expect(some.checked, 'the some radio is checked').toBe(true)
  const boxes = within(fieldset).getAllByRole('checkbox') as HTMLInputElement[]
  expect(boxes, 'only the saved ids, as missing rows').toHaveLength(2)
  expect(
    within(fieldset).getByRole('checkbox', { name: 'ROCm0' }),
    'ROCm0 is labelled by its id alone until the read answers',
  ).toBeTruthy()
  expect(
    within(fieldset).getByRole('checkbox', { name: 'CUDA0' }),
    'CUDA0 is labelled by its id alone until the read answers',
  ).toBeTruthy()
  expect(
    within(fieldset).queryByRole('checkbox', { name: CUDA }),
    'no probe row yet',
  ).toBeNull()
  boxes.forEach((box) =>
    expect(box.checked, 'a saved id is checked').toBe(true),
  )

  devices.resolve(reply(200, DEVICES))
  await within(fieldset).findByRole('checkbox', { name: CUDA })
  expect(
    within(fieldset).queryByRole('checkbox', { name: missing('ROCm0') }),
    'the missing row became a probe row',
  ).toBeNull()
  expect(
    within(fieldset).queryByRole('checkbox', { name: missing('CUDA0') }),
    'the missing row became a probe row',
  ).toBeNull()
  expect(
    within(main)
      .queryAllByRole('status')
      .filter((s) => s.textContent === en('server-devices-loading')),
    'the loading status is gone',
  ).toHaveLength(0)
})

// ── 27 R5.5: the answers that leave no list ─────────────────────────────

describe('27 R5.5', () => {
  test('27 R5.5: an empty probe shows no GPU was found', async () => {
    const { main } = await loaded({
      devices: { probedAt: '2026-11-20T09:14:03Z', devices: [] },
    })
    expect(
      within(main).getByText(en('node-gpu-memory-none')),
      'the none sentence',
    ).toBeTruthy()
  })

  test('27 R5.5: a null probedAt shows no probe answered', async () => {
    const { main } = await loaded({
      devices: { probedAt: null, devices: [] },
    })
    expect(
      within(main).getByText(en('model-profile-gpu-no-probe')),
      'the no-probe sentence',
    ).toBeTruthy()
  })

  test('27 R5.5: a failed read shows the failure and a Read again that reads again and keeps the focus', async () => {
    const { bff, main } = await loaded({
      devices: () => reply(503, { key: 'client-unavailable', args: [] }),
    })
    await within(main).findByText(en('server-devices-failed'))
    const reads = () =>
      bff.calls.filter(
        (c) => c.method === 'GET' && c.path === '/api/node/devices',
      ).length
    expect(reads(), 'the first read').toBe(1)

    const again = within(main).getByRole('button', {
      name: en('read-again'),
    })
    again.focus()
    fireEvent.click(again)
    await waitFor(() => expect(reads(), 'a second read').toBe(2))
    await waitFor(() => {
      const active = document.activeElement as HTMLElement | null
      expect(active?.tagName, 'the focus stays on the button').toBe('BUTTON')
      expect(active?.textContent?.trim(), 'Read again').toBe(en('read-again'))
    })
  })
})

// ── 27 R5.6: what Save sends ────────────────────────────────────────────

const PUT = '/api/profiles/server/default'

function saveButton(main: HTMLElement): HTMLElement {
  return within(main).getByRole('button', { name: en('save-button') })
}

/** The save bar's status line (the one status after the section's h2). */
function status(main: HTMLElement): HTMLElement {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('server-title'),
  })
  const all = within(main)
    .getAllByRole('status')
    .filter(
      (s) =>
        before(h2, s) &&
        s.closest('[role="group"]')?.getAttribute('aria-label') !==
          en('cards-controls-label') &&
        s.closest('fieldset')?.querySelector('legend')?.textContent?.trim() !==
          en('server-devices'),
    )
  expect(all, 'one status line after the h2').toHaveLength(1)
  return all[0]!
}

/** The text of every `role="alert"` on the page. */
function alerts(main: HTMLElement): string[] {
  return within(main)
    .queryAllByRole('alert')
    .map((a) => a.textContent ?? '')
}

/** The `values` of the n-th recorded PUT of the profile. */
function sentValues(
  bff: ReturnType<typeof fakeBff>,
  n = 1,
): Record<string, unknown> {
  const calls = bff.to('PUT', PUT)
  expect(calls.length, `the page sent ${n} saves`).toBeGreaterThanOrEqual(n)
  return (calls[n - 1]!.body as { values: Record<string, unknown> })
    .values as Record<string, unknown>
}

/** Clicks Save and waits for the PUT to land. */
async function save(
  main: HTMLElement,
  bff: ReturnType<typeof fakeBff>,
): Promise<void> {
  fireEvent.click(saveButton(main))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
}

test('27 R5.6a: Every GPU clicked from Devices CUDA0 sends Devices null', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
  })
  fireEvent.click(
    within(devicesFieldset(main)).getByRole('radio', {
      name: en('server-devices-all'),
    }),
  )
  await save(main, bff)
  expect(sentValues(bff).Devices, 'Every GPU leaves the key out').toBeNull()
})

test("27 R5.6b: No GPU clicked sends Devices 'none'", async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc()),
    devices: DEVICES,
  })
  fireEvent.click(
    within(devicesFieldset(main)).getByRole('radio', {
      name: en('server-devices-none'),
    }),
  )
  await save(main, bff)
  expect(sentValues(bff).Devices, 'No GPU').toBe('none')
})

test('27 R5.6c: Only these GPUs with Vulkan0 then CUDA0 checked sends the ids in probe order', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc()),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  fireEvent.click(
    within(fieldset).getByRole('radio', {
      name: en('server-devices-some'),
    }),
  )
  fireEvent.click(
    await within(fieldset).findByRole('checkbox', { name: VULKAN }),
  )
  fireEvent.click(await within(fieldset).findByRole('checkbox', { name: CUDA }))
  await save(main, bff)
  expect(sentValues(bff).Devices, 'checked Vulkan0 then CUDA0').toBe(
    'CUDA0,Vulkan0',
  )
})

test('27 R5.6d: a saved list whose set is unchanged is sent exactly as saved', async () => {
  const { bff, main } = await loaded({
    serverProfile: () =>
      reply(
        200,
        serverProfileDoc({
          Devices: 'ROCm0,CUDA0',
          OpencodeBaseUrl: 'http://127.0.0.1:8580/v1',
        }),
      ),
    devices: DEVICES,
  })
  await within(devicesFieldset(main)).findByRole('checkbox', { name: CUDA })
  const url = within(main).getByRole('textbox', {
    name: en('server-base-url'),
  })
  fireEvent.change(url, { target: { value: 'http://127.0.0.1:7777' } })
  await save(main, bff)
  const values = sentValues(bff)
  expect(values.Devices, 'the saved order, unchanged').toBe('ROCm0,CUDA0')
  expect(values.OpencodeBaseUrl, 'the edit that carried the save').toBe(
    'http://127.0.0.1:7777',
  )
})

// ── 27 R5.7: dirty ──────────────────────────────────────────────────────

test('27 R5.7: unchecking and rechecking a GPU, or switching radios and back, leaves the page clean', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  const cuda = await within(fieldset).findByRole('checkbox', { name: CUDA })
  fireEvent.click(cuda)
  fireEvent.click(cuda)
  await waitFor(() =>
    expect(status(main).textContent, 'unchecked then rechecked').not.toBe(
      en('save-unsaved'),
    ),
  )
  expect(
    within(main).queryByText(en('save-unsaved')),
    'the bar says no edits',
  ).toBeNull()

  fireEvent.click(
    within(fieldset).getByRole('radio', { name: en('server-devices-all') }),
  )
  fireEvent.click(
    within(fieldset).getByRole('radio', { name: en('server-devices-some') }),
  )
  await waitFor(() =>
    expect(status(main).textContent, 'Every GPU then Only these').not.toBe(
      en('save-unsaved'),
    ),
  )
  expect(
    within(main).queryByText(en('save-unsaved')),
    'the bar says no edits after the round trip',
  ).toBeNull()
})

// ── 27 R5.8: the page check ─────────────────────────────────────────────

test('27 R5.8: Save with only these GPUs and none checked marks and focuses the first box and sends nothing', async () => {
  const { bff, main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  const cuda = await within(fieldset).findByRole('checkbox', { name: CUDA })
  fireEvent.click(cuda)
  fireEvent.click(saveButton(main))
  const error = await within(resourcesBody(main)).findByText(
    en('field-error-devices-pick'),
  )
  expect(
    fieldset.contains(error) || before(fieldset, error),
    'the pick error under the fieldset',
  ).toBe(true)
  expect(alerts(main), 'the bar alert').toContain(en('save-invalid'))
  expect(bff.to('PUT', PUT), 'nothing sent').toHaveLength(0)
  await waitFor(() =>
    expect(
      document.activeElement,
      'the focus lands on the first checkbox',
    ).toBe(within(fieldset).getByRole('checkbox', { name: CUDA })),
  )
})

// ── 27 R5.9: refusals ───────────────────────────────────────────────────

test('27 R5.9: a 422 device-bad-name marks the fieldset with its text and focuses the checked radio', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
    serverProfileSave: () =>
      reply(422, {
        key: 'device-bad-name',
        args: ['Devices', 'X'],
        field: 'Devices',
      }),
  })
  const fieldset = devicesFieldset(main)
  fireEvent.click(await within(fieldset).findByRole('checkbox', { name: ROCM }))
  fireEvent.click(saveButton(main))
  const text = en('api-device-bad-name', 'Devices', 'X')
  const shown = await within(resourcesBody(main)).findByText(text)
  expect(
    fieldset.contains(shown) || before(fieldset, shown),
    'the fieldset carries the refusal',
  ).toBe(true)
  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  expect(some.checked, 'Only these GPUs is the checked radio').toBe(true)
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the checked radio').toBe(some),
  )
})

// ── 27 R5.10: the keyboard path of the radios and the list ───────────────

test('27 R5.10a: with Only these GPUs checked the stops are the checked radio, then each checkbox in list order; a click toggles a box', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  const cuda = (await within(fieldset).findByRole('checkbox', {
    name: CUDA,
  })) as HTMLInputElement
  const rocm = within(fieldset).getByRole('checkbox', {
    name: ROCM,
  }) as HTMLInputElement
  const vulkan = within(fieldset).getByRole('checkbox', {
    name: VULKAN,
  }) as HTMLInputElement
  const names = new Map<Element, string>([
    [some, 'Only these GPUs'],
    [cuda, 'CUDA0'],
    [rocm, 'ROCm0'],
    [vulkan, 'Vulkan0'],
  ])
  // jsdom moves no focus on Tab: the stops are read from the DOM order of the
  // controls a Tab can reach (no tabindex -1, not disabled).
  const stops = [
    ...fieldset.querySelectorAll<HTMLInputElement>('input'),
  ].filter((el) => el.getAttribute('tabindex') !== '-1' && !el.disabled)
  expect(
    stops.map((el) => names.get(el) ?? el.outerHTML),
    'the stops, in order',
  ).toEqual(['Only these GPUs', 'CUDA0', 'ROCm0', 'Vulkan0'])
  expect(cuda.checked, 'CUDA0 starts checked').toBe(true)
  fireEvent.click(cuda)
  expect(cuda.checked, 'a click unchecks CUDA0').toBe(false)
})

test('27 R5.10b: ArrowDown on the checked Every GPU radio checks Only these GPUs and keeps the focus on it', async () => {
  const { main } = await loaded({ devices: DEVICES })
  const fieldset = devicesFieldset(main)
  const all = within(fieldset).getByRole('radio', {
    name: en('server-devices-all'),
  }) as HTMLInputElement
  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  expect(all.checked, 'Every GPU starts checked').toBe(true)
  all.focus()
  fireEvent.keyDown(all, { key: 'ArrowDown' })
  await waitFor(() =>
    expect(some.checked, 'Only these GPUs is checked').toBe(true),
  )
  expect(all.checked, 'Every GPU is unchecked').toBe(false)
  expect(
    document.activeElement,
    'the focus is on the radio that is checked',
  ).toBe(some)
})

// ── 27 R5.5: the session rule of the devices read ───────────────────────

test('27 R5.5d: a 401 on the devices read follows the page session rule: the sign-in form in place of the page, the session ended', async () => {
  startAt(HASH)
  const bff = fakeBff({
    devices: () => reply(401, { key: 'session-required', args: [] }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('textbox', { name: en('signin-username') })
  expect(
    within(main).queryByRole('heading', {
      level: 3,
      name: en('server-network'),
    }),
    'the form is gone',
  ).toBeNull()
  expect(window.location.hash, 'the route stays').toBe(HASH)
  expect(
    within(main).getByText(en('signin-session-ended')),
    'the notice says the session ended',
  ).toBeTruthy()
  expect(within(main).queryByText(en('server-devices-failed'))).toBeNull()
  expect(bff.to('GET', '/api/node/devices'), 'read once').toHaveLength(1)
})

test('27 R5.5e: a 403 session-not-administrator on the devices read signs the app out with session-revoked as an alert above the sign-in fields', async () => {
  startAt(HASH)
  fakeBff({
    devices: () => reply(403, { key: 'session-not-administrator', args: [] }),
  })
  render(<App />)
  const main = screen.getByRole('main')
  const username = await within(main).findByRole('textbox', {
    name: en('signin-username'),
  })
  const note = within(main).getByText(en('session-revoked'))
  expect(note.getAttribute('role'), 'the paragraph is an alert').toBe('alert')
  expect(before(note, username), 'above the sign-in fields').toBe(true)
  expect(window.location.hash, 'the route stays').toBe(HASH)
  expect(
    within(main).queryByText(en('server-devices-failed')),
    'no read-again failure in place of the sign-in',
  ).toBeNull()
})

// ── 27 R5.10c: one status region for the devices read ───────────────────

/** The status region that holds the devices line while its read runs. */
function devicesRegion(main: HTMLElement): HTMLElement | undefined {
  const loading = en('server-devices-loading')
  return within(main)
    .queryAllByRole('status')
    .find((s) => s.textContent === loading)
}

test('27 R5.10c: one status region holds the loading text while the read is held, and its text changes on release, the same node', async () => {
  const devices = held()
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: devices.answer,
  })
  const region = devicesRegion(main)
  expect(region, 'the loading region').toBeDefined()
  devices.resolve(reply(200, DEVICES))
  await within(main).findByRole('checkbox', { name: CUDA })
  expect(region!.isConnected, 'the same node is still on the page').toBe(true)
  expect(within(main).queryAllByRole('status'), 'the same node').toContain(
    region,
  )
  expect(region!.textContent, 'its text changed').not.toBe(
    en('server-devices-loading'),
  )
})

test('27 R5.10c: on a 503 the same status region holds server-devices-failed', async () => {
  const devices = held()
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: devices.answer,
  })
  const region = devicesRegion(main)
  expect(region, 'the loading region').toBeDefined()
  devices.resolve(reply(503, { key: 'client-unavailable', args: [] }))
  await waitFor(() =>
    expect(region!.textContent, 'the failure text in that node').toBe(
      en('server-devices-failed'),
    ),
  )
  expect(region!.isConnected, 'the same node').toBe(true)
})

// ── 27 R5.5: Read again ─────────────────────────────────────────────────

test('27 R5.5f: a Read again that succeeds moves the focus to the checked radio', async () => {
  let reads = 0
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: () =>
      ++reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, DEVICES),
  })
  await within(main).findByText(en('server-devices-failed'))
  const again = within(main).getByRole('button', { name: en('read-again') })
  again.focus()
  fireEvent.click(again)
  await within(devicesFieldset(main)).findByRole('checkbox', { name: CUDA })
  const some = within(devicesFieldset(main)).getByRole('radio', {
    name: en('server-devices-some'),
  })
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the checked radio').toBe(some),
  )
})

/** A page whose devices read answered 503, its Read again held on the next read. */
async function failedRead() {
  const second = held()
  let reads = 0
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : second.answer()
    },
  })
  await within(main).findByText(en('server-devices-failed'))
  const again = within(main).getByRole('button', {
    name: en('read-again'),
  }) as HTMLButtonElement
  return { main, again, second, reads: () => reads }
}

test('27 R5.5g: while its read runs Read again is aria-disabled and keeps the focus; a double click sends one read', async () => {
  const { again, second, reads } = await failedRead()
  again.focus()
  fireEvent.click(again)
  fireEvent.click(again)
  expect(
    again.getAttribute('aria-disabled'),
    'aria-disabled while the read runs',
  ).toBe('true')
  expect(document.activeElement, 'the focus stays on Read again').toBe(again)
  await waitFor(() => expect(reads(), 'the second read').toBe(2))
  await flushTasks()
  expect(reads(), 'one more read, not two').toBe(2)
  second.resolve(reply(200, DEVICES))
})

// ── 27 R5.10e: the arrival line is the status node's text ───────────────

const PROBED_AT = new Date('2026-11-20T09:14:03Z').toLocaleString(undefined, {
  dateStyle: 'medium',
  timeStyle: 'short',
})

test.each([
  [
    'a probe with rows',
    { probedAt: '2026-11-20T09:14:03Z', devices: DEVICES.devices },
    en('node-gpus-probed', PROBED_AT),
  ],
  [
    'a probe with no GPU',
    { probedAt: '2026-11-20T09:14:03Z', devices: [] },
    en('node-gpu-memory-none'),
  ],
  [
    'a probe that never answered',
    { probedAt: null, devices: [] },
    en('model-profile-gpu-no-probe'),
  ],
])(
  '27 R5.10e: after a read answering %s, the same status node holds its arrival line',
  async (_what, probe, text) => {
    const devices = held()
    const { main } = await loaded({
      serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
      devices: devices.answer,
    })
    const region = devicesRegion(main)
    expect(region, 'the loading region').toBeDefined()
    devices.resolve(reply(200, probe))
    await waitFor(() =>
      expect(region!.textContent, 'the arrival line').toBe(text),
    )
    expect(region!.isConnected, 'the same node is still on the page').toBe(true)
  },
)

// ── 27 R5.10f: focus moved during a held Read again stays put ───────────

test.each([
  [
    'a success',
    () => reply(200, DEVICES),
    async (main: HTMLElement) =>
      within(devicesFieldset(main)).findByRole('checkbox', { name: CUDA }),
  ],
  [
    'a 503',
    () => reply(503, { key: 'client-unavailable', args: [] }),
    async (_main: HTMLElement, again: HTMLElement) =>
      waitFor(() =>
        expect(again.getAttribute('aria-disabled')).not.toBe('true'),
      ),
  ],
])(
  '27 R5.10f: focus moved to Save changes during a held Read again stays there when the read answers (%s)',
  async (_what, answer, settle) => {
    const { main, again, second } = await failedRead()
    fireEvent.click(again)
    expect(
      again.getAttribute('aria-disabled'),
      'aria-disabled while the read is held',
    ).toBe('true')
    const save = saveButton(main)
    save.focus()
    second.resolve(answer())
    await settle(main, again)
    expect(document.activeElement, 'the focus stays on Save changes').toBe(save)
  },
)

// ── 27 R5.4b: the saved ids while the read is held ──────────────────────

test('27 R5.4b: while the read is held a saved id is labelled with the id alone; after a probe that lacks it, the missing label', async () => {
  const devices = held()
  const { main } = await loaded({
    serverProfile: () =>
      reply(200, serverProfileDoc({ Devices: 'ROCm0,CUDA0' })),
    devices: devices.answer,
  })
  const fieldset = devicesFieldset(main)
  expect(
    within(fieldset).getByRole('checkbox', { name: 'ROCm0' }),
    'ROCm0 is labelled by its id alone while held',
  ).toBeTruthy()
  expect(
    within(fieldset).getByRole('checkbox', { name: 'CUDA0' }),
    'CUDA0 is labelled by its id alone while held',
  ).toBeTruthy()
  const lacking = {
    probedAt: DEVICES.probedAt,
    devices: (DEVICES.devices ?? []).filter((d) => d.id !== 'ROCm0'),
  }
  devices.resolve(reply(200, lacking))
  await within(fieldset).findByRole('checkbox', { name: missing('ROCm0') })
  expect(
    within(fieldset).queryByRole('checkbox', { name: 'ROCm0' }),
    'the id alone is gone once the probe lacks it',
  ).toBeNull()
})

// ── 27 R5.6e: a missing id that is unchecked is dropped ─────────────────

test('27 R5.6e: a missing id unchecked, then Save, is dropped from the sent Devices', async () => {
  const { bff, main } = await loaded({
    serverProfile: () =>
      reply(200, serverProfileDoc({ Devices: 'CUDA0,Gone0' })),
    devices: DEVICES,
  })
  const gone = await within(devicesFieldset(main)).findByRole('checkbox', {
    name: missing('Gone0'),
  })
  fireEvent.click(gone)
  await save(main, bff)
  expect(sentValues(bff).Devices, 'Gone0 is dropped').toBe('CUDA0')
})

// ── 27 R5.10d: ArrowUp wraps ────────────────────────────────────────────

test('27 R5.10d: ArrowUp on the first radio wraps to No GPU and checks it, with the focus on it', async () => {
  const { main } = await loaded({ devices: DEVICES })
  const fieldset = devicesFieldset(main)
  const all = within(fieldset).getByRole('radio', {
    name: en('server-devices-all'),
  }) as HTMLInputElement
  const none = within(fieldset).getByRole('radio', {
    name: en('server-devices-none'),
  }) as HTMLInputElement
  expect(all.checked, 'Every GPU starts checked').toBe(true)
  all.focus()
  fireEvent.keyDown(all, { key: 'ArrowUp' })
  await waitFor(() => expect(none.checked, 'No GPU is checked').toBe(true))
  expect(document.activeElement, 'the focus on No GPU').toBe(none)
})

// ── 27 R5.9b: a comment-markers refusal marks the fieldset ──────────────

test('27 R5.9b: a 422 comment-markers with field Devices marks the fieldset with its text and focuses the checked radio', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
    serverProfileSave: () =>
      reply(422, {
        key: 'comment-markers',
        args: ['Devices'],
        field: 'Devices',
      }),
  })
  const fieldset = devicesFieldset(main)
  fireEvent.click(await within(fieldset).findByRole('checkbox', { name: ROCM }))
  fireEvent.click(saveButton(main))
  const shown = await within(resourcesBody(main)).findByText(
    en('api-comment-markers', 'Devices'),
  )
  expect(
    fieldset.contains(shown) || before(fieldset, shown),
    'the fieldset carries the refusal',
  ).toBe(true)
  const some = within(fieldset).getByRole('radio', {
    name: en('server-devices-some'),
  }) as HTMLInputElement
  expect(some.checked, 'Only these GPUs is the checked radio').toBe(true)
  await waitFor(() =>
    expect(document.activeElement, 'the focus on the checked radio').toBe(some),
  )
})

// ── 27 R5.10g: the fieldset's description names its status node ─────────

test('27 R5.10g: the GPUs fieldset is described by its hint and the status node, while loading, after the read, and with the pick error', async () => {
  const devices = held()
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: devices.answer,
  })
  const fieldset = devicesFieldset(main)
  const region = devicesRegion(main)
  expect(region, 'the loading region').toBeDefined()
  expect(region!.id, 'the status node has an id').not.toBe('')
  const hint = within(fieldset).getByText(en('server-devices-hint'))
  const described = () =>
    (fieldset.getAttribute('aria-describedby') ?? '').split(/\s+/)
  expect(described(), 'loading: the hint').toContain(hint.id)
  expect(described(), 'loading: the status node').toContain(region!.id)

  devices.resolve(reply(200, DEVICES))
  const cuda = await within(fieldset).findByRole('checkbox', { name: CUDA })
  expect(described(), 'after the read: the hint').toContain(hint.id)
  expect(described(), 'after the read: the status node').toContain(region!.id)

  fireEvent.click(cuda)
  fireEvent.click(saveButton(main))
  const error = await within(resourcesBody(main)).findByText(
    en('field-error-devices-pick'),
  )
  expect(described(), 'the pick error: the hint').toContain(hint.id)
  expect(described(), 'the pick error: the status node').toContain(region!.id)
  expect(described(), 'the pick error: the error').toContain(error.id)
})

// ── 27 R5.8b: the pick error marks the control that holds it ────────────

test('27 R5.8b: with the pick error every GPU checkbox is aria-invalid and described by the error; checking one clears it on all', async () => {
  const { main } = await loaded({
    serverProfile: () => reply(200, serverProfileDoc({ Devices: 'CUDA0' })),
    devices: DEVICES,
  })
  const fieldset = devicesFieldset(main)
  fireEvent.click(await within(fieldset).findByRole('checkbox', { name: CUDA }))
  fireEvent.click(saveButton(main))
  const error = await within(resourcesBody(main)).findByText(
    en('field-error-devices-pick'),
  )
  const boxes = [CUDA, ROCM, VULKAN].map(
    (name) =>
      within(fieldset).getByRole('checkbox', { name }) as HTMLInputElement,
  )
  expect(
    fieldset.hasAttribute('aria-invalid'),
    'the fieldset carries no aria-invalid',
  ).toBe(false)
  for (const box of boxes) {
    expect(box.getAttribute('aria-invalid'), 'each GPU is marked').toBe('true')
    expect(
      box.getAttribute('aria-describedby')?.split(/\s+/),
      'each GPU is described by the error',
    ).toContain(error.id)
  }
  fireEvent.click(boxes[1]!)
  await waitFor(() =>
    expect(
      within(resourcesBody(main)).queryByText(en('field-error-devices-pick')),
      'the error clears',
    ).toBeNull(),
  )
  for (const box of boxes) {
    expect(box.getAttribute('aria-invalid'), 'the mark clears on all').not.toBe(
      'true',
    )
  }
})

// ── 32 L1.1 and L1.3: the Devices legend holds its label in a span ──────

test('32 L1.1: the Devices legend holds one span.field-label with the words and carries no class of its own', async () => {
  const { main } = await loaded({ devices: DEVICES })
  const legend = devicesFieldset(main).querySelector(':scope > legend')
  expect(legend, 'the fieldset has its legend').not.toBeNull()
  expect(legend!.getAttribute('class'), 'the legend has no class').toBeNull()
  expect(
    legend!.querySelector(':scope > span.field-label')?.textContent?.trim(),
    'the span.field-label inside the legend holds the words',
  ).toContain(en('server-devices'))
})

test('32 L1.3: the Devices fieldset is named by aria-labelledby, which points at its label span', async () => {
  const { main } = await loaded({ devices: DEVICES })
  const id = devicesFieldset(main).getAttribute('aria-labelledby')
  expect(id, 'the fieldset names itself by aria-labelledby').not.toBeNull()
  const label = document.getElementById(id!)
  expect(label?.closest('legend'), 'the words sit in the legend').not.toBeNull()
  expect(label?.textContent?.trim(), 'the words').toBe(en('server-devices'))
})
