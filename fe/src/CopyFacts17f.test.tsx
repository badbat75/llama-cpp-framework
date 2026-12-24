// fe/src/CopyFacts17f.test.tsx
// Slice 17 U17f (fe/briefs/17-ux-pass.md, section U17f, criteria 17 U17f.1 to
// 17 U17f.7): one secondary button, Copy this page, on About (#/about) and on
// Node info (#/node). It writes the page's facts as plain text, one line per
// fact, and says so in a status line; where the clipboard is missing or refuses,
// the facts are selected and the page says how to go on.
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
import strings from './strings/en_US.json'
import {
  DEVICES,
  fakeBff,
  findText,
  HF_ACCOUNT,
  held,
  METRICS,
  navigate,
  NODE,
  reply,
  startAt,
  VERSION_HOST,
  type BffOptions,
  type NodeGpu,
} from './test/bff.ts'

// The page is reached by a navigation, as a visitor reaches it.
beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

const COPY = 'Copy this page'
const COPIED = 'Copied.'
const SELECTED = 'Not copied: the text is selected, copy it from there.'

/** The clipboard of the browser, as a page sees it in a secure context. */
function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
}

/** The app at `#/about`, its read answered by `over` (the host and the OS by default). */
async function openAbout(over: BffOptions = {}) {
  fakeBff({ version: VERSION_HOST, node: NODE, ...over })
  render(<App />)
  navigate('#/about')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: 'About' })
  return { main }
}

/** The app at `#/node`, its reads answered by `over` (the node and the probe by default); it returns at the h1, so a read still open is seen too. */
async function openNode(over: BffOptions = {}) {
  // Brief 70: the Usage section's GPU part shows the probe when no card of the
  // sample has a reading (MT.7), the case this file's copy pins.
  fakeBff({
    version: VERSION_HOST,
    node: NODE,
    devices: DEVICES,
    metrics: {
      ...METRICS,
      gpus: (NODE.gpus ?? []).map((g) => ({
        pci: g.pci,
        reason: 'memory-no-source',
      })),
    },
    ...over,
  })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: NODE.name })
  return { main }
}

/** The Copy this page button of the page, or null. */
function copyButton(main: HTMLElement): HTMLElement | null {
  return within(main).queryByRole('button', { name: COPY })
}

/** The Copy this page button once it is pressable: PageCopy marks itself
 * mounted in an effect after the commit that adds the button, and an answer
 * that lands before the effect ran is dropped, so the effects are flushed
 * before any press (a press under load could land first and no Copied. came). */
async function copyReady(main: HTMLElement): Promise<HTMLElement> {
  const button = await within(main).findByRole('button', { name: COPY })
  await act(async () => {})
  return button
}

/** The status line of the copy button (17 U17f.8: the page's actions sit in one
 * div, and the copy's status line is the div's next sibling, outside it). */
function statusOf(button: HTMLElement): HTMLElement | null {
  return button.parentElement!.nextElementSibling as HTMLElement | null
}

/** The text of the page as the copy writes it, one line per fact, joined by
 * a newline. Each expected line is literal: the fixture's values and the
 * English of the brief. */
const ABOUT_TEXT = [
  'About',
  'Private AI Framework: 2.99.1',
  'Operating system: Ubuntu 26.04',
  'License: GNU AGPL v3 or later',
  'Source code: github.com/badbat75/private-ai-framework',
].join('\n')

/** The node page's copied text (its first line is the host name, 34 NL.6) for the two times the page shows (`Read at` and the probe's `Measured by`, 52.7),
 * which depend on the local time zone, so they are read from the page's time
 * elements. */
function nodeText(readAt: string, updated: string, asOf: string): string {
  return [
    'gpu-box',
    `Read at ${readAt}`,
    'Host name: gpu-box',
    'Operating system: Ubuntu 26.04',
    'Kernel: 7.0.0-43-generic',
    'Private AI Framework: 2.99.1',
    // 64 LO.6: the Gateway row is the last host row, after the framework line.
    'Gateway: Stopped',
    // Brief 70 (MT.3, MT.13): the Usage section follows the host list; the
    // switch row and the meters are left out of the copy. Brief 79 (NM.6,
    // NM.11): every memory bar reads used of total, and the GPUs section
    // follows Usage now (NM.1); in probe mode the blocks hold no Memory row
    // (NM.5).
    // 130 NC130.15, .27: System; each tile is its label and its figure.
    // 138 SP138.5: the live row's Updated line, then Speeds, then System; the
    // switch and the section's note are left out (SP138.15).
    `Updated at ${updated}`,
    'Speeds',
    'System',
    'CPU load',
    '25 % busy',
    'System memory (RAM)',
    '21000 MiB used of 65536 MiB',
    `Measured by the engine's probe at ${asOf}: not a live reading.`,
    'CUDA0: NVIDIA GeForce RTX 5080',
    '1104 MiB used of 16304 MiB',
    'ROCm0: AMD Radeon AI PRO R9700',
    '204 MiB used of 32624 MiB',
    'Vulkan0: Intel Arc Graphics',
    '229 MiB used of 8129 MiB',
    'GPUs',
    'GPU 1: AMD Radeon AI PRO R9700',
    'Use',
    'Not measured yet.',
    'Vendor: AMD',
    'PCI address: 0000:03:00.0',
    'Driver: amdgpu 7.1.9.31600000',
    'Vulkan driver: radv Mesa 25.2.0',
    'GPU 2: NVIDIA GeForce RTX 5090',
    'Use',
    'Not measured yet.',
    'Vendor: NVIDIA',
    'PCI address: 0000:0a:00.0',
    'Driver: nvidia 580.95.05',
    'Vulkan driver: NVIDIA 580.95.05',
    'GPU 3: Intel Arc B580',
    'Use',
    'Not measured yet.',
    'Vendor: Intel',
    'PCI address: 0000:0f:00.0',
    "Driver: xe (part of the kernel, so its version is the kernel's)",
    'Vulkan driver: Not seen by Vulkan',
    'Engines',
    'llama.cpp',
    'Version: 1:1.0.0+pai2',
    'CUDA: 13.5.0+nccl.2.32.3',
    'ROCm/HIP: 10.1.0',
    'Vulkan: 1.4.363.1',
  ].join('\n')
}

// ── 17 U17f.1: the keys ─────────────────────────────────────────────────────

test('17 U17f.1: en_US.json has the three keys of the copy, with the English of the brief', () => {
  const s = strings as Record<string, string>
  expect(s['page-copy'], 'the button').toBe('Copy this page')
  expect(s['page-copied'], 'the status after a copy').toBe('Copied.')
  expect(s['page-copy-selected'], 'the status when the clipboard refuses').toBe(
    'Not copied: the text is selected, copy it from there.',
  )
})

// ── 17 U17f.2: when the button is there ─────────────────────────────────────

test('17 U17f.2: About shows the button once the read answered, after the list, with a decorative copy icon and its status line empty', async () => {
  const { main } = await openAbout()
  const button = await copyReady(main)
  const list = main.querySelector('dl')!
  expect(
    list.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the button follows the list',
  ).toBeTruthy()
  const icon = button.querySelector('svg.icon')
  expect(icon, 'an icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden'), 'a decorative one').toBe('true')
  expect(statusOf(button)?.getAttribute('role'), 'a status line follows').toBe(
    'status',
  )
  expect(statusOf(button)?.textContent, 'empty until a copy').toBe('')
})

test('17 U17f.2: Node info shows the button after Read again, before its status line, once the read answered', async () => {
  const { main } = await openNode()
  const again = within(main).getByRole('button', { name: 'Read again' })
  const button = await copyReady(main)
  expect(
    again.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the button follows Read again',
  ).toBeTruthy()
  expect(statusOf(button)?.getAttribute('role'), 'its status line').toBe(
    'status',
  )
  expect(statusOf(button)?.textContent).toBe('')
})

test('17 U17f.2: no button while About reads, nor when its read fails', async () => {
  const pending = held()
  const { main } = await openAbout({ version: pending.answer })
  await within(main).findByText('Loading the versions…')
  expect(copyButton(main), 'not while loading').toBeNull()
  pending.resolve(reply(200, VERSION_HOST))
  await copyReady(main)

  cleanup()
  const { main: failed } = await openAbout({
    version: reply(500, 'a manager detail'),
  })
  await within(failed).findByText('The versions could not be read.')
  expect(copyButton(failed), 'not on about-failed').toBeNull()
})

test('17 U17f.2: no button while Node info reads, nor when its read fails', async () => {
  const pending = held()
  const { main } = await openNode({ node: pending.answer })
  await within(main).findByText("Loading the node's information…")
  expect(copyButton(main), 'not while loading').toBeNull()
  pending.resolve(reply(200, NODE))
  await copyReady(main)

  cleanup()
  const { main: failed } = await openNode({
    node: reply(500, 'a manager detail'),
  })
  await within(failed).findByText("The node's information could not be read.")
  expect(copyButton(failed), 'not on node-failed').toBeNull()
})

// ── 17 U17f.3: About copies its lines ───────────────────────────────────────

test('17 U17f.3: About: one writeText with the lines of the page, from About to the source link, joined by a newline', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  stubClipboard(writeText)
  const { main } = await openAbout()
  const button = await copyReady(main)
  fireEvent.click(button)
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  expect(writeText.mock.calls[0]).toEqual([ABOUT_TEXT])
})

// ── 17 U17f.4: Node info copies its lines ───────────────────────────────────

test('17 U17f.4 (amended by 64 LO.6, 79 NM.1, NM.6, NM.11): Node info: one writeText with the host list, the Usage in the used words, the GPUs after it and the engines last, a missing fact as its muted word', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  stubClipboard(writeText)
  const { main } = await openNode()
  const button = await copyReady(main)
  const [readAt, updated, asOf] = Array.from(
    main.querySelectorAll('time'),
    (el) => el.textContent ?? '',
  )
  expect(readAt, 'the Read at time is on the page').toBeTruthy()
  expect(updated, 'the Updated time is on the page').toBeTruthy()
  expect(asOf, 'the probe time is on the page').toBeTruthy()
  fireEvent.click(button)
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  expect(writeText.mock.calls[0]).toEqual([nodeText(readAt!, updated!, asOf!)])
})

// 64 LO.6 (added to 17f's copy pins): a node without a gateway copies the row
// as the page shows it, the muted word after the framework line.
test('64 LO.6: Copy this page writes Gateway: Not installed after the framework line on a node with no gateway', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  stubClipboard(writeText)
  // The shell's nav read is the fake's first gateway read: wait for it before
  // navigating, so the page's read is the one that answers `gatewayEnabled`.
  const bff = fakeBff({
    version: VERSION_HOST,
    node: NODE,
    devices: DEVICES,
    gatewayEnabled: () =>
      reply(200, { installed: false, enabled: false, state: 'inactive' }),
  })
  render(<App />)
  await waitFor(() =>
    expect(bff.to('GET', '/api/gateway/enabled'), 'the nav read').toHaveLength(
      1,
    ),
  )
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: NODE.name })
  const button = await copyReady(main)
  fireEvent.click(button)
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  const lines = writeText.mock.calls[0]![0].split('\n')
  const at = lines.indexOf('Private AI Framework: 2.99.1')
  expect(at, 'the framework line is in the copy').toBeGreaterThanOrEqual(0)
  expect(lines[at + 1], 'the Gateway row follows it').toBe(
    'Gateway: Not installed',
  )
})

// ── 33 E1.8: the Hugging Face section is left out of the copy ──────────────

test("33 E1.8 (amended by 64 LO.6): Copy this page leaves the Hugging Face section out, with an account connected: the copy is the page's facts and nothing of the account", async () => {
  const writeText = vi.fn(() => Promise.resolve())
  stubClipboard(writeText)
  const { main } = await openNode({
    hfAccount: reply(200, {
      ...HF_ACCOUNT,
      configured: true,
      connected: true,
      account: 'alice',
      expiresAt: 1800000000,
      state: 'ok',
    }),
  })
  // The section has read its account: its name is on the page, so the copy
  // would carry it if the section were not left out.
  await findText(main, 'Connected as alice.')
  const button = await copyReady(main)
  const [readAt, updated, asOf] = Array.from(
    main.querySelectorAll('time'),
    (el) => el.textContent ?? '',
  )
  fireEvent.click(button)
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  expect(writeText.mock.calls[0]).toEqual([nodeText(readAt!, updated!, asOf!)])
})

test('17 U17f.4: Node info: a fact the reply lacks is copied as its muted word, an unnamed GPU as GPU n', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  stubClipboard(writeText)
  const blank: NodeGpu = {
    pci: null,
    vendor: null,
    name: null,
    driver: null,
    version: null,
    vulkan: null,
  }
  const { main } = await openNode({
    node: reply(200, { ...NODE, os: null, vulkan: 'failed', gpus: [blank] }),
  })
  fireEvent.click(await copyReady(main))
  await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1))
  const lines = writeText.mock.calls[0]![0].split('\n')
  for (const line of [
    'Operating system: Unknown',
    'Kernel: Unknown',
    'GPU 1',
    'Vendor: Unknown',
    'PCI address: Unknown',
    'Driver: No driver in use',
    'Vulkan driver: Could not be read',
  ]) {
    expect(lines, `the line ${line}`).toContain(line)
  }
  expect(
    lines.some((line) => line.startsWith('Operating system: Ubuntu')),
    'no OS name is invented',
  ).toBe(false)
})

// ── 17 U17f.5: the status after a copy ──────────────────────────────────────

test('17 U17f.5: after a copy the status reads Copied., the focus stays on the button, and a second press empties the status first', async () => {
  let release: () => void = () => {}
  const second = new Promise<void>((resolve) => {
    release = resolve
  })
  let calls = 0
  const writeText = vi.fn<(text: string) => Promise<void>>(() => {
    calls += 1
    return calls === 1 ? Promise.resolve() : second
  })
  stubClipboard(writeText)
  const { main } = await openAbout()
  const button = await copyReady(main)
  button.focus()
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(button)?.textContent).toBe(COPIED))
  expect(document.activeElement, 'the focus on the button').toBe(button)

  fireEvent.click(button)
  await waitFor(() =>
    expect(
      statusOf(button)?.textContent,
      'the status empties before the second copy lands',
    ).toBe(''),
  )
  release()
  await waitFor(() => expect(statusOf(button)?.textContent).toBe(COPIED))
  expect(writeText).toHaveBeenCalledTimes(2)
})

// ── 17 U17f.6: no clipboard, or a refusal ───────────────────────────────────

test('17 U17f.6: no clipboard (plain HTTP): the facts are selected, the status says so, the focus stays on the button', async () => {
  Reflect.deleteProperty(navigator, 'clipboard')
  const { main } = await openAbout()
  const button = await copyReady(main)
  button.focus()
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(button)?.textContent).toBe(SELECTED))
  expect(document.activeElement, 'the focus stays on the button').toBe(button)
  const selected = window.getSelection()?.toString() ?? ''
  expect(selected, 'the selection holds the name of the framework').toContain(
    'Private AI Framework',
  )
  expect(selected, 'and the license').toContain('GNU AGPL v3 or later')
})

test('17 U17f.6: writeText rejecting: the same selection and status on Node info, no Copied.', async () => {
  stubClipboard(() => Promise.reject(new Error('denied')))
  const { main } = await openNode()
  const button = await copyReady(main)
  button.focus()
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(button)?.textContent).toBe(SELECTED))
  expect(document.activeElement, 'the focus stays on the button').toBe(button)
  const selected = window.getSelection()?.toString() ?? ''
  expect(selected, 'the selection holds a GPU name').toContain(
    'NVIDIA GeForce RTX 5090',
  )
  expect(statusOf(button)?.textContent).not.toBe(COPIED)
})

test('17 U17f.6: with no clipboard, a second press empties the status before it sets it again, so the DOM changes and it is said again', async () => {
  Reflect.deleteProperty(navigator, 'clipboard')
  const { main } = await openAbout()
  const button = await copyReady(main)
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(button)?.textContent).toBe(SELECTED))
  const status = statusOf(button)!
  const observer = new MutationObserver(() => {})
  observer.observe(status, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  fireEvent.click(button)
  expect(
    observer.takeRecords().length,
    'the status is written again: it empties, then reads the same line',
  ).toBeGreaterThan(0)
  observer.disconnect()
  expect(statusOf(button)?.textContent).toBe(SELECTED)
})

// ── 17 U17f.8: the page actions ─────────────────────────────────────────────

test('17 U17f.8: About: Copy alone in a div.page-actions, its status line right after the div and outside it', async () => {
  const { main } = await openAbout()
  const button = await copyReady(main)
  const actions = button.parentElement as HTMLElement
  expect(actions.tagName, 'a div').toBe('DIV')
  expect(actions.className, 'the page actions').toBe('page-actions')
  expect(
    Array.from(actions.children).map((el) => el.tagName),
    'the Copy button alone',
  ).toEqual(['BUTTON'])
  const status = actions.nextElementSibling as HTMLElement | null
  expect(status?.getAttribute('role'), 'its status line follows the div').toBe(
    'status',
  )
  expect(actions.contains(status), 'outside the div').toBe(false)
})

test("17 U17f.8: Node info: Read again and Copy in one div.page-actions, Copy's status right after it, then Read again's status", async () => {
  const { main } = await openNode()
  const button = await copyReady(main)
  const actions = button.parentElement as HTMLElement
  expect(actions.className, 'the page actions').toBe('page-actions')
  expect(
    Array.from(actions.children).map((el) => el.textContent?.trim()),
    'Read again, then Copy this page',
  ).toEqual(['Read again', COPY])
  const copyStatus = actions.nextElementSibling as HTMLElement | null
  expect(copyStatus?.getAttribute('role'), 'Copy status first').toBe('status')
  const readStatus = copyStatus?.nextElementSibling as HTMLElement | null
  expect(readStatus?.getAttribute('role'), 'then Read again status').toBe(
    'status',
  )
  expect(actions.contains(copyStatus), 'outside the div').toBe(false)
})

// ── 17 U17f.7: the UX check's states expect the button ──────────────────────

test('17 U17f.7: fe/ux/check.js expects the copy button in the about and node states, and gains no state', () => {
  const src = readFileSync(join(import.meta.dirname, '../ux/check.js'), 'utf8')
  const block = (from: string, to: string) => {
    const start = src.indexOf(from)
    const end = src.indexOf(to, start + from.length)
    expect(start, `the state ${from}`).toBeGreaterThan(-1)
    expect(end, `the state after ${from}`).toBeGreaterThan(start)
    return src.slice(start, end)
  }
  expect(block("name: 'about',", "name: 'node',"), 'about').toContain(
    "S['page-copy']",
  )
  expect(block("name: 'node',", "name: 'node-gpu-memory',"), 'node').toContain(
    "S['page-copy']",
  )
})
