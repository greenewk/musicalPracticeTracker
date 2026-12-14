// Small fuzzy matcher for tag search. Exact, prefix, word-start and initials
// matches rank first, then substrings. A loose in-order match only counts when
// it starts at a word and stays tight, and only when nothing better matched.
const STRONG = 150;

export function score(query: string, text: string): number {
  const q = query.toLowerCase().trim();
  const t = text.toLowerCase();
  if (!q) return 1;
  if (t === q) return 1000;
  if (t.startsWith(q)) return 500 - t.length;
  const words = t.split(/[\s\-_/'’.]+/).filter(Boolean);
  if (words.some((w) => w.startsWith(q))) return 300 - t.length;
  const initials = words.map((w) => w[0]).join("");
  if (q.length >= 2 && initials.startsWith(q)) return 250 - t.length;
  if (q.length >= 3 && t.includes(q)) return 140 - Math.min(30, t.indexOf(q));
  if (q.length < 3) return 0;
  // Loose match: first letter must start a word, and few skipped letters.
  const starts = new Set<number>();
  let pos = 0;
  for (const w of t.split(/([\s\-_/'’.]+)/)) {
    if (w && !/^[\s\-_/'’.]+$/.test(w)) starts.add(pos);
    pos += w.length;
  }
  let best = 0;
  for (const s of starts) {
    if (t[s] !== q[0]) continue;
    let i = 1;
    let gaps = 0;
    let last = s;
    for (let j = s + 1; j < t.length && i < q.length; j++) {
      if (t[j] === q[i]) {
        gaps += j - last - 1;
        last = j;
        i++;
      }
    }
    if (i === q.length && gaps <= q.length) best = Math.max(best, 100 - gaps);
  }
  return best;
}

/** Rank items by score; drops loose matches when any strong match exists. */
export function rank<T>(query: string, items: T[], name: (t: T) => string): T[] {
  const scored = items.map((t) => ({ t, s: score(query, name(t)) })).filter((x) => x.s > 0);
  const strong = scored.some((x) => x.s >= STRONG);
  return scored
    .filter((x) => !strong || x.s >= STRONG)
    .sort((a, b) => b.s - a.s)
    .map((x) => x.t);
}
