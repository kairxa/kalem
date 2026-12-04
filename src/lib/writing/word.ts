const WORD_CHAR = /[A-Za-z'’-]/;

export function wordAtPos(docText: string, from: number, to: number): { from: number; to: number; word: string } | null {
  if (to > from) {
    const slice = docText.slice(from, to).trim();
    if (/^[A-Za-z][A-Za-z'’-]{0,48}$/.test(slice)) {
      const lead = docText.slice(from, to).indexOf(slice);
      return { from: from + lead, to: from + lead + slice.length, word: slice };
    }
    return null;
  }
  let s = from;
  let e = from;
  while (s > 0 && WORD_CHAR.test(docText[s - 1])) s--;
  while (e < docText.length && WORD_CHAR.test(docText[e])) e++;
  while (s < e && !/[A-Za-z]/.test(docText[s])) s++;
  while (e > s && !/[A-Za-z]/.test(docText[e - 1])) e--;
  if (e <= s || e - s > 48) return null;
  const word = docText.slice(s, e);
  if (!/^[A-Za-z][A-Za-z'’-]*$/.test(word)) return null;
  return { from: s, to: e, word };
}
