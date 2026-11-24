import type { Mistake } from "../types";

export interface Segment {
  text: string;
  /** Index into the `mistakes` array, or null for plain text. */
  mistakeIndex: number | null;
}

/**
 * Cuts `text` into plain and mistake segments. Offsets are characters, so the
 * text is split with `Array.from` (code points), not UTF-16 indices. Mistakes
 * that are not located, are out of range, or overlap an earlier one are skipped.
 */
export function segments(text: string, mistakes: Mistake[]): Segment[] {
  const chars = Array.from(text);
  const taken: Array<{ start: number; end: number; index: number }> = [];
  mistakes.forEach((m, index) => {
    const ok = m.located && m.start < m.end && m.end <= chars.length;
    if (ok && !taken.some((t) => m.start < t.end && t.start < m.end)) {
      taken.push({ start: m.start, end: m.end, index });
    }
  });
  taken.sort((a, b) => a.start - b.start);

  const out: Segment[] = [];
  const plain = (from: number, to: number) => {
    if (to > from) out.push({ text: chars.slice(from, to).join(""), mistakeIndex: null });
  };
  let pos = 0;
  for (const t of taken) {
    plain(pos, t.start);
    out.push({ text: chars.slice(t.start, t.end).join(""), mistakeIndex: t.index });
    pos = t.end;
  }
  plain(pos, chars.length);
  return out.length ? out : [{ text, mistakeIndex: null }];
}
