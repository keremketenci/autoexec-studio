export type DiffLine =
  { kind: "same" | "add" | "remove"; text: string } | { kind: "skip"; count: number };

/**
 * Line diff (LCS) with `context` unchanged lines kept around each change; longer unchanged runs
 * become a `skip` entry. Files here are a few hundred lines, so O(n·m) is fine.
 */
export function diffLines(oldText: string, newText: string, context = 2): DiffLine[] {
  const a = oldText.split(/\r?\n/);
  const b = newText.split(/\r?\n/);
  const n = a.length;
  const m = b.length;
  // lcs[i][j] = LCS length of a[i..] and b[j..]
  const lcs: Uint16Array[] = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      lcs[i][j] = a[i] === b[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
    }
  }
  const full: { kind: "same" | "add" | "remove"; text: string }[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      full.push({ kind: "same", text: a[i] });
      i++;
      j++;
    } else if (lcs[i + 1][j] >= lcs[i][j + 1]) {
      full.push({ kind: "remove", text: a[i++] });
    } else {
      full.push({ kind: "add", text: b[j++] });
    }
  }
  while (i < n) full.push({ kind: "remove", text: a[i++] });
  while (j < m) full.push({ kind: "add", text: b[j++] });

  // Keep only context around changes
  const keep = full.map(() => false);
  full.forEach((line, k) => {
    if (line.kind === "same") return;
    for (let c = Math.max(0, k - context); c <= Math.min(full.length - 1, k + context); c++) {
      keep[c] = true;
    }
  });
  const out: DiffLine[] = [];
  let skipped = 0;
  full.forEach((line, k) => {
    if (keep[k]) {
      if (skipped > 0) out.push({ kind: "skip", count: skipped });
      skipped = 0;
      out.push(line);
    } else {
      skipped++;
    }
  });
  if (skipped > 0) out.push({ kind: "skip", count: skipped });
  return out;
}

export function diffStats(lines: DiffLine[]): { added: number; removed: number } {
  let added = 0;
  let removed = 0;
  for (const l of lines) {
    if (l.kind === "add") added++;
    if (l.kind === "remove") removed++;
  }
  return { added, removed };
}
