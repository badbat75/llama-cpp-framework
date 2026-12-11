// fe/src/CommandText.test.tsx
// Brief 64, slice LO2b (from the designer's LO2 review): CommandText breaks an
// address after each `:` and `]` with a <wbr>, and nowhere else; the words of
// the command stay one nowrap span.command-word each. "64 LO2b.n" is the
// review's criterion n.
import { render } from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import { CommandText } from './CommandText.tsx'

const TEMPLATE = 'pai node set web-listen {0}'
const IPV6 = '[fd12:3456:789a:1::abcd]:23611'

afterEach(() => {
  document.body.innerHTML = ''
})

function renderCommand(arg: string) {
  const { container } = render(
    <code>
      <CommandText template={TEMPLATE} arg={arg} />
    </code>,
  )
  return container.querySelector('code') as HTMLElement
}

test('64 LO2b.5: an IPv6 address gets a wbr after each of its colons and after its closing bracket: seven here', () => {
  const code = renderCommand(IPV6)
  expect(code.querySelectorAll('wbr').length, 'six colons and a bracket').toBe(
    7,
  )
  for (const wbr of Array.from(code.querySelectorAll('wbr'))) {
    const before = wbr.previousSibling?.textContent ?? ''
    expect(
      before.endsWith(':') || before.endsWith(']'),
      `a wbr after ":" or "]", got "${before}"`,
    ).toBe(true)
  }
  expect(code.textContent, 'a wbr adds no character').toBe(
    `pai node set web-listen ${IPV6}`,
  )
})

test('64 LO2b.6: an IPv4 address gets one wbr, after its colon, and none inside the address dots', () => {
  const code = renderCommand('0.0.0.0:23601')
  const wbrs = Array.from(code.querySelectorAll('wbr'))
  expect(wbrs.length, 'the colon only').toBe(1)
  expect(wbrs[0].previousSibling?.textContent?.endsWith(':')).toBe(true)
})

test('64 LO2b.7: no wbr inside a command word: web-listen keeps its hyphen unbroken and each word is a nowrap span of its own', () => {
  const code = renderCommand(IPV6)
  const words = Array.from(code.querySelectorAll('span.command-word'))
  expect(words.map((w) => w.textContent)).toEqual([
    'pai',
    'node',
    'set',
    'web-listen',
  ])
  for (const w of words) {
    expect(
      w.querySelectorAll('wbr').length,
      `no wbr in "${w.textContent}"`,
    ).toBe(0)
    expect(w.className, 'the one class').toBe('command-word')
  }
})

test('64 LO2b.8 (failure path): an argument with no colon or bracket, a hostname, gets no wbr at all', () => {
  const code = renderCommand('localhost')
  expect(code.querySelectorAll('wbr').length).toBe(0)
  expect(code.textContent).toBe('pai node set web-listen localhost')
})
