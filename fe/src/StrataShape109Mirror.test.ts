// Brief 109s (SH2c): src/strataShape.ts mirrors, key for key, `FLAGS`,
// `FLAGS_AFTER`, `FLAGS_LAST`, `shape_flags`, `shape_kv` and `emits_flag` of
// crates/core/src/strata_cfg.rs. Names `SH2c mirror:`.
import { expect, test } from 'vitest'
import { shapeEmits, shapeKv, shapeTakes } from './strataShape.ts'

/** FLAGS (11), FLAGS_AFTER (5) and FLAGS_LAST (3) of strata_cfg.rs. */
const FLAG_KEYS = [
  'pack',
  'native',
  'ple-gguf',
  'expert-profile',
  'expert-cache',
  'prefill',
  'spec',
  'spec-min-p',
  'mtp',
  'max-context',
  'kv',
  'native-dense-gguf',
  'vram-reserve-mib',
  'conversation-cache-mib',
  'conversation-cache-slots',
  'ple-io',
  'expert-profile-save',
  'adapt-every',
  'adapt-swaps',
]
/** What `shape_flags` allows (None = every flag key). */
const HY4 = ['native', 'max-context', 'kv']
const INKLING2 = [...HY4, 'vram-reserve-mib']

test.each(FLAG_KEYS)(
  'SH2c mirror: %s is taken by default and q4_lite, and by hy4 and inkling2 only as shape_flags lists',
  (key) => {
    expect(shapeTakes('default', key)).toBe(true)
    expect(shapeTakes('q4_lite', key)).toBe(true)
    expect(shapeTakes('hy4', key)).toBe(HY4.includes(key))
    expect(shapeTakes('inkling2', key)).toBe(INKLING2.includes(key))
  },
)

test('SH2c mirror: ple-io (FLAGS_AFTER) is refused on hy4 and inkling2', () => {
  expect(shapeTakes('hy4', 'ple-io')).toBe(false)
  expect(shapeTakes('inkling2', 'ple-io')).toBe(false)
})

test('SH2c mirror: expert-profile-learn is refused on hy4 and inkling2 when it emits, taken elsewhere', () => {
  expect(shapeTakes('hy4', 'expert-profile-learn')).toBe(false)
  expect(shapeTakes('inkling2', 'expert-profile-learn')).toBe(false)
  expect(shapeTakes('default', 'expert-profile-learn')).toBe(true)
})

test('SH2c mirror: a key that is no flag is taken by every shape', () => {
  for (const shape of ['hy4', 'inkling2', 'default', 'q4_lite'])
    for (const key of [
      'display-name',
      'shape',
      'arch',
      'tokenizer',
      'mmproj',
      'gpu',
      'layer-split',
      'replicas',
      'vision',
    ])
      expect(shapeTakes(shape, key), `${shape} ${key}`).toBe(true)
})

test.each(FLAG_KEYS.filter((k) => k !== 'mmap-experts'))(
  'SH2c mirror: emits_flag: %s emits with any text',
  (key) => {
    expect(shapeEmits(key, 'x')).toBe(true)
  },
)

test('SH2c mirror: emits_flag: ple-io emits with a non-empty value', () => {
  expect(shapeEmits('ple-io', '/m/ple.io')).toBe(true)
})

test('SH2c mirror: emits_flag: mmap-experts only when true', () => {
  expect(shapeEmits('mmap-experts', 'true')).toBe(true)
  for (const v of ['false', 'on', '1', ''])
    expect(shapeEmits('mmap-experts', v), v).toBe(false)
})

test('SH2c mirror: emits_flag: expert-profile-learn only when on', () => {
  expect(shapeEmits('expert-profile-learn', 'on')).toBe(true)
  for (const v of ['off', 'true', '1', ''])
    expect(shapeEmits('expert-profile-learn', v), v).toBe(false)
})

test('SH2c mirror: emits_flag: a key that is no flag never emits', () => {
  for (const key of [
    'display-name',
    'shape',
    'arch',
    'tokenizer',
    'mmproj',
    'gpu',
    'vision',
  ])
    expect(shapeEmits(key, 'x'), key).toBe(false)
})

test('SH2c mirror: shape_kv, in order', () => {
  expect(shapeKv('default')).toEqual(['fp16', 'int8', 'q4_0', 'k8v4'])
  expect(shapeKv('q4_lite')).toEqual(['fp16', 'int8', 'q4_0', 'k8v4', 'fp8'])
  expect(shapeKv('hy4')).toEqual(['fp16', 'q8', 'auto'])
  expect(shapeKv('inkling2')).toEqual(['auto', 'fp16', 'fp8'])
})
