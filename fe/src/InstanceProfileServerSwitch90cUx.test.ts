// Brief 90, slice 90c, criteria 90.19 and 90.21 (fe/briefs/90-instance-page-and-configurations.md):
// the UX check's states for the Server profile section of the instance profile
// page. The check itself (fe/ux/check.js, the Playwright runs) is the designer's;
// these pins read its source the way InstanceProfileSwitch90aUx.test.ts does:
// each state exists with its hash and its expects, and the words are read
// through S[key].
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

describe('90.21: the instance-profile state keeps the coder profile', () => {
  test('90.21: the instance-profile state still opens the coder profile and its three model rows', () => {
    const state = stateBlock('instance-profile')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/coder'")
    expect(state).toContain("selector: 'main table tbody tr'")
  })
})

describe('90.19, 90.21: the instance-profile-server-open state (case a)', () => {
  test('90.19 (a): the state opens an instance profile whose server is in the pool (default, server default)', () => {
    const state = stateBlock('instance-profile-server-open')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/default'")
  })

  test('90.19 (a): the switch button is aria-disabled and the Open link carries its S key', () => {
    const state = stateBlock('instance-profile-server-open')
    expect(state).toMatch(/S\['instance-profile-server-switch'\]/)
    expect(state).toMatch(/aria-disabled="true"/)
    expect(state).toMatch(/S\['instance-profile-server-open'\]/)
  })

  test('90.19 (a): no p above the field holds only a link, by absence', () => {
    const state = stateBlock('instance-profile-server-open')
    expect(state).toMatch(
      /selector:\s*'main section > p:has\(> a\)',\s*absent:\s*true/,
    )
  })
})

describe('90.19 (b), 90.21: the instance-profile-server-none state (case b)', () => {
  test('90.19 (b): the state opens coder, whose server the pool lacks', () => {
    const state = stateBlock('instance-profile-server-none')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/coder'")
  })

  test('90.19 (b): the state is read by its probe, which reads the choose option as selected', () => {
    const state = stateBlock('instance-profile-server-none')
    expect(state).toMatch(/probe:\s*'instance-profile-server-none'/)
    const probe = checkJs.slice(
      checkJs.indexOf('async function instanceProfileServerNone('),
      checkJs.indexOf('async function instanceProfileServerSwitchDone('),
    )
    expect(probe).toMatch(
      /serverSectionProbe\(page, width, '', \{ link: false, choose: true \}\)/,
    )
    expect(checkJs).toMatch(/S\['instance-profile-server-choose'\]/)
  })

  test('90.19 (b): the button is off and no Open link is drawn (absent)', () => {
    const state = stateBlock('instance-profile-server-none')
    expect(state).toMatch(/aria-disabled="true"/)
    expect(state).toMatch(/absent:\s*true/)
  })
})

describe('90.5, 90.21: the instance-profile-server-switch-done state', () => {
  test('90.5: the state sets another server profile with the prototype value setter and a bubbling change', () => {
    const state = stateBlock('instance-profile-server-switch-done')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(
      state,
      'office: the write must not change the coder profile the none state reads',
    ).toContain("hash: '#/profiles/instance/office'")
    expect(state).toMatch(
      /Object\.getOwnPropertyDescriptor\(\s*HTMLSelectElement\.prototype,\s*'value'\s*\)\.set/,
    )
    expect(state).toMatch(
      /dispatchEvent\(\s*new Event\(\s*'change',\s*\{\s*bubbles:\s*true\s*\}\s*\)\s*\)/,
    )
  })

  test('90.5: the state presses the switch button, then waits for the status line of the switch', () => {
    const state = stateBlock('instance-profile-server-switch-done')
    expect(state).toMatch(
      /click:\s*`main section button[^`]*S\['instance-profile-server-switch'\]/,
    )
    expect(
      state,
      'the wait reads the status text by its key, never a bare replace',
    ).toMatch(/S\['instance-profile-server-switched'\]\?\.split\(/)
  })
})
