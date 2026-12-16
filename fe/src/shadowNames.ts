// Brief 88, slice 88a (fe/briefs/88-shadows.md, criterion 88.1): the suggested
// name of a Shadow, one pure function. The page's prefill, which feeds it the
// names of the rows of this instance profile, is pinned in Shadows88a.test.tsx.
// The module is `src/shadowNames.ts` (the coder's choice of place; the brief
// names none): `suggestShadowName(original, taken)`.

// The first of `original`, `original_cp01`, `original_cp02`, ... (two digits,
// then three from `_cp100` on) whose lowercase is not among the lowercased
// `taken`. The comparison ignores letter case, as the manager's uniqueness does.
export function suggestShadowName(original: string, taken: string[]): string {
  const used = new Set(taken.map((name) => name.toLowerCase()))
  if (!used.has(original.toLowerCase())) return original
  for (let n = 1; ; n++) {
    const candidate = `${original}_cp${String(n).padStart(2, '0')}`
    if (!used.has(candidate.toLowerCase())) return candidate
  }
}
