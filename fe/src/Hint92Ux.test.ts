// Brief 92, section 4 (fe/briefs/92-disabled-button-hints.md, "UX check"): the
// UX check's states for the tip of the instance page's Remove, read from
// fe/ux/check.js. The check itself (the Playwright runs) is the designer's; these
// pins read its source: each state the brief names exists, carries the key of
// its words literally, and asserts the tip where the brief asks. The test name
// cites the criterion.
//
// The harness verbs the states use (`pointer:` for hover and leave, `keys:` for
// Escape) and the two probes (92.4a's tip clear of text, 92.8's centre line)
// are pinned as well: a verb that passes on a missing target would make the
// states green by themselves, so each verb's miss is a finding, pinned here.

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

describe('92 section 4: the instance Remove tip states', () => {
  test('92.1 (UX): instance-remove-tip is a state that opens the Remove’s tip by focus, with its words, on a removable running instance', () => {
    const block = stateBlock('instance-remove-tip')
    expect(block, 'the state is in STATES').not.toBe('')
    expect(block, 'the stub answers a running removable instance').toMatch(
      /set: 'session=admin&inst=active&removable=1'/,
    )
    expect(block, 'the words are the key’s, read through S[key]').toMatch(
      /S\['instance-remove-stop-first'\]/,
    )
    expect(block, 'focus opens the tip: the Remove, then its hint-tip').toMatch(
      /focus: \{[^}]*then: [`'"]main \.hint-tip:has-text\(/,
    )
  })

  test('92.2 (UX): instance-remove-tip expects no visible line of the reason on the page', () => {
    const block = stateBlock('instance-remove-tip')
    expect(block, 'the reason is no visible p (92.2)').toMatch(
      /main p:visible:has-text\(/,
    )
    expect(block).toMatch(/absent: true/)
  })

  test('92.9 (UX): instance-remove-tip-tap is a state whose click on the Remove opens the tip and no Confirm', () => {
    const block = stateBlock('instance-remove-tip-tap')
    expect(block, 'the state is in STATES').not.toBe('')
    expect(block, 'the tap is a click that waits for the tip').toMatch(
      /open: \{[\s\S]*?then: [`'"]main \.hint-tip/,
    )
    expect(block, 'no Confirm opens: #confirm-cancel is absent').toMatch(
      /selector: '#confirm-cancel',[\s\S]*absent: true/,
    )
    expect(block, 'the words are the key’s').toMatch(
      /S\['instance-remove-stop-first'\]/,
    )
  })

  test('92.1 (UX): instance-remove-tip-hover opens the tip by the pointer (the pointer verb), with the key’s words', () => {
    const block = stateBlock('instance-remove-tip-hover')
    expect(block, 'the state is in STATES').not.toBe('')
    expect(
      block,
      'the pointer enters the Remove and the tip is awaited',
    ).toMatch(/pointer: \{[\s\S]*?then: [`'"]main \.hint-tip:has-text\(/)
    expect(block, 'the words are the key’s, read through S[key]').toMatch(
      /S\['instance-remove-stop-first'\]/,
    )
  })

  test('92.4 (UX): instance-remove-tip-leave opens the tip, then moves the pointer off and awaits it gone', () => {
    const block = stateBlock('instance-remove-tip-leave')
    expect(block, 'the state is in STATES').not.toBe('')
    expect(block, 'the pointer leaves the box: leave is set').toMatch(
      /pointer: \{[\s\S]*?leave: true/,
    )
  })

  test('92.9 and 92.4 (UX): instance-remove-tip-tap closes its tap tip with Escape, and no Confirm is drawn meanwhile', () => {
    const block = stateBlock('instance-remove-tip-tap')
    expect(
      block,
      'Escape is the key step, then the tip is awaited gone',
    ).toMatch(/keys: \{ press: 'Escape'/)
    expect(block, 'the tap clicks a target that looks disabled: force').toMatch(
      /force: true/,
    )
    expect(block, 'no Confirm is drawn while the tip shows').toMatch(
      /none: '#confirm-cancel'/,
    )
  })

  test('92.4a and 92.8 (UX): the instance Remove tip state reads both probes', () => {
    const block = stateBlock('instance-remove-tip')
    expect(block, 'the probes of the tip and the row').toMatch(
      /probe: \['hint-tip-clear', 'run-verbs-centre'\]/,
    )
    expect(checkJs, 'PROBES names both probes').toMatch(
      /'hint-tip-clear': hintTipClear,/,
    )
    expect(checkJs, 'PROBES names the row probe').toMatch(
      /'run-verbs-centre': runVerbsCentre,/,
    )
  })

  test('92.4a (UX): hint-tip-clear finds no shown tip as a finding, never a pass', () => {
    const fn = checkJs.slice(checkJs.indexOf('async function hintTipClear('))
    expect(
      fn.slice(0, fn.indexOf('\n}\n')),
      'no tip shown is a finding',
    ).toMatch(/return \['hint tip: no tip shown/)
  })

  test('92.1 (UX): the pointer and key verbs fail the state on a missing target (no vacuous pass)', () => {
    const ptr = checkJs.slice(checkJs.indexOf('async function pointed('))
    expect(
      ptr.slice(0, ptr.indexOf('\n}\n')),
      'pointer: a miss is a finding',
    ).toMatch(/catch \{\n\s*return \[`pointer:/)
    const key = checkJs.slice(checkJs.indexOf('async function keyed('))
    expect(
      key.slice(0, key.indexOf('\n}\n')),
      'keys: a miss is a finding',
    ).toMatch(/return \[`keys:/)
  })
})
