// What each Strata shape's engine program takes (brief 109s, SH2c): the one
// table the model profile page and the configuration page share. Mirrors
// `shape_flags`, `shape_kv` and `emits_flag` of crates/core/src/strata_cfg.rs.

import { useState } from 'react'
import type { CardMemory } from './CardControls.tsx'

/** The keys a shape that takes fewer flags allows; every other shape takes all. */
const SHAPE_FLAGS: Record<string, readonly string[]> = {
  hy4: ['native', 'max-context', 'kv'],
  inkling2: ['native', 'max-context', 'kv', 'vram-reserve-mib'],
  nemochonk: [
    'pack',
    'max-context',
    'conversation-cache-mib',
    'conversation-cache-slots',
    'ram-gib',
  ],
}

/** The keys of the two pages that become an engine flag, which a shape with
 * fewer flags may refuse (`vision` is taken by every shape). */
const FLAG_KEYS = [
  'pack',
  'native',
  'ple-gguf',
  'native-dense-gguf',
  'mtp',
  'expert-profile',
  'expert-profile-save',
  'spec',
  'spec-min-p',
  'max-context',
  'kv',
  'prefill',
  'expert-cache',
  'vram-reserve-mib',
  'conversation-cache-mib',
  'conversation-cache-slots',
  'conversation-cache-min-free-mib',
  'mmap-experts',
  'adapt-every',
  'adapt-swaps',
  'ple-io',
  'expert-profile-learn',
  'ram-gib',
  'layer-split',
]

/** The `kv` values of each shape, in the order the select lists them. */
const SHAPE_KV: Record<string, readonly string[]> = {
  default: ['fp16', 'int8', 'q4_0', 'k8v4'],
  q4_lite: ['fp16', 'int8', 'q4_0', 'k8v4', 'fp8'],
  hy4: ['fp16', 'q8', 'auto'],
  inkling2: ['auto', 'fp16', 'fp8'],
  nemochonk: [],
}

/** Whether the shape's program takes the key (a key that is no flag is always
 * taken). */
export function shapeTakes(shape: string, key: string): boolean {
  // The two keys that go by the shape's name, not by the list of its flags.
  if (key === 'ram-gib') return shape === 'nemochonk'
  if (key === 'layer-split') return shape !== 'nemochonk'
  const allowed = SHAPE_FLAGS[shape]
  return (
    allowed === undefined || !FLAG_KEYS.includes(key) || allowed.includes(key)
  )
}

/** The `kv` values the shape's program takes. */
export function shapeKv(shape: string): readonly string[] {
  return SHAPE_KV[shape] ?? SHAPE_KV.default!
}

/** Whether a held value makes the key an engine flag: `mmap-experts` only when
 * true, `expert-profile-learn` only when on, `layer-split` with any text but
 * `auto`, any other flag key when it holds text, and a key that is no flag
 * never. */
export function shapeEmits(key: string, value: string): boolean {
  const v = value.trim()
  if (key === 'mmap-experts') return v === 'true'
  if (key === 'expert-profile-learn') return v === 'on'
  if (key === 'layer-split' && v === 'auto') return false
  return FLAG_KEYS.includes(key) && v !== ''
}

/** The shape a draft names: `default` for no shape. */
export function shapeNamed(text: string | undefined): string {
  const s = (text ?? '').trim()
  return s === '' ? 'default' : s
}

/** Whether the shape's program takes fewer settings than the default's. */
export function shapeFewer(shape: string): boolean {
  return SHAPE_FLAGS[shape] !== undefined
}

/** The card memory with the cards that hold a marked row forced open: on
 * arrival and whenever the set of such cards changes (a Shape change); a card
 * stays open when its row is cleared, and the user's own toggle folds it
 * (SH2c.4a). */
export function useMarkedOpen(
  cards: CardMemory,
  marked: readonly string[],
): CardMemory {
  const sig = marked.join(',')
  const [seen, setSeen] = useState({ sig, forced: marked })
  if (seen.sig !== sig)
    setSeen({ sig, forced: [...new Set([...seen.forced, ...marked])] })
  return {
    ...cards,
    isOpen: (id) => cards.isOpen(id) || seen.forced.includes(id),
    toggle: (id) => {
      if (!seen.forced.includes(id)) return cards.toggle(id)
      setSeen((now) => ({ ...now, forced: now.forced.filter((c) => c !== id) }))
      if (cards.isOpen(id)) cards.toggle(id)
    },
    collapseAll: () => {
      setSeen((now) => ({ ...now, forced: [] }))
      cards.collapseAll()
    },
  }
}
