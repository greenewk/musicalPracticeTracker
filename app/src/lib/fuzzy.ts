// Small fuzzy matcher for the quick switcher: prefix and word-start matches
// rank first, then any in-order subsequence.
export function score(query: string, text: string): number {
  const q = query.toLowerCase().trim();
  const t = text.toLowerCase();
  if (!q) return 1;
  if (t === q) return 1000;
  if (t.startsWith(q)) return 500 - t.length;
  const words = t.split(/[\s\-_/']+/);
  if (words.some((w) => w.startsWith(q))) return 300 - t.length;
  const initials = words.map((w) => w[0] ?? "").join("");
  if (initials.startsWith(q)) return 250 - t.length;
  if (t.includes(q)) return 200 - t.indexOf(q);
  let i = 0;
  let gaps = 0;
  let last = -1;
  for (let j = 0; j < t.length && i < q.length; j++) {
    if (t[j] === q[i]) {
      if (last >= 0) gaps += j - last - 1;
      last = j;
      i++;
    }
  }
  return i === q.length ? Math.max(1, 100 - gaps) : 0;
}
