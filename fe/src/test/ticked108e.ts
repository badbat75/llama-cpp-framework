// Brief 108e (DB108e.1): what a ticked Default box shows in the disabled input
// of the rows the table names, by key: a plain number as the hint writes it, else
// the default words (the key's strings, `{0}` filled). Shared by the suites whose
// "absent form" pins read the ticked input.
import { en } from './bff.ts'

export const TICKED_108E: Record<string, string> = {
  parallel: en('field-default-words-parallel'),
  'n-cpu-moe': '0',
  'moe-cache-mib': '0',
  'n-cpu-ffn': '0',
  'n-gpu-layers-draft': en('field-default-words-llama'),
  'kv-unified-per-slot': en('field-default-words-no-limit'),
  'spec-draft-n-ubatch': '0',
  'cache-reuse': '0',
  'reasoning-budget': en('field-default-words-no-limit'),
  'n-predict': en('field-default-words-no-limit'),
  // Brief 121 (MP121.7): the shared rows say one default for every engine.
  temp: en('model-sampling-default'),
  'top-k': en('model-sampling-default'),
  'top-p': en('model-sampling-default'),
  'min-p': en('model-sampling-default'),
  'repeat-penalty': en('model-sampling-default'),
  'presence-penalty': en('model-sampling-default'),
  'image-min-tokens': en('field-default-words-model'),
  'image-max-tokens': en('field-default-words-model'),
  'spec-draft-n-max': '3',
  'spec-draft-p-min': '0',
  'spec-draft-n-min': '0',
  'spec-ngram-mod-n-match': '24',
  'spec-ngram-mod-n-min': '48',
  'spec-ngram-mod-n-max': '64',
  'spec-ngram-simple-size-n': '12',
  'spec-ngram-map-k-size-n': '12',
  'spec-ngram-map-k4v-size-n': '12',
  'spec-ngram-simple-size-m': '48',
  'spec-ngram-map-k-size-m': '48',
  'spec-ngram-map-k4v-size-m': '48',
  'spec-ngram-map-k4v-min-hits': '1',
}

/** The keys whose ticked default is words (DB108e.4b): the row draws no input,
 * a `span.default-words` holds the words in its place. */
export const WORDS_108E = new Set(
  Object.entries(TICKED_108E)
    .filter(([, v]) => !/^[\d.]+$/.test(v))
    .map(([k]) => k),
)

/** What a ticked row shows: the span's words for a words default (and no input),
 * else the disabled input's number. `scope` is the row's fieldset. */
export function tickedShown(scope: HTMLElement, key: string): string {
  const span = scope.querySelector('span.default-words')
  const input = scope.querySelector<HTMLInputElement>('input[type=text]')
  if (WORDS_108E.has(key)) {
    if (input !== null) return `an input is drawn: ${input.value}`
    return span?.textContent ?? 'no default-words span'
  }
  return input?.value ?? 'no input'
}
