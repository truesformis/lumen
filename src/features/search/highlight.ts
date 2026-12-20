/** Extract words that should be highlighted in result rows. */
export function highlightTerms(query: string): string[] {
  const seen = new Set<string>();
  for (const raw of query.trim().toLowerCase().split(/\s+/)) {
    if (!raw || raw.includes(":")) {
      continue;
    }
    if (raw.length >= 2 && !seen.has(raw)) {
      seen.add(raw);
    }
  }
  return [...seen];
}

export interface TextSegment {
  text: string;
  match: boolean;
}

/** Split text into plain and matching segments, case-insensitively. */
export function highlightSegments(text: string, terms: string[]): TextSegment[] {
  if (terms.length === 0) {
    return [{ text, match: false }];
  }
  const lower = text.toLowerCase();
  const ranges: Array<[number, number]> = [];
  for (const term of terms) {
    let from = 0;
    while (from < lower.length) {
      const at = lower.indexOf(term, from);
      if (at === -1) {
        break;
      }
      ranges.push([at, at + term.length]);
      from = at + Math.max(1, term.length);
    }
  }
  if (ranges.length === 0) {
    return [{ text, match: false }];
  }
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: Array<[number, number]> = [];
  for (const range of ranges) {
    const last = merged[merged.length - 1];
    if (last && range[0] <= last[1]) {
      last[1] = Math.max(last[1], range[1]);
    } else {
      merged.push([range[0], range[1]]);
    }
  }
  const segments: TextSegment[] = [];
  let cursor = 0;
  for (const [start, end] of merged) {
    if (start > cursor) {
      segments.push({ text: text.slice(cursor, start), match: false });
    }
    segments.push({ text: text.slice(start, end), match: true });
    cursor = end;
  }
  if (cursor < text.length) {
    segments.push({ text: text.slice(cursor), match: false });
  }
  return segments;
}
