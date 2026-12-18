// Brief 91 (fe/briefs/91-rename-configuration.md, section 5): the UX check's
// states for a configuration's name. The check (fe/ux/check.js, the Playwright
// runs) and its stub (fe/ux/stub.py) are read as text here: each state exists,
// waits for its marker, carries the probe that reads the field, and the stub
// answers the entry's save the way the states expect. The test name cites the
// criterion. The runs themselves are the designer's UX check.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)
const stubPy = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'stub.py'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

describe('91: the UX check states of a configuration name', () => {
  test('91.1: instance-profile-entry-name waits for the name field by its label and holds the hint, and no line says the name is fixed', () => {
    const block = stateBlock('instance-profile-entry-name')
    expect(block, 'the state exists').not.toBe('')
    expect(block).toMatch(/instance-profile-shadow-name/)
    expect(block).toMatch(/instance-profile-entry-name-hint/)
    expect(block).toMatch(/name is fixed', absent: true/)
  })

  test('91.3: instance-profile-entry-name-edited types a 40-character name, waits for the warning, and carries the field probe', () => {
    const block = stateBlock('instance-profile-entry-name-edited')
    expect(block, 'the state exists').not.toBe('')
    expect('Qwen3-27B_cp02-name-of-forty-charactersx'.length).toBe(40)
    expect(block).toMatch(/Qwen3-27B_cp02-name-of-forty-charactersx/)
    expect(block).toMatch(/instance-profile-entry-name-warning/)
    expect(block).toMatch(/probe: 'instance-profile-entry-name-field'/)
  })

  test('91.5: instance-profile-entry-name-taken sets ename=taken, waits for the refused field, and carries the probe', () => {
    const block = stateBlock('instance-profile-entry-name-taken')
    expect(block, 'the state exists').not.toBe('')
    expect(block).toMatch(/set: 'session=admin&ename=taken'/)
    expect(block).toMatch(/aria-invalid="true"/)
    expect(block).toMatch(/probe: 'instance-profile-entry-name-field'/)
  })

  test('91.6: instance-profile-entry-name-saved sets ename=ok and waits for the h1 with the saved name', () => {
    const block = stateBlock('instance-profile-entry-name-saved')
    expect(block, 'the state exists').not.toBe('')
    expect(block).toMatch(/set: 'session=admin&ename=ok'/)
    expect(block).toMatch(/h1:has-text\("Qwen3-27B_cp02"\)/)
  })

  test('91.6: the check resets ename to ok, so a refusal of one state is not left for the next', () => {
    expect(checkJs).toMatch(
      /shadows=none&ename=ok&rfail=0&strataactive=0&copygone=0&/,
    )
  })

  test('91.1 and 91.8: no UX state waits for a retired key or the rename warning', () => {
    expect(checkJs).not.toMatch(
      /instance-profile-entry-name-locked|model-profile-name-warning|model-profile-name-saved-restart|model-profile-name-saved-unfit/,
    )
  })

  test('91.1: the states find the name field by its label text, never by internal:label (Firefox crashes on it)', () => {
    expect(checkJs).toMatch(
      /\.field:has\(label:text-is\("\$\{S\['instance-profile-shadow-name'\]\}"\)\) input/,
    )
    expect(checkJs).not.toMatch(/internal:label/)
  })

  test('91.1: the field probe reads the field by its label, at 320 px keeps it off the Save bar, and finds no sideways scroll', () => {
    expect(checkJs).toMatch(/async function instanceProfileEntryNameField/)
    expect(checkJs).toMatch(/under the Save bar at 320 px/)
    expect(checkJs).toMatch(/the page scrolls sideways/)
  })

  test('91.2 and 91.6: the stub renames the Shadow on the entry save, and refuses it with ename=taken (409) or ename=invalid (422)', () => {
    expect(stubPy).toMatch(/"ename": "ok"/)
    expect(stubPy).toMatch(/"display-name" in sent/)
    expect(stubPy).toMatch(
      /ename"\] == "taken"[\s\S]*?409, \{"key": "profile-name-taken"/,
    )
    expect(stubPy).toMatch(
      /ename"\] == "invalid"[\s\S]*?422, \{"key": "invalid-model-profile-id"/,
    )
  })
})
